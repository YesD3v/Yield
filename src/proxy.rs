// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Which way Yield reaches YouTube and everybody else: straight, the way the system says, or through a proxy somebody put
//! in; all of it, or only what goes to YouTube. The rows for that are in Settings and in the welcome tour.

use crate::app::{App, spawn};
use crate::gfx::*;
use crate::icons;
use crate::lang::{SAME, here, t, tf};
use crate::net::{self, Error};
use crate::settings::{self, Rows};
use crate::ui::{Edit, Id, Ui, id};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ureq::{Proxy, ProxyProtocol};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Http,
    Https,
    Socks4,
    Socks5,
}

/// A proxy: what it speaks, where it is, and who may use it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    kind: Kind,
    host: String,
    port: u16,
    user: String,
    pass: String,
}

impl Way {
    /// Where it is, without who may use it: that's nobody else's business, and not the log's either.
    pub fn place(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Names are looked up at the other end: whoever needs a proxy often can't trust the ones they're told here.
    pub fn made(&self) -> Option<Proxy> {
        let kind = match self.kind {
            Kind::Http => ProxyProtocol::Http,
            Kind::Https => ProxyProtocol::Https,
            Kind::Socks4 => ProxyProtocol::Socks4A,
            Kind::Socks5 => ProxyProtocol::Socks5h,
        };
        let p = Proxy::builder(kind).host(&self.host).port(self.port).resolve_target(false);
        let p = if self.user.is_empty() { p } else { p.username(&self.user).password(&self.pass) };
        p.build().ok()
    }
}

/// Reads "socks5://127.0.0.1:1080", "http://me:secret@example.com:8080", "127.0.0.1:8080", or "host:port:me:secret", as
/// lists of proxies have it.
pub fn parse(text: &str) -> Option<Way> {
    let text = text.trim().trim_end_matches('/');
    let (kind, rest) = match text.split_once("://") {
        Some((k, rest)) => (match k.to_ascii_lowercase().as_str() {
            "http" => Kind::Http,
            "https" => Kind::Https,
            "socks4" | "socks4a" => Kind::Socks4,
            "socks" | "socks5" | "socks5h" => Kind::Socks5,
            _ => return None,
        }, rest),
        None => (Kind::Http, text),
    };
    let (who, place) = match rest.rsplit_once('@') {
        Some((who, place)) => (Some(who), place),
        None => (None, rest),
    };
    let (host, after) = match place.strip_prefix('[') {
        // (An IPv6 address has colons of its own.)
        Some(six) => six.split_once("]:").map(|(h, p)| (format!("[{h}]"), p))?,
        None => place.split_once(':').map(|(h, p)| (h.to_string(), p))?,
    };
    let mut after = after.splitn(3, ':');
    let port = after.next()?.parse().ok().filter(|p| *p > 0)?;
    let (user, pass) = match (who, after.next(), after.next()) {
        (Some(who), None, None) => {
            let (u, p) = who.split_once(':').unwrap_or((who, ""));
            (net::unescape(u), net::unescape(p))
        }
        (None, Some(u), Some(p)) => (u.to_string(), p.to_string()),
        (None, None, None) => Default::default(),
        _ => return None,
    };
    let good = !host.is_empty() && host.len() < 254 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c));
    good.then_some(Way { kind, host, port, user, pass })
}

/// What the system is told to use, and what isn't meant to go through it.
#[derive(Clone, Default, Debug, PartialEq)]
struct System {
    way: Option<Way>,
    not_for: Vec<String>,
}

/// Windows writes one for all, or one for each: "http=127.0.0.1:80;https=127.0.0.1:80;socks=127.0.0.1:1080".
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_says(server: &str, not_for: &str) -> System {
    let each: Vec<(&str, &str)> = server.split([';', ' ']).filter_map(|p| p.trim().split_once('=')).collect();
    let of = |name: &str| each.iter().find(|e| e.0.eq_ignore_ascii_case(name)).map(|e| e.1);
    let way = if each.is_empty() {
        parse(server)
    } else {
        of("https").or(of("http")).and_then(parse).or_else(|| of("socks").and_then(|s| parse(&if s.contains("://") { s.to_string() } else { format!("socks5://{s}") })))
    };
    System { way, not_for: not_for.split([';', ',']).map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect() }
}

