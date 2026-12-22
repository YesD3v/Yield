// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Linked music services: someone's playlists there are in Yield's library, and stay up to date.
//!
//! There are two ways. Where Yield is registered with the service, its own page asks "Link with Yield?" in the browser,
//! and one click there is all (OAuth with PKCE: Yield never sees a password). Everywhere else the link to a public
//! profile is enough: it shows the public playlists, and nobody has to sign in.

use crate::app::{App, post, spawn};
use crate::lang::{t, tf};
use crate::links::{self, Link};
use crate::model::*;
use crate::net::{self, Error, Result};
use crate::services::Service;
use crate::{hash, store, ytm};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// An account whose playlists are in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Linked {
    pub service: String,
    /// The profile's address, or the account's number.
    pub who: String,
    pub name: String,
    pub picture: Option<String>,
    /// What renews the permission, locked with this PC's own key. None for a profile that was only pasted.
    pub key: Option<String>,
    pub lists: Vec<Entry>,
    /// Taken out of the library here: they don't come back.
    pub left: Vec<String>,
    pub at: String,
}

/// A playlist there, and what it's called in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Entry {
    pub there: String,
    pub here: String,
}

impl Linked {
    pub fn service(&self) -> Option<Service> {
        crate::services::ALL.into_iter().find(|s| s.name() == self.service)
    }
}

/// What's going on right now.
pub struct Going {
    pub service: Service,
    /// None while the browser asks; then how many of how many playlists are here.
    pub have: Option<(usize, usize)>,
    stop: Arc<AtomicBool>,
}

/// Those that can be linked at all.
pub const ABLE: [Service; 4] = [Service::Spotify, Service::YouTube, Service::SoundCloud, Service::Deezer];

// ---------------------------------------------------------------- the approve page

struct Site {
    ask: String,
    token: String,
    api: String,
    scope: &'static str,
    id: String,
    secret: Option<String>,
}

/// Where a service asks, if Yield is registered there. The numbers it's known by are put in when it's built
/// (YIELD_GOOGLE_ID, YIELD_GOOGLE_SECRET, YIELD_SPOTIFY_ID). A test brings a stand-in: YIELD_LINK_TEST.
fn site(s: Service) -> Option<Site> {
    let test = std::env::var("YIELD_LINK_TEST").ok().filter(|_| cfg!(debug_assertions));
    let at = |real: &str, path: &str| match &test {
        Some(t) => format!("{t}/{}{path}", s.name().split(' ').next().unwrap_or("").to_lowercase()),
        None => format!("{real}{path}"),
    };
    let id = |own: Option<&'static str>| own.filter(|i| !i.is_empty()).map(str::to_string).or_else(|| test.as_ref().map(|_| "yield-test".into()));
    match s {
        Service::YouTube => Some(Site {
            ask: at("https://accounts.google.com", "/o/oauth2/v2/auth"),
            token: at("https://oauth2.googleapis.com", "/token"),
            api: at("https://www.googleapis.com", "/youtube/v3"),
            scope: "https://www.googleapis.com/auth/youtube.readonly",
            id: id(option_env!("YIELD_GOOGLE_ID"))?,
            secret: option_env!("YIELD_GOOGLE_SECRET").map(Into::into),
        }),
        Service::Spotify => Some(Site {
            ask: at("https://accounts.spotify.com", "/authorize"),
            token: at("https://accounts.spotify.com", "/api/token"),
            api: at("https://api.spotify.com", "/v1"),
            scope: "playlist-read-private playlist-read-collaborative user-library-read",
            id: id(option_env!("YIELD_SPOTIFY_ID"))?,
            secret: None,
        }),
        _ => None,
    }
}

/// Whether it only takes a click in the browser.
pub fn approves(s: Service) -> bool {
    site(s).is_some()
}

fn random(n: usize) -> String {
    let mut b = vec![0u8; n];
    crate::place::random(&mut b);
    hash::base64url(&b)
}

