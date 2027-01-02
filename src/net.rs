// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Web requests, through Windows' own TLS (on Linux rustls). Everything here blocks: it runs on worker threads.

use crate::proxy::Way;
use serde_json::Value;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use ureq::config::IpFamily;
use ureq::tls::TlsConfig;

pub const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";

#[derive(Debug, Clone)]
pub enum Error {
    /// Nothing answered: no internet, or the server is gone.
    Down(String),
    Status(u16),
    /// YouTube turned us away whichever way it was asked: it's refusing for now, not this one song. With what was refused.
    Refused(String),
    /// The rest of a song is only there as another file: it has to start over with that one.
    OtherFile,
    Other(String),
}

/// Why there's nothing to show, although there may well be something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Silent {
    /// Too much was asked from this connection: YouTube turns it away for a while.
    Limited,
    /// Nobody answered.
    Down,
}

impl Error {
    pub fn silent(&self) -> Silent {
        if matches!(self, Error::Refused(_) | Error::Status(403 | 429)) { Silent::Limited } else { Silent::Down }
    }

    /// The reason in a few plain words, when there's one worth saying.
    pub fn plain(&self) -> Option<&'static str> {
        Some(match self {
            Error::Refused(_) if self.wants_sign_in() => "YouTube wants a sign-in from this connection",
            Error::Refused(_) => "YouTube is refusing right now. Try again in a few minutes, or without a VPN",
            Error::Status(403) => "the server refused, try again in a few minutes",
            Error::Status(429) => "too many requests, try again in a minute",
            Error::Status(404 | 410) => "it isn't there any more",
            Error::Down(_) if crate::proxy::is_own() => "nothing came back through the proxy",
            Error::Down(_) | Error::Status(_) => "the server didn't answer",
            Error::Other(s) if s.contains("os error 2)") || s.contains("isn't there any more") => "the file is gone",
            Error::Other(s) if s.contains(if cfg!(windows) { "os error 5)" } else { "os error 13)" }) => crate::lang::here("Windows didn't allow it", "the system didn't allow it"),
            Error::Other(s) if s.contains("os error") => "the file is in use or the disk is full",
            _ => return None,
        })
    }

    /// YouTube takes this connection for one it doesn't trust, and wants to know who's asking.
    pub fn wants_sign_in(&self) -> bool {
        matches!(self, Error::Refused(s) if s.contains(crate::lookup::SIGN_IN))
    }

    /// YouTube said no to this step.
    pub fn refused_at(self, step: &str) -> Error {
        match self {
            Error::Status(n @ (403 | 429)) => Error::Refused(format!("{step}: HTTP {n}")),
            e => e,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Down(s) => write!(f, "no connection ({s})"),
            Error::Status(n) => write!(f, "HTTP {n}"),
            Error::Refused(s) => write!(f, "YouTube refused ({s})"),
            Error::OtherFile => write!(f, "the rest is only there as another file"),
            Error::Other(s) => write!(f, "{s}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn other<T>(s: impl Into<String>) -> Result<T> {
    Err(Error::Other(s.into()))
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(n) => Error::Status(n),
            ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => Error::Down(e.to_string()),
            e => Error::Other(e.to_string()),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Down(e.to_string())
    }
}

fn tls() -> TlsConfig {
    #[cfg(windows)]
    return TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    #[cfg(not(windows))]
    TlsConfig::default()
}

/// No cookies: YouTube hands the same visitor back to whoever returns its cookie.
pub static AGENT: Lines = Lines(Mutex::new(Vec::new()), AtomicBool::new(false));

struct Line {
    /// The proxy it goes through (see proxy.rs).
    way: Option<Way>,
    agent: ureq::Agent,
    used: Instant,
}

/// The connections to the internet, and when they were last used. They're shared, so the next request goes out at once.
/// Whether they're only over IPv4 comes last.
pub struct Lines(Mutex<Vec<Line>>, AtomicBool);

impl Lines {
    fn now(&self, url: &str) -> ureq::Agent {
        let way = crate::proxy::way_for(url);
        let mut l = self.0.lock().unwrap();
        if let Some(l) = l.iter_mut().find(|l| l.way == way) {
            l.used = Instant::now();
            return l.agent.clone();
        }
        let agent = agent(self.1.load(Ordering::Relaxed), way.as_ref());
        l.push(Line { way, agent: agent.clone(), used: Instant::now() });
        agent
    }

    pub fn get(&self, url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.now(url).get(url)
    }

    pub fn post(&self, url: &str) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        self.now(url).post(url)
    }

    /// Only IPv4 from now on, or whatever there is again. (What's under way goes on as it is.)
    pub fn only_four(&self, on: bool) {
        if self.1.swap(on, Ordering::Relaxed) != on {
            self.forget();
        }
    }

    /// The next request opens a new connection. (What's under way holds on to its own.)
    pub fn forget(&self) {
        let old = std::mem::take(&mut *self.0.lock().unwrap());
        drop(old); // (nobody has to wait while they close)
    }

    /// Nothing was asked for in a while: what's still open is closed.
    pub fn rest(&self) {
        let mut l = self.0.lock().unwrap();
        let old: Vec<Line> = l.extract_if(.., |l| l.used.elapsed() > Duration::from_secs(25)).collect();
        if l.is_empty() {
            *l = Vec::new();
        }
        drop(l);
        drop(old);
    }
}

