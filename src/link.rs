// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Devices that are attached to each other: they find one another by themselves whenever they're in the same network, and stay
//! connected as long as they are. What they say is up to sync.rs.
//!
//! Each two have a key only they know, from when they were attached (nearby.rs). With it one calls out in a way that only the
//! other one understands: whoever else listens hears that there's a Yield somewhere, but not whose, nor the same one twice.
//!   over UDP:  {"yield-sync":1,"n":nonce,"p":port,"t":[a tag for each device it looks for]}
//! Whoever finds its tag in there connects over TCP (each piece has its length in front, four bytes, the largest first):
//!   {"yield-sync":1,"n","k","t"}   a nonce, a key that's only good for this once, and a tag that shows who it is
//!   {"n","k","t"}                  the same from the other one
//! From there on everything is sealed (seal.rs), one piece of JSON after the other.

use crate::hash::{base64url, from_base64url, sha256};
use crate::nearby::Net;
use crate::seal::{self, Key, Seal, agree_again, same, tag};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The largest piece that's taken.
const MOST: usize = 16 << 20;
/// Without anything else to say, it says this often that it's still there; after that long without a word the other one isn't.
const PULSE: Duration = Duration::from_secs(20);
const GONE: Duration = Duration::from_secs(50);

pub type Pair = [u8; 32];

/// What two devices are called that have this key. (It says nothing about the key.)
pub fn name_of(pair: &Pair) -> String {
    base64url(&sha256(&[b"yield pair", &pair[..]].concat())[..12])
}

#[derive(Clone)]
pub struct Peer {
    pub pair: Pair,
    /// Where it was the last time.
    pub at: Option<SocketAddr>,
    /// It can't hear calls that are for everybody: an iPhone.
    pub deaf: bool,
}

#[derive(Debug)]
pub enum Event {
    Up(String, SocketAddr),
    Said(String, Value),
    Down(String),
}

struct Line {
    say: Sender<Value>,
    stream: TcpStream,
    rank: [u8; 32],
    since: Instant,
    number: u64,
}

struct Inner {
    net: Net,
    /// (Where it listens: another port if the usual one is taken.)
    port: Mutex<u16>,
    peers: Mutex<Vec<Peer>>,
    lines: Mutex<(HashMap<String, Line>, u64)>,
    /// Who's being connected to right now.
    dialing: Mutex<Vec<String>>,
    stop: AtomicBool,
    /// Something happened that makes it worth looking again.
    bell: (Mutex<u32>, Condvar),
    tell: Box<dyn Fn(Event) + Send + Sync>,
    calls: Mutex<Vec<(UdpSocket, Ipv4Addr)>>,
    /// The nonces of the last times it knocked somewhere: who knocks here with one of those is this one itself.
    knocked: Mutex<Vec<[u8; 16]>>,
}

pub struct Links(Arc<Inner>);

impl Drop for Links {
    fn drop(&mut self) {
        let i = &self.0;
        i.stop.store(true, Ordering::Relaxed);
        i.lines.lock().unwrap().0.drain().for_each(|(_, l)| drop(l.stream.shutdown(Shutdown::Both)));
        self.nudge();
        // (Both doors wait for somebody: that's this one, for the last time.)
        let port = *i.port.lock().unwrap();
        let _ = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(300));
        if let Ok(s) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = s.send_to(b"bye", (Ipv4Addr::LOCALHOST, i.net.port));
        }
    }
}