fn look() -> System {
    #[cfg(windows)]
    if let Some((server, not_for)) = crate::win::system_proxy() {
        return windows_says(&server, &not_for);
    }
    let var = |names: &[&str]| names.iter().find_map(|n| std::env::var(n).or_else(|_| std::env::var(n.to_uppercase())).ok()).filter(|v| !v.trim().is_empty());
    let way = var(&["https_proxy", "all_proxy", "http_proxy"]).and_then(|v| parse(&v));
    System { way, not_for: var(&["no_proxy"]).unwrap_or_default().split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect() }
}

/// Whether a host is on the list of what doesn't go through: "*.example.com", ".example.com", "example.com", "10.*", "*".
fn listed(list: &[String], host: &str) -> bool {
    list.iter().any(|l| match (l.strip_prefix('*'), l.strip_suffix('*')) {
        (Some(end), _) => host.ends_with(end),
        (_, Some(start)) => host.starts_with(start),
        _ if l == "<local>" => !host.contains('.'),
        _ => host == l.trim_start_matches('.') || host.ends_with(&format!(".{}", l.trim_start_matches('.'))),
    })
}

struct Wish {
    mode: Mode,
    own: Option<Way>,
    only_youtube: bool,
    system: Option<(Instant, System)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    System,
    None,
    Own,
}

static WISH: Mutex<Wish> = Mutex::new(Wish { mode: Mode::System, own: None, only_youtube: false, system: None });

/// What the settings say. From the next request on it goes that way.
pub fn set(mode: &str, address: &str, only_youtube: bool) {
    let mut w = WISH.lock().unwrap();
    w.mode = match mode {
        "none" => Mode::None,
        "own" => Mode::Own,
        _ => Mode::System,
    };
    (w.own, w.only_youtube) = (parse(address), only_youtube);
}

fn is_youtube(host: &str) -> bool {
    ["youtube.com", "youtu.be", "googlevideo.com", "ytimg.com", "youtubei.googleapis.com", "ggpht.com", "googleusercontent.com"].iter().any(|y| host == *y || host.ends_with(y) && host[..host.len() - y.len()].ends_with('.'))
}

/// Without a scheme, a port or a path: "music.youtube.com".
fn host_of(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |s| s.1);
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    let s = s.rsplit_once('@').map_or(s, |s| s.1);
    if s.starts_with('[') { s } else { s.split(':').next().unwrap_or("") }
}

/// The proxy an address is asked through, if any.
pub fn way_for(url: &str) -> Option<Way> {
    let host = host_of(url).to_ascii_lowercase();
    if host == "localhost" || host.starts_with("127.") || host == "[::1]" {
        return None;
    }
    let mut w = WISH.lock().unwrap();
    match w.mode {
        Mode::None => None,
        Mode::Own => w.own.clone().filter(|_| !w.only_youtube || is_youtube(&host)),
        Mode::System => system(&mut w).way.filter(|_| !listed(&w.system.as_ref().unwrap().1.not_for, &host)),
    }
}

/// (Looked at again every few seconds: a VPN's app may set it while Yield is open.)
fn system(w: &mut Wish) -> System {
    if w.system.as_ref().is_none_or(|s| s.0.elapsed() > Duration::from_secs(5)) {
        w.system = Some((Instant::now(), look()));
    }
    w.system.as_ref().unwrap().1.clone()
}

/// Something of what's asked goes through somebody's own proxy: when nothing answers, it may be that.
pub fn is_own() -> bool {
    let w = WISH.lock().unwrap();
    w.mode == Mode::Own && w.own.is_some()
}

// ---------------------------------------------------------------- settings

/// The proxy that's being typed, and how trying it went.
#[derive(Default)]
pub struct Trying {
    edit: Option<Edit>,
    number: u64,
    busy: bool,
    said: Option<Result<f64, String>>,
}

impl App {
    pub fn use_proxy(&self) {
        set(&self.set.proxy_mode, &self.set.proxy, self.set.proxy_only_youtube);
        net::AGENT.forget();
    }

    /// Takes what was typed, and asks YouTube through it for a sign of life.
    fn try_proxy(&mut self, text: &str) {
        self.set.proxy = text.trim().into();
        self.save_settings();
        self.use_proxy();
        let Some(way) = parse(text) else { return };
        let me = &mut self.proxy_trying;
        (me.number, me.busy, me.said) = (me.number + 1, true, None);
        let number = me.number;
        spawn(move || net::through(&way), move |app, went| {
            if app.proxy_trying.number != number {
                return;
            }
            app.proxy_trying.busy = false;
            app.proxy_trying.said = Some(went.map_err(|e| {
                crate::store::log(&format!("proxy: {e}"));
                match e {
                    Error::Other(s) if s.contains("CONNECT") => t("The proxy answered, but didn't let Yield through. Is the name and password right?").to_string(),
                    _ => t("Nothing came back through it. Is the address right, and is the proxy running?").to_string(),
                }
            }));
            net::doubt();
        });
    }