pub fn agent(only_four: bool, way: Option<&Way>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(tls())
        .proxy(way.and_then(Way::made))
        .ip_family(if only_four { IpFamily::Ipv4Only } else { IpFamily::Any })
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        // (Every open connection has this much room, twice. Usually it would be half a megabyte for each.)
        .input_buffer_size(32 << 10)
        .output_buffer_size(16 << 10)
        .max_idle_connections(6)
        .max_idle_connections_per_host(4)
        .build()
        .new_agent()
}

/// Asks YouTube for a sign of life through a proxy. Returns how many milliseconds it took.
pub fn through(way: &Way) -> Result<f64> {
    allowed()?;
    let since = Instant::now();
    agent(false, Some(way)).get("https://www.youtube.com/generate_204").header("User-Agent", BROWSER).config().timeout_global(Some(Duration::from_secs(12))).build().call()?;
    Ok(since.elapsed().as_secs_f64() * 1000.0)
}

fn read_all(mut resp: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Vec<u8>> {
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Status(status));
    }
    let mut out = Vec::new();
    resp.body_mut().as_reader().take(limit).read_to_end(&mut out)?;
    Ok(out)
}

fn names_itself(headers: &[(&str, &str)]) -> bool {
    headers.iter().any(|h| h.0.eq_ignore_ascii_case("user-agent"))
}

/// Offline mode: nothing is asked of the internet.
pub static OFFLINE: AtomicBool = AtomicBool::new(false);

pub fn is_offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// There's no internet, as far as this PC knows.
pub static LOST: AtomicBool = AtomicBool::new(false);

/// Nothing can be fetched: there's no internet, or offline mode is on.
pub fn gone() -> bool {
    is_offline() || LOST.load(Ordering::Relaxed)
}

/// (A test takes the internet away with a file.)
fn cut() -> bool {
    static FILE: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(|| std::env::var_os("YIELD_OFFSCREEN").and(std::env::var_os("YIELD_DATA_DIR")).map(|d| std::path::Path::new(&d).join("no-net")));
    FILE.as_ref().is_some_and(|f| f.exists())
}

/// (A test has YouTube refuse some of the steps, named in a file.)
pub fn refuses(step: &str) -> Result<()> {
    static FILE: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(|| std::env::var_os("YIELD_OFFSCREEN").and(std::env::var_os("YIELD_DATA_DIR")).map(|d| std::path::Path::new(&d).join("refuse")));
    let refused = FILE.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|s| s.split_whitespace().any(|w| w == step));
    if refused { Err(Error::Status(403)) } else { Ok(()) }
}

pub fn allowed() -> Result<()> {
    if cut() {
        return Err(Error::Down("a test without internet".into()));
    }
    if is_offline() { Err(Error::Down("offline mode is on".into())) } else { Ok(()) }
}

