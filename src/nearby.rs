// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Another device of yours in the same Wi-Fi: finding it, and handing everything over to it.
//!
//! One waits, the other one looks for it. Both call out once a second (a broadcast over UDP) and answer each other, but only
//! while somebody has that page open: otherwise nothing listens. Then one connects to the other over TCP. Whichever can: a PC
//! often lets nobody in, but it can always connect to a phone itself, so the one that sends also asks to be called.
//!
//! What they say after that (each piece has its length in front, four bytes, the largest first):
//!   the sender:   {"yield-data":1,"name","system","promise"}   what its key will be, without showing it
//!   the receiver: {"yield-data":1,"name","system","key","nonce"}
//!   the sender:   {"key","nonce"}                              from here on everything is sealed (seal.rs)
//!   the sender:   {"about":{..},"size":n}                      and both show the same number
//!   the receiver: {"yes":true}                                 once somebody there said so
//!   the sender:   the package, in pieces of up to 64 KB
//!   the receiver: {"got":n}
//! The Android app has the same in `Nearby.kt`.

use crate::hash::{base64url, from_base64url};
use crate::seal::{self, Agreed, Key, Seal};
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 48317;
/// Where devices that are attached to each other meet (link.rs), and where they get to know each other first. (Two places, so a third one can be
/// added while the first two are connected.)
pub const SYNC: u16 = 48318;
pub const ATTACH: u16 = 48319;
/// The largest package that's taken, and the largest piece of one. What's said before anything is agreed on is short.
pub const MOST: usize = 64 << 20;
const PIECE: usize = 64 << 10;
const SHORT: usize = 4 << 10;
/// How long an answer may take that a program gives, and one that a person gives.
const SOON: Duration = Duration::from_secs(12);
const PATIENT: Duration = Duration::from_secs(300);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Who {
    pub name: String,
    /// "windows", "linux", "android" or "ios".
    pub system: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub who: Who,
    /// Whose it is, when it's about attaching devices: two phones can have the same name.
    pub from: String,
    id: String,
    at: SocketAddr,
}

impl Device {
    /// For test pictures.
    pub fn pretend(name: &str, system: &str) -> Device {
        Device { who: Who { name: name.into(), system: system.into() }, from: String::new(), id: name.into(), at: (Ipv4Addr::LOCALHOST, 9).into() }
    }
}