/// Opens the service's page and waits for the click. Returns what renews the permission, and the first token.
fn ask(s: Service, stop: &AtomicBool) -> Result<(String, String)> {
    let site = site(s).ok_or(Error::Other("not registered there".into()))?;
    let door = TcpListener::bind("127.0.0.1:0")?;
    door.set_nonblocking(true)?;
    let back = format!("http://127.0.0.1:{}/linked", door.local_addr()?.port());
    let (verifier, state) = (random(48), random(18));
    let challenge = hash::base64url(&hash::sha256(verifier.as_bytes()));
    let mut url = format!("{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={state}&code_challenge={challenge}&code_challenge_method=S256", site.ask, net::escape(&site.id), net::escape(&back), net::escape(site.scope));
    if s == Service::YouTube {
        url += "&access_type=offline&prompt=consent"; // (or there's nothing to renew it with)
    }
    crate::win::open(&url);
    let code = wait(&door, &state, s, stop)?;
    let mut form = vec![("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &back), ("client_id", &site.id), ("code_verifier", &verifier)];
    if let Some(k) = &site.secret {
        form.push(("client_secret", k));
    }
    let v = net::post_form(&site.token, &form, &[])?;
    match (v["refresh_token"].as_str(), v["access_token"].as_str()) {
        (Some(r), Some(a)) => Ok((r.into(), a.into())),
        _ => net::other("The service didn't let Yield in"),
    }
}

/// The browser comes back to this PC with the answer.
fn wait(door: &TcpListener, state: &str, s: Service, stop: &AtomicBool) -> Result<String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        if stop.load(Ordering::Relaxed) {
            return net::other("");
        }
        let Ok((mut c, _)) = door.accept() else {
            std::thread::sleep(Duration::from_millis(80));
            continue;
        };
        let _ = c.set_nonblocking(false);
        let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buf = [0u8; 8192];
        let n = c.read(&mut buf).unwrap_or(0);
        let Some(said) = answer(&String::from_utf8_lossy(&buf[..n]), state) else {
            let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        let good = said.is_ok();
        let (title, text) = if good { (tf("{0} is linked with Yield", &[&s.name()]), t("Your playlists are on their way. You can close this tab.")) } else { (t("Nothing was linked").to_string(), t("You can close this tab.")) };
        let page = PAGE.replace("{title}", &title).replace("{text}", text).replace("{mark}", crate::icons::MARK).replace("{color}", if good { "#BFF36B" } else { "#FF7A6B" });
        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
        return said.map_err(Error::Other);
    }
    net::other(t("Nobody pressed Approve, so nothing was linked"))
}

const PAGE: &str = r##"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Yield</title><style>body{margin:0;height:100vh;display:grid;place-items:center;background:radial-gradient(70% 60% at 20% 10%,#1d2a3a,#0b0c10);color:#fff;font:500 16px/1.5 "Segoe UI",system-ui,sans-serif;text-align:center}svg{width:72px;fill:#fff;animation:a .7s cubic-bezier(.2,1.4,.4,1)}h1{font-size:26px;margin:22px 0 6px}p{margin:0;opacity:.65}i{display:block;width:44px;height:4px;border-radius:2px;margin:22px auto 0;background:{color}}@keyframes a{from{transform:scale(.4) rotate(-60deg);opacity:0}}</style><main><svg viewBox="-86 -94 172 158"><path d="{mark}"/></svg><h1>{title}</h1><p>{text}</p><i></i></main>"##;

/// What the browser's request says: the code, or why there's none. None for anything else that's asked for.
fn answer(request: &str, state: &str) -> Option<std::result::Result<String, String>> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    let query = path.strip_prefix("/linked?")?;
    let all: HashMap<&str, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k, net::unescape(v))).collect();
    if all.get("state").map(String::as_str) != Some(state) {
        return None; // not the page that was opened
    }
    Some(all.get("code").cloned().ok_or_else(|| t("You didn't approve it, so nothing was linked").to_string()))
}

/// Tokens that still work: whose they are, and until when.
static TOKENS: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);