pub fn get_bytes(url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
    allowed()?;
    let mut req = AGENT.get(url);
    if !names_itself(headers) {
        req = req.header("User-Agent", BROWSER);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    read_all(req.call()?, 64 << 20)
}

pub fn get_text(url: &str, headers: &[(&str, &str)]) -> Result<String> {
    Ok(String::from_utf8_lossy(&get_bytes(url, headers)?).into_owned())
}

/// Where a link ends up after all it was sent on to, what the server said there, and that page.
pub fn follow(url: &str) -> Result<(String, u16, String)> {
    use ureq::ResponseExt;
    allowed()?;
    let mut resp = AGENT.get(url).header("User-Agent", BROWSER).call()?;
    let (at, status) = (resp.get_uri().to_string(), resp.status().as_u16());
    let mut page = Vec::new();
    resp.body_mut().as_reader().take(16 << 20).read_to_end(&mut page)?;
    Ok((at, status, String::from_utf8_lossy(&page).into_owned()))
}

pub fn get_json(url: &str, headers: &[(&str, &str)]) -> Result<Value> {
    serde_json::from_slice(&get_bytes(url, headers)?).map_err(|e| Error::Other(e.to_string()))
}

pub fn post_json(url: &str, body: &Value, headers: &[(&str, &str)]) -> Result<Value> {
    allowed()?;
    let mut req = AGENT.post(url).header("Content-Type", "application/json");
    if !names_itself(headers) {
        req = req.header("User-Agent", BROWSER);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let bytes = read_all(req.send(body.to_string().as_bytes())?, 64 << 20)?;
    serde_json::from_slice(&bytes).map_err(|e| Error::Other(e.to_string()))
}

/// Where YouTube's phone apps ask. It knows all that the websites' addresses do, and answers on some networks where those
/// only say 403.
const PHONES: &str = "youtubei.googleapis.com";

/// Which of the two is asked, and when both said 403.
struct Detour {
    phones: AtomicBool,
    neither: Mutex<Option<Instant>>,
}

static DETOUR: Detour = Detour { phones: AtomicBool::new(false), neither: Mutex::new(None) };

impl Detour {
    /// Asks the usual address, or the other one if this one says 403. The one that answers is asked first from then on.
    /// (Only for a 403: with "too many requests", asking somewhere else would just be more of them.)
    fn ask<T>(&self, usual: &str, ask: impl Fn(&str) -> Result<T>) -> Result<T> {
        let phones = self.phones.load(Ordering::Relaxed);
        let (first, other) = if phones { (PHONES, usual) } else { (usual, PHONES) };
        let answer = ask(first);
        if !matches!(answer, Err(Error::Status(403))) || self.neither.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(600)) {
            return answer;
        }
        let second = ask(other);
        let refused = matches!(second, Err(Error::Status(403)));
        *self.neither.lock().unwrap() = refused.then(Instant::now);
        if second.is_ok() {
            self.phones.store(!phones, Ordering::Relaxed);
            crate::store::log(&format!("youtube: {first} says 403, {other} answers"));
        } else if refused {
            crate::store::log(&format!("youtube: {first} and {other} both say 403"));
        }
        if second.is_ok() { second } else { answer }
    }
}

/// YouTube's websites say 403 here: what's only there needn't be tried.
pub fn detoured() -> bool {
    DETOUR.phones.load(Ordering::Relaxed)
}

/// Who YouTube's websites take this app for: a number out of their first answer, which a browser sends back with every
/// question after that. Without it every question looks like somebody else's first one, and a connection with many of those
/// is turned away sooner. It's kept for the next start, for a week.
static GUEST: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| {
    let (at, v): (i64, String) = crate::store::load(GUEST_FILE);
    Mutex::new((!v.is_empty() && (0..7 * 24 * 3600).contains(&(crate::store::now_secs() - at))).then_some(v))
});
const GUEST_FILE: &str = "web-visitor.json";

/// Searches are what YouTube refuses first, for the whole connection, while everything else still works.
static NO_SEARCH: LazyLock<Mutex<crate::manners::Searches>> = LazyLock::new(Mutex::default);