/// What happened, for whoever began it.
#[derive(PartialEq, Debug)]
pub enum Event {
    /// These wait for it.
    Found(Vec<Device>),
    /// Somebody is there, and this is the number both show. For the one that receives: what the other one has.
    Met(Who, String, Value),
    /// The other one said yes.
    Allowed,
    Part(f32),
    Got(Vec<u8>),
    Sent,
    Failed(Broke),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Broke {
    /// The other one said no.
    No,
    /// It can't be reached, or it went away.
    Gone,
    /// It speaks another language: one of the two is older.
    Other,
    /// Nothing can be opened here.
    Network(String),
}

pub type Result<T> = std::result::Result<T, Broke>;

/// Something random to call oneself by, or a key.
pub fn random() -> Option<[u8; 32]> {
    seal::random::<32>().ok()
}

/// How somebody who began it can have a say in it.
#[derive(Default)]
pub struct Talk {
    stop: AtomicBool,
    said: Mutex<(Option<Device>, Option<bool>)>,
    bell: Condvar,
}

impl Talk {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.bell.notify_all();
    }
    pub fn pick(&self, d: Device) {
        self.said.lock().unwrap().0 = Some(d);
    }
    pub fn answer(&self, yes: bool) {
        self.said.lock().unwrap().1 = Some(yes);
        self.bell.notify_all();
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Where it calls and listens.
#[derive(Clone)]
pub struct Net {
    /// This device's own addresses, one for each network it's in.
    pub homes: Vec<Ipv4Addr>,
    pub port: u16,
    /// Only for tests, where both are on one device: who else there is.
    pub others: Vec<SocketAddr>,
    /// What it's about: "yield-data" hands something over, "yield-attach" makes two devices know each other.
    word: &'static str,
    /// Who calls, so nobody finds themself when they look and wait at once.
    from: String,
}

impl Net {
    pub fn real() -> Net {
        // (A test stays on this PC: `YIELD_NEARBY=its port,the other ones'`. It would have Windows ask about the firewall.)
        let ports: Vec<u16> = std::env::var("YIELD_NEARBY").map(|v| v.split(',').filter_map(|p| p.parse().ok()).collect()).unwrap_or_default();
        if let [mine, first, more @ ..] = &ports[..] {
            let mut net = Net::here(*mine, *first);
            net.others.extend(more.iter().map(|p| SocketAddr::from((Ipv4Addr::LOCALHOST, *p))));
            return net;
        }
        Net { homes: if std::env::var_os("YIELD_OFFSCREEN").is_some() { vec![Ipv4Addr::LOCALHOST] } else { homes() }, port: PORT, others: vec![], word: "yield-data", from: String::new() }
    }

    /// The same for devices that are attached, or want to be. (For a test they're one port further.)
    pub fn attached(me: &str) -> Net {
        Net::beside(me, SYNC, 20)
    }

    /// The same for the page where devices are added.
    pub fn attaching(me: &str) -> Net {
        Net::beside(me, ATTACH, 40)
    }

    /// (`more`: while it's tried out on one computer, the ports are somewhere else, and these are that much further on.)
    fn beside(me: &str, port: u16, more: u16) -> Net {
        let n = Net::real();
        let port = if n.others.is_empty() { port } else { n.port + more };
        Net { port, others: n.others.iter().map(|o| SocketAddr::new(o.ip(), o.port() + more)).collect(), word: "yield-attach", from: me.into(), ..n }
    }

    pub fn here(port: u16, other: u16) -> Net {
        Net { homes: vec![Ipv4Addr::LOCALHOST], port, others: vec![(Ipv4Addr::LOCALHOST, other).into()], word: "yield-data", from: String::new() }
    }

    #[cfg(test)]
    pub fn about(self, word: &'static str, from: &str) -> Net {
        Net { word, from: from.into(), ..self }
    }

    pub fn alone(&self) -> bool {
        self.homes == [Ipv4Addr::LOCALHOST]
    }

    pub fn any(&self) -> Ipv4Addr {
        if self.alone() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }
    }
}

/// This device's addresses in the networks it's in.
fn homes() -> Vec<Ipv4Addr> {
    let mut all = addresses();
    // (The one that leads to the internet, in case the system doesn't list it. Nothing is sent for that.)
    let out = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).and_then(|_| s.local_addr()));
    if let Ok(IpAddr::V4(a)) = out.map(|a| a.ip()) {
        all.push(a);
    }
    all.retain(|a| !a.is_loopback() && !a.is_unspecified() && !a.is_link_local());
    all.sort();
    all.dedup();
    all
}

#[cfg(windows)]
fn addresses() -> Vec<Ipv4Addr> {
    use std::net::ToSocketAddrs;
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into());
    (name.as_str(), 0).to_socket_addrs().into_iter().flatten().filter_map(|a| if let IpAddr::V4(a) = a.ip() { Some(a) } else { None }).collect()
}

#[cfg(not(windows))]
fn addresses() -> Vec<Ipv4Addr> {
    let mut out = vec![];
    unsafe {
        let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut first) != 0 {
            return out;
        }
        let mut at = first;
        while !at.is_null() {
            let a = (*at).ifa_addr;
            if !a.is_null() && (*a).sa_family as i32 == libc::AF_INET {
                out.push(Ipv4Addr::from(u32::from_be((*(a as *const libc::sockaddr_in)).sin_addr.s_addr)));
            }
            at = (*at).ifa_next;
        }
        libc::freeifaddrs(first);
    }
    out
}

// ---------------------------------------------------------------- finding each other

/// What's called out. It fits in one packet.
struct Shout<'a> {
    id: &'a str,
    me: &'a Who,
    /// It has something to send; the other kind waits for it.
    sends: bool,
    port: u16,
    word: &'static str,
    from: &'a str,
}