fn token(l: &Linked) -> Result<String> {
    if let Some((k, _)) = TOKENS.lock().unwrap().get_or_insert_default().get(&l.who).filter(|k| k.1 > Instant::now()) {
        return Ok(k.clone());
    }
    let (service, sealed) = (l.service().ok_or(Error::Status(404))?, l.key.as_ref().ok_or(Error::Status(401))?);
    let site = site(service).ok_or(Error::Status(401))?;
    let key = open_key(sealed).ok_or(Error::Status(401))?;
    let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", key.as_str()), ("client_id", &site.id)];
    if let Some(k) = &site.secret {
        form.push(("client_secret", k));
    }
    let v = net::post_form(&site.token, &form, &[])?;
    let k = v["access_token"].as_str().ok_or(Error::Status(401))?.to_string();
    if let Some(next) = v["refresh_token"].as_str().filter(|n| *n != key) {
        // It's only good once: the next one is kept.
        let (who, next) = (l.who.clone(), seal(next));
        post(move |app| {
            if let Some(l) = app.linked.iter_mut().find(|l| l.who == who) {
                l.key = Some(next);
                app.save_linked();
            }
        });
    }
    remember(&l.who, &k, v["expires_in"].as_u64().unwrap_or(3600));
    Ok(k)
}

fn remember(who: &str, token: &str, secs: u64) {
    TOKENS.lock().unwrap().get_or_insert_default().insert(who.into(), (token.into(), Instant::now() + Duration::from_secs(secs.saturating_sub(60))));
}

fn seal(key: &str) -> String {
    hash::base64url(&crate::place::lock(key.as_bytes()))
}

fn open_key(sealed: &str) -> Option<String> {
    String::from_utf8(crate::place::unlock(&hash::from_base64url(sealed)?)?).ok()
}

// ---------------------------------------------------------------- what an account has

struct Found {
    /// Everything that's there is in `lists`: what isn't is gone.
    whole: bool,
    who: String,
    name: String,
    picture: Option<String>,
    /// Its name there, and the way to open it.
    lists: Vec<(String, Way)>,
}

#[derive(Clone)]
enum Way {
    /// Anyone can open it.
    Open(Link),
    /// Only with the permission: what it's called, by whom, and its picture.
    Own(Collection),
}

fn call(token: &str, url: &str) -> Result<Value> {
    net::get_json(url, &[("Authorization", &format!("Bearer {token}")), ("Accept", "application/json")])
}