/// Somebody wants it now: one search may go out again, if the last one is long enough ago.
pub fn knock_search(apart: Duration) {
    NO_SEARCH.lock().unwrap().knock(apart, Instant::now());
}

/// How long no search goes out, because YouTube refused one.
pub fn search_rests() -> Option<Duration> {
    NO_SEARCH.lock().unwrap().rests(Instant::now())
}

/// Who asks: one of YouTube's own websites, in the version of today. Which country that's from isn't said: YouTube goes by the
/// connection, and "US" for everybody was wrong for most.
pub fn website(name: &str) -> Value {
    let (y, m, d) = crate::store::civil(crate::store::now_secs() / 86_400);
    let v = if name == "WEB" { format!("2.{y}{m:02}{d:02}.00.00") } else { format!("1.{y}{m:02}{d:02}.01.00") };
    serde_json::json!({ "client": { "clientName": name, "clientVersion": v, "hl": "en" } })
}

/// Whether there's room for a search nobody waits for.
pub fn room_to_search() -> bool {
    let now = Instant::now();
    NO_SEARCH.lock().unwrap().is_open(now) && ASKED.lock().unwrap().of("search", now) < 40
}

/// What was asked of YouTube in the last hour.
static ASKED: LazyLock<Mutex<crate::manners::Count>> = LazyLock::new(Mutex::default);

pub fn asked() -> (usize, String) {
    ASKED.lock().unwrap().say(Instant::now())
}

/// A lot was asked already: what nobody waits for is left for later. (YouTube takes about a thousand questions an hour from
/// somebody without an account.)
pub fn crowded() -> bool {
    ASKED.lock().unwrap().many(Instant::now()) >= 400
}

/// It said no: how much was asked before that goes into the log, now and then.
fn say_asked(endpoint: &str, status: u16) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if last.is_none_or(|l| l.elapsed() > Duration::from_secs(600)) {
        *last = Some(Instant::now());
        crate::store::log(&format!("youtube: {endpoint} says {status}; asked in the last hour: {}", asked().1));
    }
}

/// Asks YouTube something, as its own websites and apps do.
pub fn youtube(host: &str, endpoint: &str, body: &Value, headers: &[(&str, &str)]) -> Result<Value> {
    let search = endpoint == "search";
    let ask = |body: &Value| DETOUR.ask(host, |host| {
        allowed()?;
        if search && !NO_SEARCH.lock().unwrap().may(Instant::now()) {
            return Err(Error::Status(403));
        }
        ASKED.lock().unwrap().add(endpoint, Instant::now());
        let answer = refuses(host).and_then(|_| refuses(endpoint)).and_then(|_| post_json(&format!("https://{host}/youtubei/v1/{endpoint}?prettyPrint=false"), body, headers));
        if let Err(Error::Status(n @ (403 | 429))) = &answer {
            say_asked(endpoint, *n);
        }
        if search && !matches!(answer, Err(Error::Down(_))) {
            NO_SEARCH.lock().unwrap().said(matches!(answer, Err(Error::Status(403 | 429))), Instant::now());
        }
        answer
    });
    let web = endpoint != "visitor_id" && body.pointer("/context/client/clientName").and_then(Value::as_str).is_some_and(|c| c.starts_with("WEB"));
    if !web {
        return ask(body);
    }
    let guest = GUEST.lock().unwrap().clone();
    let answer = match &guest {
        Some(g) => {
            let mut body = body.clone();
            body["context"]["client"]["visitorData"] = g.as_str().into();
            ask(&body)
        }
        None => ask(body),
    };
    match &answer {
        Ok(v) if guest.is_none() => {
            if let Some(g) = v.pointer("/responseContext/visitorData").and_then(Value::as_str).filter(|g| !g.is_empty()) {
                *GUEST.lock().unwrap() = Some(g.into());
                crate::store::save(GUEST_FILE, &(crate::store::now_secs(), g));
            }
        }
        // (One that isn't welcome any more isn't kept for a week.)
        Err(Error::Status(403)) if guest.is_some() => *GUEST.lock().unwrap() = None,
        _ => {}
    }
    answer
}