impl Links {
    pub fn start(net: Net, peers: Vec<Peer>, tell: impl Fn(Event) + Send + Sync + 'static) -> Links {
        let inner = Arc::new(Inner {
            port: Mutex::new(net.port), net, peers: Mutex::new(peers), lines: Default::default(), dialing: Default::default(), stop: AtomicBool::new(false), bell: Default::default(), tell: Box::new(tell), calls: Default::default(), knocked: Default::default(),
        });
        let any = inner.net.any();
        if let Ok(l) = TcpListener::bind((any, inner.net.port)).or_else(|_| TcpListener::bind((any, 0))) {
            *inner.port.lock().unwrap() = l.local_addr().map_or(inner.net.port, |a| a.port());
            let i = inner.clone();
            go("sync door", move || {
                for s in l.incoming() {
                    if i.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    match s {
                        Ok(s) => {
                            let i = i.clone();
                            go("sync guest", move || {
                                i.greet(s);
                            });
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
            });
        }
        if let Ok(s) = UdpSocket::bind((any, inner.net.port)) {
            let i = inner.clone();
            go("sync ears", move || i.listen(&s));
        }
        let i = inner.clone();
        go("sync calls", move || i.call());
        Links(inner)
    }

    pub fn set_peers(&self, peers: Vec<Peer>) {
        let keep: Vec<String> = peers.iter().map(|p| name_of(&p.pair)).collect();
        *self.0.peers.lock().unwrap() = peers;
        self.0.lines.lock().unwrap().0.iter().filter(|l| !keep.contains(l.0)).for_each(|l| drop(l.1.stream.shutdown(Shutdown::Both)));
        self.nudge();
    }

    /// Looks for everybody again at once: the network is another one, or somebody opened the window.
    pub fn nudge(&self) {
        *self.0.bell.0.lock().unwrap() += 1;
        self.0.bell.1.notify_all();
    }

    pub fn say(&self, to: &str, v: Value) -> bool {
        self.0.lines.lock().unwrap().0.get(to).is_some_and(|l| l.say.send(v).is_ok())
    }

    #[cfg(test)]
    fn is_up(&self, pair: &str) -> bool {
        self.0.lines.lock().unwrap().0.contains_key(pair)
    }
}

fn go(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).stack_size(256 << 10).spawn(f);
}

/// (Nobody has to know why it didn't work.)
type Maybe<T> = Option<T>;

fn put(s: &mut TcpStream, piece: &[u8]) -> Maybe<()> {
    s.write_all(&[&(piece.len() as u32).to_be_bytes()[..], piece].concat()).ok()
}

fn get(s: &mut TcpStream, most: usize) -> Maybe<Vec<u8>> {
    let mut head = [0; 4];
    s.read_exact(&mut head).ok()?;
    let n = u32::from_be_bytes(head) as usize;
    if n > most {
        return None;
    }
    let mut out = vec![0; n];
    s.read_exact(&mut out).ok()?;
    Some(out)
}

fn hear(s: &mut TcpStream) -> Maybe<Value> {
    serde_json::from_slice(&get(s, 4 << 10)?).ok()
}

fn bytes(v: &Value, k: &str) -> Maybe<Vec<u8>> {
    v[k].as_str().filter(|s| s.len() < 400).and_then(from_base64url)
}

fn patience(s: &TcpStream) -> Maybe<()> {
    s.set_nodelay(true).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(6))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(10))).ok()
}

impl Inner {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn missing(&self) -> Vec<Peer> {
        let lines = self.lines.lock().unwrap();
        self.peers.lock().unwrap().iter().filter(|p| !lines.0.contains_key(&name_of(&p.pair))).cloned().collect()
    }

    /// The call for the ones that are missing.
    fn shout(&self, answer: bool) -> Maybe<Vec<u8>> {
        let (n, port) = (seal::random::<12>().ok()?, *self.port.lock().unwrap());
        let tags: Vec<String> = self.missing().iter().take(20).map(|p| base64url(&tag(&p.pair, &[b"here", &n, &port.to_be_bytes()])[..9])).collect();
        (!tags.is_empty()).then(|| json!({ "yield-sync": 1, "n": base64url(&n), "p": port, "t": tags, "answer": answer }).to_string().into_bytes())
    }