/// Every page of a list: `next` tells the address of the one after.
fn pages(token: &str, mut url: String, most: usize, next: impl Fn(&Value) -> Option<String>) -> Result<Vec<Value>> {
    let mut out = vec![];
    loop {
        let v = call(token, &url)?;
        out.extend(v["items"].as_array().cloned().unwrap_or_default());
        match next(&v).filter(|_| out.len() < most) {
            Some(u) => url = u,
            None => return Ok(out),
        }
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn thumb(v: &Value) -> Option<String> {
    ["maxres", "standard", "high", "medium", "default"].iter().find_map(|k| v["thumbnails"][*k]["url"].as_str()).map(Into::into)
}

fn turn(base: String) -> impl Fn(&Value) -> Option<String> {
    move |v| v["nextPageToken"].as_str().map(|n| format!("{base}&pageToken={n}"))
}

/// With the permission: every playlist, the private ones too, and what's liked.
fn account(s: Service, token: &str) -> Result<Found> {
    let api = site(s).ok_or(Error::Status(401))?.api;
    if s == Service::YouTube {
        let me = call(token, &format!("{api}/channels?part=snippet&mine=true"))?;
        let me = me.pointer("/items/0").cloned().unwrap_or_default();
        let name = text(&me["snippet"]["title"]);
        let base = format!("{api}/playlists?part=snippet,contentDetails,status&mine=true&maxResults=50");
        let mut lists = vec![("LL".to_string(), Way::Own(Collection { id: "VLLL".into(), name: t("Liked videos and songs").into(), owner: name.clone(), image_url: None, kind: Kind::MusicPlaylist, added: None }))];
        for v in pages(token, base.clone(), 500, turn(base))? {
            let id = text(&v["id"]);
            let own = Collection { id: format!("VL{id}"), name: text(&v["snippet"]["title"]), owner: name.clone(), image_url: thumb(&v["snippet"]), kind: Kind::MusicPlaylist, added: None };
            let open = v["status"]["privacyStatus"].as_str().is_some_and(|p| p != "private");
            lists.push((id.clone(), if open { Way::Open(Link::Playlist(id)) } else { Way::Own(own) }));
        }
        return Ok(Found { whole: true, who: text(&me["id"]), picture: thumb(&me["snippet"]), name, lists });
    }
    let me = call(token, &format!("{api}/me"))?;
    let name = me["display_name"].as_str().or(me["id"].as_str()).unwrap_or("Spotify").to_string();
    let mut lists = vec![("liked".to_string(), Way::Own(Collection { id: "liked:spotify".into(), name: t("Liked on Spotify").into(), owner: name.clone(), image_url: None, kind: Kind::Playlist, added: None }))];
    for v in pages(token, format!("{api}/me/playlists?limit=50"), 500, |v| v["next"].as_str().map(Into::into))? {
        let id = text(&v["id"]);
        let own = Collection { id: id.clone(), name: text(&v["name"]), owner: text(&v["owner"]["display_name"]), image_url: v.pointer("/images/0/url").and_then(Value::as_str).map(Into::into), kind: Kind::Playlist, added: None };
        lists.push((id.clone(), if v["public"] == true { Way::Open(Link::Spotify { kind: "playlist".into(), id }) } else { Way::Own(own) }));
    }
    Ok(Found { whole: true, who: format!("spotify:{}", text(&me["id"])), name, picture: me.pointer("/images/0/url").and_then(Value::as_str).map(Into::into), lists })
}

/// The songs of a playlist only the permission opens.
fn songs(l: &Linked, c: &Collection) -> Result<Vec<Song>> {
    let (s, token) = (l.service().ok_or(Error::Status(404))?, token(l)?);
    let api = site(s).ok_or(Error::Status(401))?.api;
    if s == Service::YouTube {
        let base = format!("{api}/playlistItems?part=snippet&maxResults=50&playlistId={}", c.id.trim_start_matches("VL"));
        let all = pages(&token, base.clone(), 2000, turn(base))?;
        let mut out: Vec<Track> = all.iter().filter_map(|v| {
            let (s, id) = (&v["snippet"], v.pointer("/snippet/resourceId/videoId")?.as_str()?);
            let by = s["videoOwnerChannelTitle"].as_str()?; // (none: it's gone)
            Some(Track { title: text(&s["title"]), artist: by.strip_suffix(" - Topic").unwrap_or(by).into(), youtube_id: Some(id.into()), image_url: thumb(s), ..Default::default() })
        }).collect();
        for part in out.chunks_mut(50) {
            let ids: Vec<&str> = part.iter().filter_map(|t| t.youtube_id.as_deref()).collect();
            let v = call(&token, &format!("{api}/videos?part=contentDetails&id={}", ids.join(",")))?;
            let long: HashMap<String, f64> = v["items"].as_array().into_iter().flatten().map(|v| (text(&v["id"]), links::iso_span(v["contentDetails"]["duration"].as_str().unwrap_or("")))).collect();
            for t in part {
                t.duration = t.youtube_id.as_ref().and_then(|i| long.get(i)).copied().unwrap_or(0.0);
            }
        }
        return Ok(out.into_iter().map(Arc::new).collect());
    }
    let url = if c.id == "liked:spotify" { format!("{api}/me/tracks?limit=50") } else { format!("{api}/playlists/{}/items?limit=50", c.id) };
    let all = pages(&token, url, 5000, |v| v["next"].as_str().map(Into::into))?;
    Ok(all.iter().filter_map(|v| {
        let t = if v["track"].is_object() { &v["track"] } else { &v["item"] };
        let names: Vec<&str> = t["artists"].as_array()?.iter().filter_map(|a| a["name"].as_str()).collect();
        Some(Arc::new(Track {
            title: t["name"].as_str()?.into(),
            artist: names.join(", "),
            album: text(&t["album"]["name"]),
            duration: t["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
            is_explicit: t["explicit"].as_bool(),
            spotify_id: t["id"].as_str().map(Into::into),
            image_url: t.pointer("/album/images/0/url").and_then(Value::as_str).map(Into::into),
            ..Default::default()
        }))
    }).collect())
}

/// A linked playlist only the permission opens, as a page.
pub fn page(l: &Linked, c: &Collection) -> Result<Page> {
    let songs = songs(l, c)?;
    let image = c.image_url.clone().or_else(|| songs.iter().find_map(|s| s.image_url.clone()));
    Ok(Page { title: c.name.clone(), subtitle: c.owner.clone(), image: image.clone(), songs, collection: Some(Collection { image_url: image, ..c.clone() }), ..Default::default() })
}

/// The address of someone's profile: whose service it is, and its address without anything after it.
pub fn profile(text: &str) -> Option<(Service, String)> {
    let text = text.trim();
    if let Some(id) = text.strip_prefix("spotify:user:") {
        return Some((Service::Spotify, format!("https://open.spotify.com/user/{id}")));
    }
    let rest = text.strip_prefix("https://").or(text.strip_prefix("http://")).unwrap_or(text);
    let (host, path) = rest.split_once('/')?;
    let host = host.to_lowercase();
    let host = host.strip_prefix("www.").or(host.strip_prefix("m.")).unwrap_or(&host);
    let parts: Vec<&str> = path.split(['?', '#']).next()?.split('/').filter(|p| !p.is_empty()).collect();
    let fine = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_.@%".contains(c));
    let end = |s: Service, url: String| Some((s, url));
    match (host, parts.as_slice()) {
        ("open.spotify.com", [.., "user", id]) if fine(id) => end(Service::Spotify, format!("https://open.spotify.com/user/{id}")),
        ("youtube.com" | "music.youtube.com", [at, ..]) if at.starts_with('@') && fine(at) => end(Service::YouTube, format!("https://www.youtube.com/{at}")),
        ("youtube.com" | "music.youtube.com", ["channel", id, ..]) if id.starts_with("UC") && fine(id) => end(Service::YouTube, format!("https://www.youtube.com/channel/{id}")),
        ("deezer.com", ["profile", id, ..] | [_, "profile", id, ..]) if id.bytes().all(|b| b.is_ascii_digit()) => end(Service::Deezer, format!("https://www.deezer.com/profile/{id}")),
        ("soundcloud.com", [who]) | ("soundcloud.com", [who, "sets"]) if fine(who) && !["discover", "stream", "you", "upload", "search", "pages", "settings"].contains(who) => end(Service::SoundCloud, format!("https://soundcloud.com/{who}")),
        _ => None,
    }
}

/// What a page says about itself: og:title, og:image.
fn og(html: &str, what: &str) -> Option<String> {
    let at = html.find(&format!("property=\"og:{what}\""))?;
    let rest = &html[at..at + html[at..].find('>')?];
    let from = rest.find("content=\"")? + 9;
    Some(net::unescape_html(&rest[from..from + rest[from..].find('"')?]))
}

/// The public playlists on a profile's page.
fn read_profile(s: Service, url: &str) -> Result<Found> {
    let own = |name: Option<String>| name.filter(|n| !n.is_empty()).unwrap_or_else(|| url.rsplit('/').next().unwrap_or("").trim_start_matches('@').into());
    let (name, picture, lists): (_, _, Vec<(String, Way)>) = match s {
        Service::Spotify => {
            let html = net::get_text(url, &[])?;
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, "href=\"/playlist/").into_iter().map(|id| (id.clone(), Way::Open(Link::Spotify { kind: "playlist".into(), id }))).collect())
        }
        Service::YouTube => {
            let html = net::get_text(&format!("{url}/playlists"), &[("Accept-Language", "en"), ("Cookie", "SOCS=CAI")])?;
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, "\"playlistId\":\"").into_iter().filter(|i| i.starts_with("PL")).map(|id| (id.clone(), Way::Open(Link::Playlist(id)))).collect())
        }
        Service::SoundCloud => {
            let html = net::get_text(&format!("{url}/sets"), &[])?;
            let who = url.rsplit('/').next().unwrap_or("");
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, &format!("href=\"/{who}/sets/")).into_iter().map(|id| (id.clone(), Way::Open(Link::SoundCloud { kind: "playlist".into(), url: format!("{url}/sets/{id}") }))).collect())
        }
        Service::Deezer => {
            let id = url.rsplit('/').next().unwrap_or("");
            let me = net::get_json(&format!("https://api.deezer.com/user/{id}"), &[])?;
            let v = net::get_json(&format!("https://api.deezer.com/user/{id}/playlists?limit=200"), &[])?;
            let lists = v["data"].as_array().into_iter().flatten().filter(|p| p["public"] != false && p["nb_tracks"].as_u64() != Some(0)).filter_map(|p| p["id"].as_u64()).map(|id| (id.to_string(), Way::Open(Link::Deezer { kind: "playlist".into(), id: id.to_string() }))).collect();
            (own(me["name"].as_str().map(Into::into)), me["picture_medium"].as_str().map(Into::into), lists)
        }
        _ => return net::other(""),
    };
    if lists.is_empty() {
        return net::other(t("There are no public playlists on that profile"));
    }
    // (The other pages show the first few only.)
    Ok(Found { whole: s == Service::Deezer, who: url.into(), name, picture, lists })
}

