// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Web requests, through Windows' own TLS. Everything here blocks: it runs on worker threads.

use serde_json::Value;
use std::io::Read;
use std::sync::LazyLock;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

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
            Error::Other(s) if s.contains("os error 5)") => "Windows didn't allow it",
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

/// No cookies: YouTube hands the same visitor back to whoever returns its cookie.
pub static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .max_idle_connections_per_host(6)
        .build()
        .new_agent()
});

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

/// Nothing answered: whether there's internet is tried, whatever Windows says.
pub fn doubt() {
    if let Some(s) = &*DOUBT.lock().unwrap() {
        let _ = s.send(true);
    }
}

/// Tells when this PC loses the internet, or gets it back (and how it is now).
pub fn watch(said: fn(bool)) {
    use windows::Networking::Connectivity::{NetworkConnectivityLevel as Level, NetworkInformation, NetworkStatusChangedEventHandler};
    let (send, changed) = std::sync::mpsc::channel();
    *DOUBT.lock().unwrap() = Some(send.clone());
    std::thread::spawn(move || {
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = send.send(false);
            Ok(())
        }));
        let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
        let (mut was, mut try_it) = (None, false);
        loop {
            // Windows knows when there's no network. When it says there's only a local one it may be wrong (with a VPN, say),
            // and it doesn't always notice that the internet behind it is gone: then it's tried.
            let on = !cut() && match NetworkInformation::GetInternetConnectionProfile() {
                Err(_) => false,
                Ok(p) => !try_it && matches!(p.GetNetworkConnectivityLevel(), Ok(Level::InternetAccess)) || answers(),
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