    /// Calls out for whoever is missing: often at first, and then once a minute.
    fn call(self: &Arc<Self>) {
        let mut round = 0u32;
        let mut bell = *self.bell.0.lock().unwrap();
        while !self.stopped() {
            let missing = self.missing();
            if !missing.is_empty() {
                // (The networks may be others by now.)
                let homes = if self.net.alone() { self.net.homes.clone() } else { Net::attached("").homes };
                let mut calls = self.calls.lock().unwrap();
                if calls.iter().map(|c| c.1).ne(homes.iter().copied()) {
                    *calls = homes.iter().filter_map(|h| {
                        let s = UdpSocket::bind((*h, 0)).ok()?;
                        s.set_broadcast(true).ok()?;
                        Some((s, *h))
                    }).collect();
                }
                if let Some(text) = self.shout(false) {
                    for (s, home) in calls.iter() {
                        let [a, b, c, me] = home.octets();
                        if self.net.alone() {
                            self.net.others.iter().for_each(|o| drop(s.send_to(&text, o)));
                            continue;
                        }
                        for to in [Ipv4Addr::BROADCAST, Ipv4Addr::new(a, b, c, 255)] {
                            let _ = s.send_to(&text, (to, self.net.port));
                        }
                        // An iPhone only hears what's for itself: then everybody is called, one by one.
                        if missing.iter().any(|p| p.deaf) && round % 3 == 0 {
                            (1..255).filter(|n| *n != me).for_each(|n| drop(s.send_to(&text, (Ipv4Addr::new(a, b, c, n), self.net.port))));
                        }
                    }
                }
                // (Who can't get in here asks to be called, at the place this came from: a firewall lets that answer in.)
                let answers: Vec<UdpSocket> = calls.iter().filter_map(|c| c.0.try_clone().ok()).collect();
                drop(calls);
                for s in answers {
                    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
                    let mut buffer = [0u8; 1500];
                    while let Ok((n, from)) = s.recv_from(&mut buffer) {
                        self.heard(&buffer[..n], from, &s);
                    }
                }
                for p in missing {
                    if let Some(at) = p.at {
                        self.dial(&p, at);
                    }
                }
            }
            round += 1;
            let wait = [1, 2, 4, 8, 15, 30].get(round as usize).copied().unwrap_or(60);
            let b = self.bell.0.lock().unwrap();
            let (b, _) = self.bell.1.wait_timeout_while(b, Duration::from_secs(wait), |b| *b == bell && !self.stopped()).unwrap();
            if *b != bell {
                (bell, round) = (*b, 0);
            }
        }
    }

    fn listen(self: &Arc<Self>, s: &UdpSocket) {
        let mut buffer = [0u8; 1500];
        while !self.stopped() {
            let Ok((n, from)) = s.recv_from(&mut buffer) else {
                std::thread::sleep(Duration::from_millis(50)); // (Windows says so when an earlier answer didn't arrive.)
                continue;
            };
            self.heard(&buffer[..n], from, s);
        }
    }

    fn heard(self: &Arc<Self>, text: &[u8], from: SocketAddr, s: &UdpSocket) -> Maybe<()> {
        let v = serde_json::from_slice::<Value>(text).ok().filter(|v| v["yield-sync"] == 1)?;
        let (n, port) = (bytes(&v, "n")?, u16::try_from(v["p"].as_u64()?).ok()?);
        let tags: Vec<Vec<u8>> = v["t"].as_array()?.iter().take(20).filter_map(|t| from_base64url(t.as_str()?)).collect();
        let peer = self.missing().into_iter().find(|p| {
            let t = tag(&p.pair, &[b"here", &n, &port.to_be_bytes()]);
            tags.iter().any(|x| same(x, &t[..9]))
        })?;
        // It can be called, or it's asked to call itself (a firewall may let nobody in there).
        if !self.dial(&peer, SocketAddr::new(from.ip(), port)) && v["answer"] != true {
            s.send_to(&self.shout(true)?, from).ok()?;
        }
        Some(())
    }

    /// Returns whether they're connected now, or somebody is at it.
    fn dial(self: &Arc<Self>, p: &Peer, at: SocketAddr) -> bool {
        let name = name_of(&p.pair);
        {
            let mut d = self.dialing.lock().unwrap();
            if d.contains(&name) {
                return true;
            }
            d.push(name.clone());
        }
        let went = self.begin(p, at);
        self.dialing.lock().unwrap().retain(|d| *d != name);
        went.is_some()
    }