/// Every id that comes after some words, once each, in their order.
fn all_after(html: &str, words: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    html.split(words).skip(1).filter_map(|p| p.split(['"', '?', '\\', '/', '&']).next()).filter(|i| !i.is_empty() && i.len() < 200).filter(|i| seen.insert(i.to_string())).map(Into::into).collect()
}

fn open_way(l: &Linked, way: &Way) -> Result<Page> {
    match way {
        Way::Own(c) => page(l, c),
        Way::Open(Link::Playlist(id)) => {
            let mut p = ytm::playlist(id, 1000)?;
            // (For a channel's own playlists, YouTube says the year where the name would be.)
            if let Some(c) = p.collection.as_mut().filter(|_| !l.name.is_empty()) {
                c.owner = l.name.clone();
            }
            Ok(p)
        }
        Way::Open(link) => links::open(link, &|_, _| {}),
    }
}

// ---------------------------------------------------------------- in the app

/// Fetches what's new in an account; each playlist is in the library as soon as it's here.
fn bring(mut l: Linked, found: Found, first: bool, stop: &AtomicBool) {
    let there: Option<HashSet<String>> = found.whole.then(|| found.lists.iter().map(|x| x.0.clone()).collect());
    let known: HashSet<String> = l.lists.iter().map(|e| e.there.clone()).chain(l.left.iter().cloned()).collect();
    let new: Vec<(String, Way)> = found.lists.into_iter().filter(|x| !known.contains(&x.0)).collect();
    (l.who, l.name, l.picture, l.at) = (found.who, found.name, found.picture, store::now_iso());
    let (who, total) = (l.who.clone(), new.len());
    let mine = l.clone();
    post(move |app| app.linked_now(mine, there, if first { total } else { 0 }));
    for (n, (id, way)) in new.into_iter().enumerate().rev() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let page = open_way(&l, &way);
        let who = who.clone();
        post(move |app| app.linked_list(&who, id, page.ok(), if first { Some((total - n, total)) } else { None }));
        std::thread::sleep(Duration::from_millis(150));
    }
    post(move |app| app.linked_done(&who, first));
}