impl Shout<'_> {
    /// `answer`: to somebody who called; that isn't answered again. `call`: that one should connect here itself.
    fn text(&self, answer: bool, call: Option<&str>) -> Vec<u8> {
        let mut v = json!({ self.word: 1, "from": self.from, "id": self.id, "name": self.me.name, "system": self.me.system, "role": if self.sends { "send" } else { "receive" }, "port": self.port });
        if answer {
            v["answer"] = true.into();
        }
        if let Some(c) = call {
            v["call"] = c.into();
        }
        v.to_string().into_bytes()
    }
}

/// Somebody's name, without what could play tricks on the screen.
fn plain(name: &str) -> String {
    let odd = |c: &char| c.is_control() || ('\u{200B}'..='\u{200F}').contains(c) || ('\u{202A}'..='\u{202E}').contains(c) || ('\u{2060}'..='\u{2069}').contains(c);
    let name: String = name.chars().filter(|c| !odd(c)).take(40).collect();
    if name.trim().is_empty() { "?".into() } else { name.trim().into() }
}

fn who(v: &Value) -> Who {
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    Who { name: plain(text("name")), system: text("system").chars().filter(char::is_ascii_alphanumeric).take(12).collect() }
}

struct Finder {
    /// Everybody's calls come in here.
    door: Option<UdpSocket>,
    /// One for each network. (The answers to a call come back to where it was called from, and a firewall lets those in.)
    calls: Vec<(UdpSocket, Vec<SocketAddr>)>,
    seen: Vec<(Device, Instant)>,
    last: Option<Instant>,
}

impl Finder {
    fn new(net: &Net) -> Finder {
        let quiet = |s: UdpSocket| s.set_nonblocking(true).map(|_| s).ok();
        // (Somebody else here may have it for a moment.)
        let door = (0..10).find_map(|n| {
            std::thread::sleep(Duration::from_millis(if n == 0 { 0 } else { 60 }));
            UdpSocket::bind((net.any(), net.port)).ok()
        }).and_then(quiet);
        let calls = net.homes.iter().filter_map(|home| {
            let s = UdpSocket::bind((*home, 0)).ok().and_then(quiet)?;
            let to = if net.alone() {
                net.others.clone()
            } else {
                let _ = s.set_broadcast(true);
                let [a, b, c, _] = home.octets();
                vec![(Ipv4Addr::BROADCAST, net.port).into(), (Ipv4Addr::new(a, b, c, 255), net.port).into()]
            };
            Some((s, to))
        }).collect();
        Finder { door, calls, seen: vec![], last: None }
    }

    /// Calls out if it's time to, and looks who else does. Returns whether there's a change, and who asks to be called.
    fn look(&mut self, me: &Shout, wanted: Option<&str>) -> (bool, Option<SocketAddr>) {
        if self.last.is_none_or(|l| l.elapsed() >= Duration::from_secs(1)) {
            self.last = Some(Instant::now());
            let text = me.text(false, wanted);
            for (s, to) in &self.calls {
                to.iter().for_each(|to| { let _ = s.send_to(&text, to); });
            }
        }
        let (mut news, mut call) = (false, None);
        let mut buffer = [0u8; 1500];
        for s in self.door.iter().chain(self.calls.iter().map(|c| &c.0)) {
            // (Not forever, however much comes in.)
            for _ in 0..64 {
                let Ok((n, from)) = s.recv_from(&mut buffer) else { break };
                let Some(v) = serde_json::from_slice::<Value>(&buffer[..n]).ok().filter(|v| v[me.word].is_u64()) else { continue };
                let (Some(id), Some(port), Some(role)) = (v["id"].as_str().filter(|i| !i.is_empty() && i.len() <= 32), v["port"].as_u64().and_then(|p| u16::try_from(p).ok()), v["role"].as_str()) else { continue };
                if id == me.id || (role == "send") == me.sends || !me.from.is_empty() && v["from"] == me.from {
                    continue; // itself, or somebody who wants the same
                }
                if v["answer"] != true {
                    let _ = s.send_to(&me.text(true, wanted), from);
                }
                let at = SocketAddr::new(from.ip(), port);
                if !me.sends && v["call"].as_str() == Some(me.id) {
                    call = Some(at);
                }
                let d = Device { who: who(&v), from: v["from"].as_str().unwrap_or_default().chars().take(60).collect(), id: id.into(), at };
                match self.seen.iter().position(|s| s.0.id == d.id) {
                    Some(n) => {
                        news |= self.seen[n].0 != d;
                        self.seen[n] = (d, Instant::now());
                    }
                    None if self.seen.len() < 20 => {
                        self.seen.push((d, Instant::now()));
                        news = true;
                    }
                    None => {}
                }
            }
        }
        let n = self.seen.len();
        self.seen.retain(|s| s.1.elapsed() < Duration::from_secs(5));
        (news || self.seen.len() != n, call)
    }