    fn proxy_picked(&mut self, mode: String, only_youtube: bool) {
        (self.set.proxy_mode, self.set.proxy_only_youtube) = (mode, only_youtube);
        self.save_settings();
        self.use_proxy();
        net::doubt();
    }
}

pub const MODES: [(&str, &str); 3] = [("system", SAME), ("none", "Directly"), ("own", "Through a proxy")];
const FOR: [(&str, &str); 2] = [("all", "Everything"), ("youtube", "Only YouTube")];

/// What the system does, in words.
fn system_words() -> String {
    match system(&mut WISH.lock().unwrap()).way {
        Some(w) => tf(here("Windows uses a proxy, so Yield does too: {0}", "The system uses a proxy, so Yield does too: {0}"), &[&w.place()]),
        None => t(here("Windows uses no proxy right now", "The system uses no proxy right now")).into(),
    }
}

/// The field for the address, the button that tries it, and how that went. As high as `HIGH`.
const HIGH: f32 = 72.0;
fn address(app: &mut App, ui: &mut Ui, k: Id, r: Rect) {
    let p = ui.p;
    let saved = app.set.proxy.clone();
    let mut e = app.proxy_trying.edit.take().unwrap_or_else(|| {
        let mut e = Edit::default();
        e.set(&saved);
        e
    });
    let words = e.text.trim().to_string();
    let good = parse(&words).is_some();
    let button = t("Use and test it");
    let bw = ui.small_width(button, false);
    let (_, enter) = ui.input_link(k, rect(r.x, r.y, r.w - bw - 10.0, 40.0), &mut e, "socks5://127.0.0.1:1080", 14.0, (!words.is_empty()).then_some(good));
    let b = rect(r.right() - bw, r.y, bw, 40.0);
    if !good {
        ui.off = true;
        ui.g.push_opacity(b.inset(-2.0), 0.45);
    }
    let go = ui.small(k ^ 0x51, button, None, b, true, false);
    if !good {
        ui.g.pop_layer();
        ui.off = false;
    }
    app.proxy_trying.edit = Some(e);
    let changed = words != saved;
    let (said, c) = match &app.proxy_trying.said {
        _ if words.is_empty() => (t("http, https and socks5 all work. With a name and password: http://name:password@address:port").to_string(), p.subtle),
        _ if !good => (t("That isn't an address with a port, like 127.0.0.1:8080").into(), p.subtle),
        _ if app.proxy_trying.busy => (t("Asking YouTube through it…").into(), p.subtle),
        _ if changed => (t("Press Enter to use it").into(), p.subtle),
        Some(Ok(ms)) => (tf("It works: YouTube answered in {0} ms", &[&format!("{ms:.0}")]), p.accent),
        Some(Err(why)) => (why.clone(), Color::hex(if p.light { 0xFFD92C3C } else { 0xFFFF6B7A })),
        None => (t("In use").into(), p.subtle),
    };
    ui.g.text(&said, rect(r.x + 2.0, r.y + 49.0, r.w - 4.0, 18.0), &Font::new(12.5, 500), c);
    if good && (go || enter) {
        app.try_proxy(&words);
    }
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    r.card(ui);
    let mut mode = app.set.proxy_mode.clone();
    let about = match mode.as_str() {
        "none" => t(here("Whatever Windows says, no proxy is used", "Whatever the system says, no proxy is used")).to_string(),
        "own" => t("YouTube, covers, lyrics and the rest are asked through the one below").into(),
        _ => system_words(),
    };
    if r.choice(ui, &icons::GLOBE, "Connection method", &about, &mut mode, &MODES) {
        app.proxy_picked(mode.clone(), app.set.proxy_only_youtube);
    }
    let own = mode == "own";
    r.fold(ui, "own proxy", own, |r, ui| {
        r.line(ui, 20.0);
        address(app, ui, id("proxy address"), rect(r.x() + 21.0, r.y() + 14.0, r.w() - 42.0, HIGH));
        r.go(14.0 + HIGH + 6.0);
        let mut which = FOR[app.set.proxy_only_youtube as usize].0.to_string();
        if r.choice(ui, &icons::LAYERS, "Use the proxy for", "With only YouTube, covers from elsewhere, lyrics and imports go straight", &mut which, &FOR) {
            app.proxy_picked(app.set.proxy_mode.clone(), which == "youtube");
        }
    });
    r.label(ui, "With a VPN");
    r.card(ui);
    r.words(ui, t("There's nothing to set: Yield goes through a VPN like everything else on this PC, Cloudflare's WARP and One Client too. YouTube trusts many of their addresses less, because thousands of people share one. If it wants a sign-in or songs don't start, let Yield go around the VPN: look for “split tunneling” in its settings and add Yield."), 21.0, 16.0, ui.p.subtle);
    r.go(16.0);
}