pub fn post_form(url: &str, form: &[(&str, &str)], headers: &[(&str, &str)]) -> Result<Value> {
    allowed()?;
    let mut req = AGENT.post(url).header("User-Agent", BROWSER);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let bytes = read_all(req.send_form(form.iter().copied())?, 16 << 20)?;
    serde_json::from_slice(&bytes).map_err(|e| Error::Other(e.to_string()))
}

/// Wakes `watch` to look again, when a request got no answer.
static DOUBT: std::sync::Mutex<Option<std::sync::mpsc::Sender<bool>>> = std::sync::Mutex::new(None);

/// Nothing answered: whether there's internet is tried, whatever the system says.
pub fn doubt() {
    if let Some(s) = &*DOUBT.lock().unwrap() {
        let _ = s.send(true);
    }
}

/// Tells when this PC loses the internet, or gets it back (and how it is now).
pub fn watch(said: fn(bool)) {
    let (send, changed) = std::sync::mpsc::channel();
    *DOUBT.lock().unwrap() = Some(send.clone());
    std::thread::spawn(move || {
        link::tell(send);
        // (A test that pulls the plug wants it noticed at once. One that measures, YIELD_OFFSCREEN=calm, wants nothing that
        // isn't there otherwise: asking four times a second was most of what Yield did while it had nothing to do.)
        let test = std::env::var_os("YIELD_OFFSCREEN").is_some_and(|v| v != "calm");
        let (mut was, mut try_it) = (None, false);
        loop {
            // The system knows when there's no network. When it says there's only a local one it may be wrong (with a VPN,
            // say), and it doesn't always notice that the internet behind it is gone: then it's tried.
            let on = !cut() && match link::state() {
                link::State::None => false,
                link::State::Internet if !try_it => true,
                _ => answers(),
            };
            if on {
                try_it = false;
            }
            if was != Some(on) {
                was = Some(on);
                said(on);
            }
            // Back on, nobody may tell: it's looked at now and then.
            let wait = if test { Duration::from_millis(250) } else if on { Duration::from_secs(24 * 3600) } else { Duration::from_secs(8) };
            if let Ok(doubted) = changed.recv_timeout(wait) {
                try_it |= doubted;
                while let Ok(more) = changed.try_recv() {
                    try_it |= more;
                }
            }
        }
    });
}

/// What the system knows about the network.
mod link {
    use std::sync::mpsc::Sender;

    pub enum State {
        None,
        Internet,
        /// (Linux only knows of a way out, not whether there's something at its end.)
        Perhaps,
    }

    #[cfg(windows)]
    pub fn state() -> State {
        use windows::Networking::Connectivity::{NetworkConnectivityLevel as Level, NetworkInformation};
        match NetworkInformation::GetInternetConnectionProfile() {
            Err(_) => State::None,
            Ok(p) if matches!(p.GetNetworkConnectivityLevel(), Ok(Level::InternetAccess)) => State::Internet,
            Ok(_) => State::Perhaps,
        }
    }

    /// Says `false` whenever something changes.
    #[cfg(windows)]
    pub fn tell(send: Sender<bool>) {
        use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = send.send(false);
            Ok(())
        }));
    }

    #[cfg(not(windows))]
    pub fn state() -> State {
        // A way out: a route to everywhere, that isn't one to nowhere.
        let four = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
        let six = std::fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
        let out = four.lines().skip(1).any(|l| {
            let mut p = l.split_whitespace();
            (p.next(), p.next()).1 == Some("00000000")
        }) || six.lines().any(|l| l.starts_with(&"0".repeat(32)) && l.split_whitespace().nth(1) == Some("00") && !l.trim_end().ends_with(" lo"));
        if out { State::Perhaps } else { State::None }
    }

    /// Says `false` whenever something changes: the kernel tells of every new address and route.
    #[cfg(not(windows))]
    pub fn tell(send: Sender<bool>) {
        std::thread::spawn(move || unsafe {
            let s = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_ROUTE);
            let mut a: libc::sockaddr_nl = std::mem::zeroed();
            a.nl_family = libc::AF_NETLINK as _;
            a.nl_groups = (libc::RTMGRP_IPV4_ROUTE | libc::RTMGRP_IPV6_ROUTE | libc::RTMGRP_IPV4_IFADDR) as u32;
            if s < 0 || libc::bind(s, &a as *const _ as _, size_of_val(&a) as u32) != 0 {
                return;
            }
            let mut b = [0u8; 8192];
            while libc::recv(s, b.as_mut_ptr() as _, b.len(), 0) > 0 {
                // (They come in bunches.)
                std::thread::sleep(std::time::Duration::from_millis(400));
                while libc::recv(s, b.as_mut_ptr() as _, b.len(), libc::MSG_DONTWAIT) > 0 {}
                if send.send(false).is_err() {
                    break;
                }
            }
            libc::close(s);
        });
    }
}