    fn begin(self: &Arc<Self>, p: &Peer, at: SocketAddr) -> Maybe<()> {
        let mut s = TcpStream::connect_timeout(&at, Duration::from_secs(2)).ok()?;
        patience(&s)?;
        let (key, n) = (Key::new().ok()?, seal::random::<16>().ok()?);
        let k = key.public().ok()?;
        {
            let mut all = self.knocked.lock().unwrap();
            all.push(n);
            let many = all.len().saturating_sub(40);
            all.drain(..many);
        }
        let hi = json!({ "yield-sync": 1, "n": base64url(&n), "k": base64url(&k), "t": base64url(&tag(&p.pair, &[b"hi", &n, &k])) });
        put(&mut s, hi.to_string().as_bytes())?;
        let v = hear(&mut s)?;
        let (n2, k2, t) = (bytes(&v, "n")?, bytes(&v, "k")?, bytes(&v, "t")?);
        if n2.len() != 16 || !same(&t, &tag(&p.pair, &[b"yes", &n, &n2, &k, &k2])) {
            return None;
        }
        let (mine, theirs) = agree_again(key, &k2, &p.pair, (&k, &n), (&k2, &n2)).ok()?;
        self.keep(s, &p.pair, mine, theirs, sha256(&[&n[..], &n2].concat()), at)
    }

    /// Somebody connected.
    fn greet(self: &Arc<Self>, mut s: TcpStream) -> Maybe<()> {
        patience(&s)?;
        let v = hear(&mut s)?;
        let (n, k, t) = (bytes(&v, "n")?, bytes(&v, "k")?, bytes(&v, "t")?);
        if self.knocked.lock().unwrap().iter().any(|m| m[..] == n[..]) {
            return None;
        }
        let peer = self.peers.lock().unwrap().iter().find(|p| n.len() == 16 && same(&t, &tag(&p.pair, &[b"hi", &n, &k]))).cloned()?;
        let (key, n2) = (Key::new().ok()?, seal::random::<16>().ok()?);
        let k2 = key.public().ok()?;
        put(&mut s, json!({ "n": base64url(&n2), "k": base64url(&k2), "t": base64url(&tag(&peer.pair, &[b"yes", &n, &n2, &k, &k2])) }).to_string().as_bytes())?;
        let (theirs, mine) = agree_again(key, &k, &peer.pair, (&k, &n), (&k2, &n2)).ok()?;
        // (It listens at the usual port, as far as anybody knows.)
        let at = self.net.others.first().copied().unwrap_or(SocketAddr::new(s.peer_addr().ok()?.ip(), self.net.port));
        self.keep(s, &peer.pair, mine, theirs, sha256(&[&n[..], &n2].concat()), at)
    }