    fn found(&self) -> Vec<Device> {
        self.seen.iter().map(|s| s.0.clone()).collect()
    }
}

/// Opens the door for the other one to connect. (If the usual port is taken, any will do: it's said where.)
fn listen(net: &Net) -> Result<TcpListener> {
    let l = TcpListener::bind((net.any(), net.port)).or_else(|_| TcpListener::bind((net.any(), 0))).map_err(|e| Broke::Network(e.to_string()))?;
    l.set_nonblocking(true).map_err(|e| Broke::Network(e.to_string()))?;
    Ok(l)
}

// ---------------------------------------------------------------- pieces

struct Line<'a> {
    stream: TcpStream,
    talk: &'a Talk,
}

impl Line<'_> {
    fn new(stream: TcpStream, talk: &Talk) -> Result<Line<'_>> {
        let set = || {
            stream.set_nonblocking(false)?;
            stream.set_nodelay(true)?;
            stream.set_read_timeout(Some(Duration::from_millis(250)))?;
            stream.set_write_timeout(Some(SOON))
        };
        set().map_err(|_: std::io::Error| Broke::Gone)?;
        Ok(Line { stream, talk })
    }

    fn put(&mut self, piece: &[u8]) -> Result<()> {
        let head = (piece.len() as u32).to_be_bytes();
        self.stream.write_all(&[&head[..], piece].concat()).map_err(|_| Broke::Gone)
    }

    fn fill(&mut self, to: &mut [u8], until: Instant) -> Result<()> {
        let mut at = 0;
        while at < to.len() {
            if self.talk.stopped() || Instant::now() > until {
                return Err(Broke::Gone);
            }
            match self.stream.read(&mut to[at..]) {
                Ok(0) => return Err(Broke::Gone),
                Ok(n) => at += n,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Broke::Gone),
            }
        }
        Ok(())
    }

    fn get(&mut self, most: usize, within: Duration) -> Result<Vec<u8>> {
        let mut head = [0; 4];
        self.fill(&mut head, Instant::now() + within)?;
        let n = u32::from_be_bytes(head) as usize;
        if n > most {
            return Err(Broke::Other);
        }
        let mut out = vec![0; n];
        self.fill(&mut out, Instant::now() + SOON)?;
        Ok(out)
    }

    fn say(&mut self, v: &Value) -> Result<()> {
        self.put(v.to_string().as_bytes())
    }

    fn hear(&mut self) -> Result<Value> {
        let v: Value = serde_json::from_slice(&self.get(SHORT, SOON)?).map_err(|_| Broke::Other)?;
        Ok(v)
    }

    fn say_sealed(&mut self, seal: &mut Seal, v: &Value) -> Result<()> {
        let sealed = seal.close(v.to_string().as_bytes()).map_err(|_| Broke::Other)?;
        self.put(&sealed)
    }

    fn hear_sealed(&mut self, seal: &mut Seal, within: Duration) -> Result<Value> {
        let sealed = self.get(SHORT * 4, within)?;
        serde_json::from_slice(&seal.open(&sealed).map_err(|_| Broke::Other)?).map_err(|_| Broke::Other)
    }

    /// Whether the other one is still there, while somebody here thinks about it.
    fn there(&self) -> bool {
        let mut one = [0; 1];
        !matches!(self.stream.peek(&mut one), Ok(0)) && self.stream.take_error().is_ok_and(|e| e.is_none())
    }
}