/// The same in the welcome tour: what there is to pick from as three cards, and the address under them.
pub fn cards(app: &mut App, ui: &mut Ui, y: f32, mut come: impl FnMut(&mut Ui, f32, Rect, &mut dyn FnMut(&mut Ui))) {
    let p = ui.p;
    let (cw, ch, gap) = (236.0, 94.0, 14.0);
    let x = ui.w / 2.0 - (3.0 * cw + 2.0 * gap) / 2.0;
    let mut pick = None;
    let about = [system_words(), t("Without any proxy").into(), t("For YouTube, or for everything").into()];
    for (i, (key, name)) in MODES.iter().enumerate() {
        let b = rect(x + i as f32 * (cw + gap), y, cw, ch);
        let k = id(("tour proxy", i));
        let got = ui.press(k, b);
        let on = ui.glide(k, if app.set.proxy_mode == *key { 1.0 } else { 0.0 }, 300.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 200.0);
        come(ui, 2.0 + i as f32 * 0.6, b, &mut |ui| {
            ui.g.push_move(scaled(1.0 + 0.018 * over, b.mid().0, b.mid().1));
            ui.g.fill(b, 18.0, p.text.alpha(0.06 + 0.04 * over + 0.03 * on));
            ui.g.edge(b, 18.0, 1.0 + on, p.text.alpha(0.09).mix(p.text.alpha(0.9), on));
            ui.g.text(t(name), rect(b.x + 20.0, b.y + 18.0, b.w - 36.0, 24.0), &Font { display: true, ..Font::new(17.0, 700) }, p.text);
            ui.g.text(&about[i], rect(b.x + 20.0, b.y + 46.0, b.w - 36.0, 50.0), &Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(3), p.subtle);
            ui.g.pop_move();
        });
        if got.clicked {
            pick = Some(*key);
        }
    }
    let own = ui.glide(id("tour own proxy"), if app.set.proxy_mode == "own" { 1.0 } else { 0.0 }, 320.0);
    if own > 0.01 {
        let r = rect(ui.w / 2.0 - 290.0, y + ch + 24.0, 580.0, HIGH + 44.0);
        ui.g.push_opacity(r.inset(-8.0), own);
        address(app, ui, id("tour proxy address"), rect(r.x, r.y, r.w, HIGH));
        let mut which = FOR[app.set.proxy_only_youtube as usize].0.to_string();
        let w = settings::segments_width(ui, &FOR);
        if settings::segments(ui, id("tour proxy for"), ui.w / 2.0 - w / 2.0, r.y + HIGH + 6.0, &mut which, &FOR) {
            app.proxy_picked(app.set.proxy_mode.clone(), which == "youtube");
        }
        ui.g.pop_layer();
    }
    if let Some(key) = pick.filter(|k| *k != app.set.proxy_mode) {
        app.proxy_picked(key.into(), app.set.proxy_only_youtube);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn addresses_are_read_the_ways_people_write_them() {
        let w = |s: &str| parse(s).map(|w| (w.kind, w.host, w.port, w.user, w.pass));
        let plain = |k: Kind, h: &str, p: u16| Some((k, h.to_string(), p, String::new(), String::new()));
        assert_eq!(w("127.0.0.1:8080"), plain(Kind::Http, "127.0.0.1", 8080));
        assert_eq!(w(" socks5://127.0.0.1:1080/ "), plain(Kind::Socks5, "127.0.0.1", 1080));
        assert_eq!(w("SOCKS5H://proxy.example.com:9050"), plain(Kind::Socks5, "proxy.example.com", 9050));
        assert_eq!(w("https://[::1]:443"), plain(Kind::Https, "[::1]", 443));
        let named = |k: Kind| Some((k, "example.com".to_string(), 3128, "me".to_string(), "se:cr@t".to_string()));
        assert_eq!(w("http://me:se%3Acr%40t@example.com:3128"), named(Kind::Http));
        assert_eq!(w("example.com:3128:me:se:cr@t".replace('@', "%").as_str()).map(|w| w.4), Some("se:cr%t".into()));
        for no in ["", "example.com", "http://example.com", "ftp://example.com:21", "example.com:0", "example.com:99999", "a b:80", "://:1", "example.com:80:me"] {
            assert_eq!(w(no), None, "{no}");
        }
        // What's shown and logged has no password in it.
        assert_eq!(parse("http://me:secret@example.com:3128").unwrap().place(), "example.com:3128");
    }

    #[test]
    fn windows_words_are_understood() {
        let s = windows_says("127.0.0.1:7890", "localhost;127.*;*.example.com;<local>");
        assert_eq!(s.way.as_ref().map(Way::place), Some("127.0.0.1:7890".into()));
        let not = |h: &str| listed(&s.not_for, h);
        assert!(not("localhost") && not("127.0.0.1") && not("a.example.com") && not("printer"));
        assert!(!not("music.youtube.com") && !not("example.org"));
        assert_eq!(windows_says("http=1.1.1.1:80;https=2.2.2.2:81;socks=3.3.3.3:82", "").way.unwrap().place(), "2.2.2.2:81");
        assert_eq!(windows_says("socks=3.3.3.3:82", "").way.map(|w| w.kind), Some(Kind::Socks5));
        assert_eq!(windows_says("", "").way, None);
    }

    #[test]
    fn hosts_are_told_apart() {
        assert_eq!(host_of("https://music.youtube.com/youtubei/v1/search?x=1"), "music.youtube.com");
        assert_eq!(host_of("http://a:b@example.com:81/"), "example.com");
        for yes in ["www.youtube.com", "rr3---sn-4g5e6nzz.googlevideo.com", "youtubei.googleapis.com", "i.ytimg.com"] {
            assert!(is_youtube(yes), "{yes}");
        }
        for no in ["notyoutube.com", "lrclib.net", "www.googleapis.com", "youtube.com.example.org"] {
            assert!(!is_youtube(no), "{no}");
        }
    }

    /// A proxy that lets one connection through to nowhere and answers in its place. Returns where it is, and what it was asked.
    fn stand_in(socks: bool) -> (u16, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        (port, std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let head = |s: &mut std::net::TcpStream| {
                let (mut all, mut b) = (Vec::new(), [0u8; 1]);
                while !all.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap_or(0) == 1 {
                    all.push(b[0]);
                }
                String::from_utf8_lossy(&all).into_owned()
            };
            let asked = if socks {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).unwrap();
                let mut ways = vec![0u8; b[1] as usize];
                s.read_exact(&mut ways).unwrap();
                s.write_all(&[5, 0]).unwrap();
                let mut b = [0u8; 5];
                s.read_exact(&mut b).unwrap();
                assert_eq!(b[3], 3, "the name wasn't left to the proxy");
                let mut name = vec![0u8; b[4] as usize + 2];
                s.read_exact(&mut name).unwrap();
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
                String::from_utf8_lossy(&name[..name.len() - 2]).into_owned()
            } else {
                let asked = head(&mut s);
                s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
                asked
            };
            head(&mut s);
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nthrough").unwrap();
            asked
        }))
    }

    /// (A name that isn't anywhere: it only works if the proxy is asked for it.)
    #[test]
    fn requests_go_through() {
        for (socks, scheme) in [(false, "http://me:secret@"), (true, "socks5://")] {
            let (port, asked) = stand_in(socks);
            let way = parse(&format!("{scheme}127.0.0.1:{port}")).unwrap();
            let got = net::agent(false, Some(&way)).get("http://nowhere.invalid/x").call().unwrap().body_mut().read_to_string().unwrap();
            let asked = asked.join().unwrap();
            assert_eq!(got, "through");
            assert!(asked.contains("nowhere.invalid"), "{asked}");
            assert!(socks || asked.to_lowercase().contains("proxy-authorization: basic bwu6c2vjcmv0"), "{asked}");
        }
    }
}