    /// They know each other: from now on one thread says what there is to say, and this one's own listens.
    fn keep(self: &Arc<Self>, s: TcpStream, pair: &Pair, mut mine: Seal, mut theirs: Seal, rank: [u8; 32], at: SocketAddr) -> Maybe<()> {
        let name = name_of(pair);
        s.set_read_timeout(Some(GONE)).ok()?;
        let (say, said) = channel::<Value>();
        let number = {
            let mut lines = self.lines.lock().unwrap();
            // It may have been let go of while they shook hands.
            if !self.peers.lock().unwrap().iter().any(|p| p.pair == *pair) {
                return None;
            }
            // Both may have called at once. Each of them keeps the same one of the two.
            if let Some(l) = lines.0.get(&name) {
                if l.since.elapsed() < Duration::from_secs(4) && l.rank > rank {
                    return Some(());
                }
            }
            lines.1 += 1;
            let number = lines.1;
            if let Some(old) = lines.0.insert(name.clone(), Line { say, stream: s.try_clone().ok()?, rank, since: Instant::now(), number }) {
                let _ = old.stream.shutdown(Shutdown::Both);
            }
            number
        };
        let mut out = s.try_clone().ok()?;
        go("sync says", move || {
            loop {
                let v = match said.recv_timeout(PULSE) {
                    Ok(v) => v,
                    Err(RecvTimeoutError::Timeout) => json!({ "ping": 1 }),
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                if mine.close(v.to_string().as_bytes()).ok().and_then(|b| put(&mut out, &b)).is_none() {
                    let _ = out.shutdown(Shutdown::Both);
                    return;
                }
            }
        });
        (self.tell)(Event::Up(name.clone(), at));
        let me = self.clone();
        go("sync hears", move || me.attend(s, &mut theirs, &name, number));
        Some(())
    }

    fn attend(&self, mut s: TcpStream, theirs: &mut Seal, name: &str, number: u64) {
        while !self.stopped() {
            let Some(v) = get(&mut s, MOST).and_then(|b| theirs.open(&b).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { break };
            if v["ping"].is_null() {
                (self.tell)(Event::Said(name.into(), v));
            }
        }
        let _ = s.shutdown(Shutdown::Both);
        let mut lines = self.lines.lock().unwrap();
        if lines.0.get(name).is_some_and(|l| l.number == number) {
            lines.0.remove(name);
            drop(lines);
            (self.tell)(Event::Down(name.into()));
            *self.bell.0.lock().unwrap() += 1;
            self.bell.1.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;

    fn one(port: u16, other: u16, pair: u8) -> (Links, Receiver<Event>) {
        let (a, b) = channel();
        (Links::start(Net::here(port, other), vec![Peer { pair: [pair; 32], at: None, deaf: false }], move |e| drop(a.send(e))), b)
    }

    fn next(r: &Receiver<Event>, secs: u64) -> Option<Event> {
        r.recv_timeout(Duration::from_secs(secs)).ok()
    }

    #[test]
    fn they_find_each_other_talk_and_notice_when_one_goes() {
        let name = name_of(&[7; 32]);
        let (a, from_a) = one(48511, 48512, 7);
        std::thread::sleep(Duration::from_millis(200));
        let (b, from_b) = one(48512, 48511, 7);
        assert!(matches!(next(&from_a, 8), Some(Event::Up(n, _)) if n == name));
        assert!(matches!(next(&from_b, 8), Some(Event::Up(n, _)) if n == name));
        std::thread::sleep(Duration::from_millis(300)); // (if both had called at once, one line is gone by now)
        let long = "x".repeat(300_000);
        for n in 0..20 {
            assert!(a.say(&name, json!({ "n": n, "long": long })));
        }
        assert!(b.say(&name, json!("hello")));
        let heard = |r: &Receiver<Event>| loop {
            match next(r, 5) {
                Some(Event::Said(_, v)) => return v,
                Some(_) => {}
                None => panic!("nothing came"),
            }
        };
        for n in 0..20 {
            let v = heard(&from_b);
            assert!(v["n"] == n && v["long"].as_str().unwrap().len() == 300_000);
        }
        assert_eq!(heard(&from_a), json!("hello"));
        drop(b);
        loop {
            match next(&from_a, 5).expect("it's gone") {
                Event::Down(n) => break assert_eq!(n, name),
                _ => {}
            }
        }
        assert!(!a.is_up(&name));
        // It comes back.
        let (b, _from_b) = one(48512, 48511, 7);
        assert!(matches!(next(&from_a, 10), Some(Event::Up(..))));
        // And it's let go of. (If both had called at once, it's up a second time before that.)
        a.set_peers(vec![]);
        loop {
            match next(&from_a, 5).expect("it's let go of") {
                Event::Down(n) => break assert_eq!(n, name),
                e => assert!(matches!(e, Event::Up(..))),
            }
        }
        drop(b);
    }

    #[test]
    fn strangers_stay_strangers() {
        let (_a, from_a) = one(48513, 48514, 1);
        let (_b, from_b) = one(48514, 48513, 2);
        // Somebody who heard a call and repeats it, and somebody who only talks.
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, 48513)).unwrap();
        put(&mut s, json!({ "yield-sync": 1, "n": base64url(&[1; 16]), "k": base64url(&[4; 65]), "t": base64url(&[9; 32]) }).to_string().as_bytes()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert!(get(&mut s, 4096).is_none());
        assert!(next(&from_a, 2).is_none() && next(&from_b, 1).is_none());
    }

    #[test]
    fn nobody_syncs_with_themself() {
        let (a, from_a) = one(48517, 48518, 5);
        a.set_peers(vec![Peer { pair: [5; 32], at: Some((Ipv4Addr::LOCALHOST, 48517).into()), deaf: false }]);
        assert!(next(&from_a, 2).is_none());
    }

    #[test]
    fn a_call_says_nothing_about_who_calls() {
        let (a, _r) = one(48515, 48516, 3);
        let (x, y) = (a.0.shout(false).unwrap(), a.0.shout(false).unwrap());
        let (x, y): (Value, Value) = (serde_json::from_slice(&x).unwrap(), serde_json::from_slice(&y).unwrap());
        assert!(x["t"] != y["t"] && x["n"] != y["n"] && x.as_object().unwrap().len() == 5);
    }
}