fn bytes(v: &Value, key: &str) -> Result<Vec<u8>> {
    v[key].as_str().filter(|s| s.len() < 400).and_then(from_base64url).ok_or(Broke::Other)
}

fn oops(_: String) -> Broke {
    Broke::Other
}

// ---------------------------------------------------------------- the one that sends

/// Looks for devices that wait, and sends the package to the one that's picked. `about` is what's in it.
pub fn send(net: Net, me: Who, about: Value, package: Vec<u8>, tell: impl Fn(Event) + Send + Sync + 'static) -> Arc<Talk> {
    let talk = Arc::new(Talk::default());
    let t = talk.clone();
    let _ = std::thread::Builder::new().name("nearby".into()).spawn(move || {
        match reach(&net, &me, &t, &tell).and_then(|(stream, to)| hand_over(stream, net.word, &t, &me, &to, &about, &package, &tell)) {
            Ok(()) => tell(Event::Sent),
            Err(_) if t.stopped() => {}
            Err(e) => tell(Event::Failed(e)),
        }
    });
    talk
}

/// Finds them, waits for one to be picked, and gets to it: by connecting there, or by having it connect here.
fn reach(net: &Net, me: &Who, talk: &Talk, tell: &impl Fn(Event)) -> Result<(TcpStream, Who)> {
    let door = listen(net)?;
    let port = door.local_addr().map_err(|e| Broke::Network(e.to_string()))?.port();
    let (id, mut finder) = (name_of_its_own()?, Finder::new(net));
    if !net.from.is_empty() {
        // (This device waits as well, and that's who needs the door: here the answers are enough.)
        finder.door = None;
    }
    let (went, came) = std::sync::mpsc::channel::<TcpStream>();
    let mut picked: Option<(Device, Instant)> = None;
    loop {
        if talk.stopped() {
            return Err(Broke::Gone);
        }
        let shout = Shout { id: &id, me, sends: true, port, word: net.word, from: &net.from };
        let (news, _) = finder.look(&shout, picked.as_ref().map(|p| p.0.id.as_str()));
        match &picked {
            None => {
                if news {
                    tell(Event::Found(finder.found()));
                }
                if let Some(d) = talk.said.lock().unwrap().0.take() {
                    let (at, went) = (d.at, went.clone());
                    std::thread::spawn(move || TcpStream::connect_timeout(&at, Duration::from_secs(6)).map(|s| went.send(s)));
                    picked = Some((d, Instant::now()));
                }
            }
            Some((d, since)) => {
                if let Ok(s) = came.try_recv() {
                    return Ok((s, d.who.clone()));
                }
                // (Only the one that was picked.)
                if let Ok((s, _)) = door.accept().map(|s| (s.0, s.1)).and_then(|s| if s.1.ip() == d.at.ip() { Ok(s) } else { Err(ErrorKind::PermissionDenied.into()) }) {
                    return Ok((s, d.who.clone()));
                }
                if since.elapsed() > Duration::from_secs(9) {
                    return Err(Broke::Gone);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn name_of_its_own() -> Result<String> {
    Ok(base64url(&seal::random::<9>().map_err(oops)?))
}

#[allow(clippy::too_many_arguments)]
fn hand_over(stream: TcpStream, word: &str, talk: &Talk, me: &Who, to: &Who, about: &Value, package: &[u8], tell: &impl Fn(Event)) -> Result<()> {
    let mut line = Line::new(stream, talk)?;
    let (key, nonce) = (Key::new().map_err(oops)?, seal::random::<16>().map_err(oops)?);
    let public = key.public().map_err(oops)?;
    line.say(&json!({ word: 1, "name": me.name, "system": me.system, "promise": base64url(&seal::promise(&public, &nonce)) }))?;
    let v = line.hear()?;
    if v[word] != 1 {
        return Err(Broke::Other);
    }
    let (theirs, their_nonce) = (bytes(&v, "key")?, bytes(&v, "nonce")?);
    let who = Who { name: who(&v).name, ..to.clone() };
    line.say(&json!({ "key": base64url(&public), "nonce": base64url(&nonce) }))?;
    let Agreed { first: mut mine, second: mut other, number } = seal::agree(key, &theirs, (&public, &nonce), (&theirs, &their_nonce)).map_err(oops)?;
    line.say_sealed(&mut mine, &json!({ "about": about, "size": package.len() }))?;
    tell(Event::Met(who, number, Value::Null));
    let yes = line.hear_sealed(&mut other, PATIENT)?;
    if yes["yes"] != true {
        return Err(Broke::No);
    }
    tell(Event::Allowed);
    let mut said = Instant::now();
    for (n, piece) in package.chunks(PIECE).enumerate() {
        if talk.stopped() {
            return Err(Broke::Gone);
        }
        line.put(&mine.close(piece).map_err(oops)?)?;
        if said.elapsed() > Duration::from_millis(60) {
            said = Instant::now();
            tell(Event::Part(((n + 1) * PIECE) as f32 / package.len().max(1) as f32));
        }
    }
    let got = line.hear_sealed(&mut other, Duration::from_secs(60))?;
    if got["got"].as_u64() == Some(package.len() as u64) { Ok(()) } else { Err(Broke::Other) }
}

// ---------------------------------------------------------------- the one that receives

/// Waits for somebody who has something to send, asks (`Event::Met`), and takes it if the answer is yes.
pub fn receive(net: Net, me: Who, tell: impl Fn(Event) + Send + Sync + 'static) -> Arc<Talk> {
    let talk = Arc::new(Talk::default());
    let t = talk.clone();
    let _ = std::thread::Builder::new().name("nearby".into()).spawn(move || {
        let wait = || -> Result<Option<Vec<u8>>> {
            let door = listen(&net)?;
            let port = door.local_addr().map_err(|e| Broke::Network(e.to_string()))?.port();
            let (id, mut finder) = (name_of_its_own()?, Finder::new(&net));
            // (Whoever connects and then says nothing sensible doesn't end the waiting; nor does somebody who's told no.)
            let mut called: Option<(SocketAddr, Instant)> = None;
            loop {
                if t.stopped() {
                    return Ok(None);
                }
                let (_, call) = finder.look(&Shout { id: &id, me: &me, sends: false, port, word: net.word, from: &net.from }, None);
                let mut stream = door.accept().ok().map(|s| s.0);
                if let (None, Some(at)) = (&stream, call.filter(|at| called.is_none_or(|c| c.0 != *at || c.1.elapsed() > Duration::from_secs(10)))) {
                    called = Some((at, Instant::now()));
                    stream = TcpStream::connect_timeout(&at, Duration::from_secs(3)).ok();
                }
                if let Some(s) = stream {
                    match take(s, net.word, &t, &me, &tell) {
                        Ok(got) => return Ok(Some(got)),
                        Err((true, e)) => return Err(e),
                        Err((false, _)) => {}
                    }
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        };
        match wait() {
            Ok(Some(got)) => tell(Event::Got(got)),
            Ok(None) => {}
            Err(_) if t.stopped() => {}
            Err(e) => tell(Event::Failed(e)),
        }
    });
    talk
}

/// (Whether somebody was asked already, and what went wrong.)
fn take(stream: TcpStream, word: &str, talk: &Talk, me: &Who, tell: &impl Fn(Event)) -> std::result::Result<Vec<u8>, (bool, Broke)> {
    let early = |e: Broke| (false, e);
    let late = |e: Broke| (true, e);
    let mut line = Line::new(stream, talk).map_err(early)?;
    let v = line.hear().map_err(early)?;
    let promise = bytes(&v, "promise").map_err(early)?;
    let from = who(&v);
    let (key, nonce) = (Key::new().map_err(oops).map_err(early)?, seal::random::<16>().map_err(oops).map_err(early)?);
    let public = key.public().map_err(oops).map_err(early)?;
    line.say(&json!({ word: 1, "name": me.name, "system": me.system, "key": base64url(&public), "nonce": base64url(&nonce) })).map_err(early)?;
    if v[word] != 1 {
        return Err((false, Broke::Other)); // (a newer one: it's been told which one this is)
    }
    let v = line.hear().map_err(early)?;
    let (theirs, their_nonce) = (bytes(&v, "key").map_err(early)?, bytes(&v, "nonce").map_err(early)?);
    if !seal::same(&seal::promise(&theirs, &their_nonce), &promise) {
        return Err((false, Broke::Other)); // that's not the key it said it would be
    }
    let Agreed { first: mut other, second: mut mine, number } = seal::agree(key, &theirs, (&theirs, &their_nonce), (&public, &nonce)).map_err(oops).map_err(early)?;
    let v = line.hear_sealed(&mut other, SOON).map_err(early)?;
    let size = v["size"].as_u64().unwrap_or(u64::MAX) as usize;
    if size > MOST {
        return Err((false, Broke::Other));
    }
    talk.said.lock().unwrap().1 = None;
    tell(Event::Met(from, number, v["about"].clone()));
    // Somebody has to say yes.
    let until = Instant::now() + PATIENT;
    let yes = loop {
        let said = talk.said.lock().unwrap();
        let (said, _) = talk.bell.wait_timeout_while(said, Duration::from_millis(300), |s| s.1.is_none() && !talk.stopped()).unwrap();
        if let Some(yes) = said.1 {
            break yes;
        }
        drop(said);
        if talk.stopped() || Instant::now() > until || !line.there() {
            return Err((true, Broke::Gone));
        }
    };
    line.say_sealed(&mut mine, &json!({ "yes": yes })).map_err(late)?;
    if !yes {
        return Err((false, Broke::No));
    }
    let (mut out, mut said) = (Vec::with_capacity(size.min(4 << 20)), Instant::now());
    while out.len() < size {
        let piece = line.get(PIECE + 64, SOON).map_err(late)?;
        let piece = other.open(&piece).map_err(oops).map_err(late)?;
        if piece.is_empty() || out.len() + piece.len() > size {
            return Err((true, Broke::Other));
        }
        out.extend(piece);
        if said.elapsed() > Duration::from_millis(60) {
            said = Instant::now();
            tell(Event::Part(out.len() as f32 / size as f32));
        }
    }
    line.say_sealed(&mut mine, &json!({ "got": out.len() })).map_err(late)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    fn me(name: &str) -> Who {
        Who { name: name.into(), system: "windows".into() }
    }

    fn begin(ports: (u16, u16), package: &[u8]) -> (Arc<Talk>, Receiver<Event>, Arc<Talk>, Receiver<Event>) {
        let ((a, b), (c, d)) = (channel(), channel());
        let r = receive(Net::here(ports.0, ports.1), me("the phone"), move |e| { let _ = c.send(e); });
        let s = send(Net::here(ports.1, ports.0), me("the\u{202E} PC\n"), json!({ "liked": 3 }), package.to_vec(), move |e| { let _ = a.send(e); });
        (s, b, r, d)
    }

    fn next(r: &Receiver<Event>, want: impl Fn(&Event) -> bool) -> Event {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let e = r.recv_timeout(until.saturating_duration_since(Instant::now())).expect("something should happen");
            if want(&e) {
                return e;
            }
            assert!(!matches!(e, Event::Failed(_)), "{e:?}");
        }
    }

    #[test]
    fn one_waits_and_the_other_finds_it() {
        let package: Vec<u8> = (0..300_000u32).map(|n| (n * 7 % 251) as u8).collect();
        let (s, from_s, r, from_r) = begin((48411, 48412), &package);
        let Event::Found(all) = next(&from_s, |e| matches!(e, Event::Found(d) if !d.is_empty())) else { panic!() };
        assert_eq!((all.len(), all[0].who.name.as_str()), (1, "the phone"));
        s.pick(all[0].clone());
        let Event::Met(who, number, about) = next(&from_r, |e| matches!(e, Event::Met(..))) else { panic!() };
        // (A name can't turn the words around it, or begin a new line.)
        assert_eq!((who.name.as_str(), about["liked"].as_u64()), ("the PC", Some(3)));
        let Event::Met(to, same, _) = next(&from_s, |e| matches!(e, Event::Met(..))) else { panic!() };
        assert_eq!((to.name.as_str(), &same), ("the phone", &number));
        r.answer(true);
        next(&from_s, |e| *e == Event::Allowed);
        let Event::Got(got) = next(&from_r, |e| matches!(e, Event::Got(_))) else { panic!() };
        assert!(got == package);
        next(&from_s, |e| *e == Event::Sent);
    }

    #[test]
    fn no_means_no_and_it_goes_on_waiting() {
        let (s, from_s, r, from_r) = begin((48413, 48414), b"{}");
        let Event::Found(all) = next(&from_s, |e| matches!(e, Event::Found(d) if !d.is_empty())) else { panic!() };
        s.pick(all[0].clone());
        next(&from_r, |e| matches!(e, Event::Met(..)));
        r.answer(false);
        let e = next(&from_s, |e| matches!(e, Event::Failed(_) | Event::Sent));
        assert_eq!(e, Event::Failed(Broke::No));
        // Another one can still come.
        let (a, b) = channel();
        let s = send(Net::here(48415, 48413), me("the other PC"), Value::Null, b"[1]".to_vec(), move |e| { let _ = a.send(e); });
        let Event::Found(all) = next(&b, |e| matches!(e, Event::Found(d) if !d.is_empty())) else { panic!() };
        s.pick(all[0].clone());
        let Event::Met(who, ..) = next(&from_r, |e| matches!(e, Event::Met(..))) else { panic!() };
        assert_eq!(who.name, "the other PC");
        r.answer(true);
        assert_eq!(next(&from_r, |e| matches!(e, Event::Got(_))), Event::Got(b"[1]".to_vec()));
        r.stop();
    }

    /// Somebody who connects and talks nonsense doesn't end the waiting, and never gets to ask anybody.
    #[test]
    fn nonsense_is_not_asked_about() {
        let (a, b) = channel();
        let r = receive(Net::here(48416, 48417), me("the phone"), move |e| { let _ = a.send(e); });
        std::thread::sleep(Duration::from_millis(200));
        let connect = || TcpStream::connect((Ipv4Addr::LOCALHOST, 48416)).unwrap();
        connect().write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut s = connect();
        // It promises one key, and shows another.
        let mut say = |v: Value| { let t = v.to_string(); s.write_all(&[&(t.len() as u32).to_be_bytes()[..], t.as_bytes()].concat()).unwrap(); };
        let k = Key::new().unwrap().public().unwrap();
        say(json!({ "yield-data": 1, "name": "x", "system": "windows", "promise": base64url(&[1; 32]) }));
        say(json!({ "key": base64url(&k), "nonce": base64url(&[2; 16]) }));
        assert!(b.recv_timeout(Duration::from_secs(2)).is_err());
        r.stop();
    }

    /// The firewall lets nobody in at the one that waits: it's asked to connect itself.
    #[test]
    fn the_one_that_waits_can_call_back() {
        let (a, b) = channel();
        let (c, d) = channel();
        // (It says it listens at a port where nobody is.)
        let me_r = me("the PC");
        let net = Net::here(48418, 48419);
        let t = Arc::new(Talk::default());
        let talk = t.clone();
        std::thread::spawn(move || {
            let mut finder = Finder::new(&net);
            loop {
                let (_, call) = finder.look(&Shout { id: "waits", me: &me_r, sends: false, port: 1, word: "yield-data", from: "" }, None);
                if let Some(s) = call.and_then(|at| TcpStream::connect_timeout(&at, Duration::from_secs(2)).ok()) {
                    let _ = c.send(take(s, "yield-data", &talk, &me_r, &|e| if matches!(e, Event::Met(..)) { talk.answer(true) }).map_err(|e| e.1));
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        let s = send(Net::here(48419, 48418), me("the phone"), Value::Null, b"hello".to_vec(), move |e| { let _ = a.send(e); });
        let Event::Found(all) = next(&b, |e| matches!(e, Event::Found(d) if !d.is_empty())) else { panic!() };
        s.pick(all[0].clone());
        next(&b, |e| *e == Event::Sent);
        assert_eq!(d.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(), b"hello");
        drop(t);
    }
}
