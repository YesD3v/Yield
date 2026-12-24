// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Web requests, through Windows' own TLS (on Linux rustls). Everything here blocks: it runs on worker threads.

use serde_json::Value;
use std::io::Read;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use ureq::tls::TlsConfig;

pub const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";

#[derive(Debug, Clone)]
pub enum Error {
    /// Nothing answered: no internet, or the server is gone.
    Down(String),
    Status(u16),
    /// YouTube turned every visitor away: it's refusing us for now, not this one song.
    Refused,
    Other(String),
}

impl Error {
    /// The reason in a few plain words, when there's one worth saying.
    pub fn plain(&self) -> Option<&'static str> {
        Some(match self {
            Error::Refused => "YouTube is refusing right now, try again in a minute",
            Error::Status(429) => "too many requests, try again in a minute",
            Error::Status(404 | 410) => "it isn't there any more",
            Error::Down(_) | Error::Status(_) => "the server didn't answer",
            Error::Other(s) if s.contains("os error 2)") || s.contains("isn't there any more") => "the file is gone",
            Error::Other(s) if s.contains(if cfg!(windows) { "os error 5)" } else { "os error 13)" }) => crate::lang::here("Windows didn't allow it", "the system didn't allow it"),
            Error::Other(s) if s.contains("os error") => "the file is in use or the disk is full",
            _ => return None,
        })
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Down(s) => write!(f, "no connection ({s})"),
            Error::Status(n) => write!(f, "HTTP {n}"),
            Error::Refused => write!(f, "YouTube refused every visitor"),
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
pub static AGENT: Lines = Lines(Mutex::new(None));

/// The connections to the internet, and when one was last used. They're shared, so the next request goes out at once.
pub struct Lines(Mutex<Option<(ureq::Agent, Instant)>>);

impl Lines {
    fn now(&self) -> ureq::Agent {
        let mut l = self.0.lock().unwrap();
        let (agent, used) = l.get_or_insert_with(|| (lines(), Instant::now()));
        *used = Instant::now();
        agent.clone()
    }

    pub fn get(&self, url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.now().get(url)
    }

    pub fn post(&self, url: &str) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        self.now().post(url)
    }

    /// Nothing was asked for in a while: what's still open is closed. (What's under way holds on to its own.)
    pub fn rest(&self) {
        let mut l = self.0.lock().unwrap();
        let old = if l.as_ref().is_some_and(|(_, used)| used.elapsed() > Duration::from_secs(25)) { l.take() } else { None };
        drop(l); // (nobody has to wait while they close)
        drop(old);
    }
}

fn lines() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(tls())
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
pub static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn is_offline() -> bool {
    OFFLINE.load(std::sync::atomic::Ordering::Relaxed)
}

/// There's no internet, as far as this PC knows.
pub static LOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Nothing can be fetched: there's no internet, or offline mode is on.
pub fn gone() -> bool {
    is_offline() || LOST.load(std::sync::atomic::Ordering::Relaxed)
}

/// (A test takes the internet away with a file.)
fn cut() -> bool {
    static FILE: LazyLock<Option<std::path::PathBuf>> = LazyLock::new(|| std::env::var_os("YIELD_OFFSCREEN").and(std::env::var_os("YIELD_DATA_DIR")).map(|d| std::path::Path::new(&d).join("no-net")));
    FILE.as_ref().is_some_and(|f| f.exists())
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
        let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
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