/// Whether the internet is there at all.
fn answers() -> bool {
    !cut() && AGENT.get("https://www.youtube.com/generate_204").header("User-Agent", BROWSER).call().is_ok()
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// "&amp;" and the like, as they're read.
pub fn unescape_html(s: &str) -> String {
    [("&quot;", "\""), ("&#39;", "'"), ("&apos;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&nbsp;", " "), ("&amp;", "&")].iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}

pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(n) => {
                out.push(n);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Every value under `key`, however deep (YouTube's answers are nested a dozen levels).
pub fn find_all<'a>(node: &'a Value, key: &str) -> Vec<&'a Value> {
    fn walk<'a>(node: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
        match node {
            Value::Object(o) => {
                for (k, v) in o {
                    if k == key && !v.is_null() {
                        out.push(v);
                    }
                    walk(v, key, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, key, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(node, key, &mut out);
    out
}

/// The first value under `key`.
pub fn find<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    match node {
        Value::Object(o) => o.iter().find_map(|(k, v)| if k == key && !v.is_null() { Some(v) } else { find(v, key) }),
        Value::Array(a) => a.iter().find_map(|v| find(v, key)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn turned_away_is_not_the_same_as_no_answer() {
        for e in [Error::Refused("Vision".into()), Error::Status(403), Error::Status(429)] {
            assert_eq!(e.silent(), Silent::Limited);
        }
        for e in [Error::Down("no route".into()), Error::Status(500), Error::Other("expected value at line 1".into())] {
            assert_eq!(e.silent(), Silent::Down);
        }
    }

    #[test]
    fn a_403_goes_around() {
        let d = Detour { phones: AtomicBool::new(false), neither: Mutex::new(None) };
        let asked = RefCell::new(vec![]);
        // Somebody answers, or says this.
        let go = |site: Option<u16>, phones: Option<u16>| {
            asked.borrow_mut().clear();
            let r = d.ask("site", |h| {
                asked.borrow_mut().push(h.to_string());
                (if h == PHONES { phones } else { site }).map_or(Ok(()), |n| Err(Error::Status(n)))
            });
            (r.map_err(|e| e.to_string()), asked.borrow().len())
        };
        let no = |n: u16| Err(format!("HTTP {n}"));
        assert_eq!(go(None, None), (Ok(()), 1));
        assert_eq!(go(Some(429), None), (no(429), 1), "too many requests stay too many");
        assert_eq!(go(Some(403), Some(429)), (no(403), 2));
        assert_eq!(go(Some(403), None), (Ok(()), 2));
        // From then on it's asked there, and back again if that one refuses.
        assert_eq!((go(Some(403), None), asked.borrow()[0].as_str()), ((Ok(()), 1), PHONES));
        assert_eq!(go(None, Some(403)), (Ok(()), 2));
        assert_eq!((go(None, Some(403)), asked.borrow()[0].as_str()), ((Ok(()), 1), "site"));
        // Both refuse: for a while only one is asked.
        assert_eq!(go(Some(403), Some(403)), (no(403), 2));
        assert_eq!(go(Some(403), Some(403)), (no(403), 1));
    }
}