impl App {
    pub fn save_linked(&self) {
        store::save("linked.json", &self.linked);
    }

    fn start_link(&mut self, service: Service, have: Option<(usize, usize)>) -> Arc<AtomicBool> {
        if let Some(g) = self.linking.take() {
            g.stop.store(true, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.linking = Some(Going { service, have, stop: stop.clone() });
        stop
    }

    /// The service's own page asks, in the browser.
    pub fn link_ask(&mut self, s: Service) {
        let stop = self.start_link(s, None);
        let _ = std::thread::Builder::new().name("link".into()).spawn(move || {
            let got = ask(s, &stop).and_then(|(key, token)| {
                let found = account(s, &token)?;
                remember(&found.who, &token, 3000);
                Ok((Linked { service: s.name().into(), key: Some(seal(&key)), ..Default::default() }, found))
            });
            finish(got, &stop);
        });
    }

    /// A profile's address was pasted.
    pub fn link_profile(&mut self, s: Service, url: String) {
        let stop = self.start_link(s, Some((0, 0)));
        let _ = std::thread::Builder::new().name("link".into()).spawn(move || {
            let got = read_profile(s, &url).map(|f| (Linked { service: s.name().into(), ..Default::default() }, f));
            finish(got, &stop);
        });
    }

    pub fn link_stop(&mut self) {
        if let Some(g) = self.linking.take() {
            g.stop.store(true, Ordering::Relaxed);
        }
    }

    fn linked_now(&mut self, mut l: Linked, there: Option<HashSet<String>>, coming: usize) {
        // What's gone there is gone here.
        if let Some(there) = there {
            let (stay, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut l.lists).into_iter().partition(|e| there.contains(&e.there));
            self.drop_lists(&gone.into_iter().map(|e| e.here).collect::<Vec<_>>());
            l.lists = stay;
        }
        match self.linked.iter_mut().find(|o| o.who == l.who) {
            Some(o) => {
                // (Linked once more, it keeps what it had.)
                let key = l.key.clone().or(o.key.clone());
                let lists = if l.lists.is_empty() { o.lists.clone() } else { l.lists.clone() };
                *o = Linked { key, lists, left: o.left.clone(), ..l };
            }
            None => self.linked.push(l),
        }
        if coming > 0 {
            if let Some(g) = &mut self.linking {
                g.have = Some((0, coming));
            }
        }
        self.save_linked();
    }

    fn linked_list(&mut self, who: &str, there: String, page: Option<Page>, have: Option<(usize, usize)>) {
        if let (Some(g), Some(h)) = (&mut self.linking, have) {
            g.have = Some(h);
        }
        let Some(p) = page else { return };
        let Some(c) = p.collection.filter(|_| !p.songs.is_empty()) else { return };
        let Some(l) = self.linked.iter_mut().find(|l| l.who == who) else { return };
        if l.lists.iter().any(|e| e.there == there) {
            return;
        }
        // One that was in the library before stays when the account is unlinked.
        let had = self.set.saved_collections.iter().any(|k| k.id == c.id);
        l.left.retain(|x| *x != there);
        l.lists.push(Entry { there, here: if had { String::new() } else { c.id.clone() } });
        if !had {
            self.imported.insert(c.id.clone(), p.songs);
            self.set.saved_collections.insert(0, Collection { added: Some(store::now_iso()), ..c });
        }
    }

    fn linked_done(&mut self, who: &str, first: bool) {
        let Some(l) = self.linked.iter().find(|l| l.who == who) else { return };
        let (n, name) = (l.lists.len(), l.service.clone());
        self.save_linked();
        store::save("library-tracks.json", &self.imported);
        self.save_settings();
        if first {
            self.linking = None;
            self.done(&if n == 1 { tf("{0} is linked: 1 playlist", &[&name]) } else { tf("{0} is linked: {1} playlists", &[&name, &n]) });
        }
    }

    fn drop_lists(&mut self, gone: &[String]) {
        if gone.iter().all(String::is_empty) {
            return;
        }
        self.set.saved_collections.retain(|c| !gone.contains(&c.id));
        for g in gone {
            self.imported.remove(g);
        }
        store::save("library-tracks.json", &self.imported);
        self.save_settings();
    }

    /// Taken out of the library by hand: it doesn't come back with the next look.
    pub fn forget_linked(&mut self, id: &str) {
        for l in &mut self.linked {
            if let Some(at) = l.lists.iter().position(|e| e.here == id) {
                let e = l.lists.remove(at);
                l.left.push(e.there);
            }
        }
        self.save_linked();
    }

    pub fn unlink(&mut self, who: &str) {
        let Some(at) = self.linked.iter().position(|l| l.who == who) else { return };
        let l = self.linked.remove(at);
        TOKENS.lock().unwrap().get_or_insert_default().remove(who);
        self.drop_lists(&l.lists.iter().map(|e| e.here.clone()).collect::<Vec<_>>());
        self.save_linked();
        self.done(&tf("{0} isn't linked any more", &[&l.service]));
    }

    /// The account that opens a playlist nobody else can.
    pub fn linked_by(&self, id: &str) -> Option<Linked> {
        self.linked.iter().find(|l| l.key.is_some() && l.lists.iter().any(|e| e.here == id)).cloned()
    }

    /// Whether anything changed there: after the start, and every few hours.
    pub fn look_at_linked(&mut self) {
        if self.linked.is_empty() || net::gone() || self.linking.is_some() || self.linked_look.is_some_and(|t| t.elapsed() < Duration::from_secs(4 * 3600)) {
            return;
        }
        self.linked_look = Some(Instant::now());
        let all = self.linked.clone();
        let work = move || {
            for l in all {
                let Some(s) = l.service() else { continue };
                let found = if l.key.is_some() { token(&l).and_then(|t| account(s, &t)) } else { read_profile(s, &l.who) };
                match found {
                    Ok(f) => bring(l, f, false, &AtomicBool::new(false)),
                    Err(e) => store::log(&format!("{} couldn't be looked at: {e}", l.service)),
                }
            }
        };
        spawn(work, |_, ()| {});
    }
}

fn finish(got: Result<(Linked, Found)>, stop: &Arc<AtomicBool>) {
    if stop.load(Ordering::Relaxed) {
        return;
    }
    match got {
        Ok((l, f)) => bring(l, f, true, stop),
        Err(e) => post(move |app| {
            app.linking = None;
            app.fail_by(t("Couldn't link that account"), &e);
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_profile() {
        let p = |s: &str| profile(s).map(|p| (p.0.name(), p.1));
        let y = |s: &'static str, u: &str| Some((s, u.to_string()));
        assert_eq!(p("https://open.spotify.com/user/abc123?si=1"), y("Spotify", "https://open.spotify.com/user/abc123"));
        assert_eq!(p("https://open.spotify.com/intl-de/user/abc123"), y("Spotify", "https://open.spotify.com/user/abc123"));
        assert_eq!(p("https://music.youtube.com/@some.one"), y("YouTube Music", "https://www.youtube.com/@some.one"));
        assert_eq!(p("youtube.com/channel/UCabc/playlists"), y("YouTube Music", "https://www.youtube.com/channel/UCabc"));
        assert_eq!(p("https://www.deezer.com/de/profile/2529"), y("Deezer", "https://www.deezer.com/profile/2529"));
        assert_eq!(p("https://soundcloud.com/some-one"), y("SoundCloud", "https://soundcloud.com/some-one"));
        for no in ["https://soundcloud.com/some-one/a-song", "https://soundcloud.com/discover", "https://open.spotify.com/playlist/1", "hello", "https://www.deezer.com/profile/x1", "https://evil.com/user/1"] {
            assert_eq!(p(no), None, "{no}");
        }
    }

    #[test]
    fn only_its_own_answer() {
        let r = |q: &str| answer(&format!("GET {q} HTTP/1.1\r\nHost: x\r\n\r\n"), "s1");
        assert_eq!(r("/linked?state=s1&code=4%2Fabc"), Some(Ok("4/abc".into())));
        assert!(r("/linked?state=s1&error=access_denied").unwrap().is_err());
        assert_eq!(r("/linked?state=other&code=1"), None);
        assert_eq!(r("/favicon.ico"), None);
    }

    #[test]
    fn ids_once_each() {
        assert_eq!(all_after(r#"<a href="/playlist/A1"><a href="/playlist/B2?x"><a href="/playlist/A1">"#, "href=\"/playlist/"), ["A1", "B2"]);
        assert_eq!(og(r#"<meta property="og:title" content="A &amp; B"/>"#, "title").as_deref(), Some("A & B"));
    }

    /// The services' own profiles, over the internet: `cargo test real_profiles -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_profiles() {
        for url in ["https://open.spotify.com/user/spotify", "https://www.youtube.com/@NoCopyrightSounds", "https://soundcloud.com/soundcloud"] {
            let (s, url) = profile(url).unwrap();
            let f = read_profile(s, &url).unwrap();
            println!("{}: {} with {} playlists, a picture: {}", s.name(), f.name, f.lists.len(), f.picture.is_some());
            let Way::Open(l) = &f.lists[0].1 else { panic!() };
            let p = open_way(&Linked::default(), &Way::Open(l.clone())).unwrap();
            println!("  the first: {} ({} songs) by {}", p.title, p.songs.len(), p.subtitle);
            assert!(!p.songs.is_empty() && !f.name.is_empty());
        }
    }

    #[test]
    fn keys_come_back() {
        let s = seal("a secret key");
        assert!(!s.contains("secret"));
        assert_eq!(open_key(&s).as_deref(), Some("a secret key"));
    }
}
