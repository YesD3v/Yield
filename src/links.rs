// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Public playlists, albums and songs from Spotify, Apple Music, YouTube Music, Amazon Music, SoundCloud and Deezer,
//! without any account. Spotify's embed page
//! gives the first 100 songs; the token it hands every visitor reads the rest (an undocumented door: if it closes,
//! the first 100 stay).

use crate::model::*;
use crate::net::{self, Error, Result};
use crate::services::Service;
use crate::{store, yt, ytm};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Spotify { kind: String, id: String },
    Playlist(String),
    Album(String),
    Channel(String),
    Video(String),
    Deezer { kind: String, id: String },
    /// An address on music.apple.com; a song on an album's page has its number as well.
    Apple { kind: String, url: String, song: String },
    /// "playlist", "album" or "song", and its address on music.amazon.*.
    Amazon { kind: String, url: String },
    /// "playlist" or "song", and its address.
    SoundCloud { kind: String, url: String },
    Short(String),
}

impl Link {
    pub fn service(&self) -> Service {
        match self {
            Link::Spotify { .. } => Service::Spotify,
            Link::Playlist(_) | Link::Album(_) | Link::Channel(_) | Link::Video(_) => Service::YouTube,
            Link::Deezer { .. } => Service::Deezer,
            Link::Apple { .. } => Service::Apple,
            Link::Amazon { .. } => Service::Amazon,
            Link::SoundCloud { .. } => Service::SoundCloud,
            Link::Short(u) if u.contains("spotify") => Service::Spotify,
            Link::Short(u) if u.contains("soundcloud") => Service::SoundCloud,
            Link::Short(_) => Service::Deezer,
        }
    }
    pub fn describe(&self) -> &'static str {
        match self {
            Link::Spotify { kind, .. } => match kind.as_str() {
                "playlist" => "Spotify playlist",
                "album" => "Spotify album",
                _ => "Spotify song",
            },
            Link::Playlist(_) => "YouTube Music playlist",
            Link::Album(_) => "YouTube Music album",
            Link::Channel(_) => "YouTube Music artist",
            Link::Video(_) => "YouTube Music song",
            Link::Amazon { kind, .. } => match kind.as_str() {
                "playlist" => "Amazon Music playlist. Amazon shows visitors its first 50 songs, so up to 50 come in.",
                "album" => "Amazon Music album",
                _ => "Amazon Music song",
            },
            Link::Deezer { .. } => "Deezer link",
            Link::Apple { kind, .. } => match kind.as_str() {
                "playlist" => "Apple Music playlist. Apple shows visitors its first 50 songs, so up to 50 come in.",
                "album" => "Apple Music album",
                _ => "Apple Music song",
            },
            Link::SoundCloud { kind, .. } => if kind == "playlist" { "SoundCloud playlist. SoundCloud only shows visitors its first few songs, so those come in." } else { "SoundCloud song" },
            Link::Short(_) => "Share link",
        }
    }
}

/// Where a share link leads: `at` is the address it ends up at, `page` what's there.
fn landed(at: &str, page: &str) -> Option<Link> {
    let real = |l: &Link| !matches!(l, Link::Short(_));
    if let Some(l) = parse(at).filter(real) {
        return Some(l);
    }
    // (It's an artist or so. What else is on that page isn't what was shared.)
    if ["https://www.deezer.com/", "https://soundcloud.com/"].iter().any(|h| at.starts_with(h)) {
        return None;
    }
    // Spotify's stays where it is, and its page says where to go.
    page.match_indices("https://").map(|(i, _)| page[i..].split(['"', '\'', '<', '&', '\\', ' ']).next().unwrap_or(""))
        .filter(|u| ["https://open.spotify.com/", "https://www.deezer.com/", "https://soundcloud.com/"].iter().any(|h| u.starts_with(h))).find_map(parse)
}

pub fn parse(text: &str) -> Option<Link> {
    // (Some apps share a sentence with the link in it.)
    let text = text.find("https://").map_or(text, |i| &text[i..]).trim();
    let text = if text.starts_with("https://") { text.split_whitespace().next().unwrap_or("") } else { text };
    if let Some(rest) = text.strip_prefix("spotify:") {
        let (kind, id) = rest.split_once(':')?;
        return matches!(kind, "playlist" | "album" | "track").then(|| Link::Spotify { kind: kind.into(), id: id.into() });
    }
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
    let (host, path) = rest.split_once('/')?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let host = host.to_lowercase();
    let arg = |name: &str| query.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(net::unescape);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-") && *p != "embed").collect();
    if host == "spotify.link" || host == "link.deezer.com" || host == "deezer.page.link" || host == "on.soundcloud.com" {
        return Some(Link::Short(text.into()));
    }
    if host.ends_with("spotify.com") {
        let [kind, id, ..] = parts[..] else { return None };
        return matches!(kind, "playlist" | "album" | "track").then(|| Link::Spotify { kind: kind.into(), id: id.into() });
    }
    if host.ends_with("deezer.com") {
        let at = parts.iter().position(|p| matches!(*p, "playlist" | "album" | "track"))?;
        return Some(Link::Deezer { kind: parts[at].into(), id: parts.get(at + 1)?.to_string() });
    }
    if matches!(host.as_str(), "music.apple.com" | "geo.music.apple.com" | "itunes.apple.com") {
        // /us/playlist/name/pl.xxx, /us/album/name/123 (?i=456 for one song), /us/song/name/456
        let rest = if parts.first().is_some_and(|p| p.len() == 2) { &parts[1..] } else { &parts[..] };
        let url = format!("https://music.apple.com/{}", path.trim_matches('/'));
        let (kind, last) = (*rest.first()?, *rest.get(1..)?.last()?);
        let number = last.chars().all(|c| c.is_ascii_digit());
        return match kind {
            "playlist" if last.starts_with("pl.") => Some(Link::Apple { kind: kind.into(), url, song: String::new() }),
            "album" if number => Some(match arg("i").filter(|i| !i.is_empty()) {
                Some(song) => Link::Apple { kind: "song".into(), url, song },
                None => Link::Apple { kind: kind.into(), url, song: String::new() },
            }),
            "song" if number => Some(Link::Apple { kind: kind.into(), url, song: last.into() }),
            _ => None,
        };
    }
    if host.ends_with("soundcloud.com") {
        let url = format!("https://soundcloud.com/{}", path.trim_matches('/'));
        return match parts[..] {
            [_, "sets", _] => Some(Link::SoundCloud { kind: "playlist".into(), url }),
            [user, track] if !matches!(user, "discover" | "search" | "you" | "charts" | "stream") && !matches!(track, "sets" | "tracks" | "albums" | "likes" | "reposts" | "popular-tracks" | "followers" | "following") => {
                Some(Link::SoundCloud { kind: "song".into(), url })
            }
            _ => None,
        };
    }
    if market(&host).is_some() {
        let id = parts.get(1).filter(|i| i.len() >= 8 && i.chars().all(|c| c.is_ascii_alphanumeric()))?;
        let song = arg("trackAsin").filter(|a| a.len() >= 8 && a.chars().all(|c| c.is_ascii_alphanumeric()));
        let at = |kind: &str, what: &str, id: &str| Some(Link::Amazon { kind: kind.into(), url: format!("https://{host}/{what}/{id}") });
        return match *parts.first()? {
            "albums" => match song {
                Some(s) => at("song", "tracks", &s),
                None => at("album", "albums", id),
            },
            "tracks" => at("song", "tracks", id),
            "playlists" => at("playlist", "playlists", id),
            "user-playlists" => at("playlist", "user-playlists", id),
            _ => None,
        };
    }
    if host == "music.youtube.com" {
        return match parts.first().copied()? {
            "watch" => arg("v").map(Link::Video),
            "playlist" => arg("list").map(Link::Playlist),
            "channel" => Some(Link::Channel(parts.get(1)?.to_string())),
            "browse" => {
                let id = parts.get(1)?.to_string();
                Some(if id.starts_with("MPRE") { Link::Album(id) } else if id.starts_with("UC") { Link::Channel(id) } else { Link::Playlist(id) })
            }
            _ => None,
        };
    }
    None
}

/// What a link leads to, as a page. `progress` hears how many songs are in, of how many.
pub fn open(link: &Link, progress: &dyn Fn(usize, usize)) -> Result<Page> {
    match link {
        Link::Spotify { kind, id } => spotify(kind, id, progress),
        Link::Playlist(id) => ytm::playlist(id, 5000),
        Link::Album(id) => ytm::album(id),
        Link::Channel(id) => ytm::artist(id),
        Link::Video(id) => {
            let t = Arc::new(yt::video(id)?);
            Ok(Page { title: t.title.clone(), subtitle: t.artist.clone(), image: t.image_url.clone(), songs: vec![t], ..Default::default() })
        }
        Link::Deezer { kind, id } => deezer(kind, id),
        Link::Apple { kind, url, song } => apple(kind, url, song),
        Link::Amazon { kind, url } => amazon(kind, url),
        Link::SoundCloud { kind, url } => soundcloud(kind, url),
        Link::Short(url) => {
            let (at, status, page) = net::follow(url)?;
            match landed(&at, &page) {
                Some(l) => open(&l, progress),
                None if status != 404 && status >= 400 => Err(net::Error::Status(status)),
                None => net::other("that share link doesn't lead to a playlist, album or song"),
            }
        }
    }
}

// ---------------------------------------------------------------- Spotify

static TOKEN: Mutex<Option<String>> = Mutex::new(None);

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

pub fn embed(kind: &str, id: &str) -> Result<Value> {
    let html = net::get_text(&format!("https://open.spotify.com/embed/{kind}/{id}"), &[])?;
    let json = html.split("<script id=\"__NEXT_DATA__\" type=\"application/json\">").nth(1).and_then(|r| r.split("</script>").next()).unwrap_or("null");
    let mut v: Value = serde_json::from_str(json).unwrap_or_default();
    let state = v.pointer_mut("/props/pageProps/state").map(Value::take).unwrap_or_default();
    if let Some(t) = state.pointer("/settings/session/accessToken").and_then(Value::as_str) {
        *TOKEN.lock().unwrap() = Some(t.into());
    }
    match state.pointer("/data/entity") {
        Some(e) if !e.is_null() => Ok(e.clone()),
        _ => net::other(format!("Couldn't read that Spotify {kind}. Is it public?")),
    }
}

fn picture(entity: &Value) -> Option<String> {
    let all = [&entity["coverArt"]["sources"], &entity["visualIdentity"]["image"]];
    let mut all: Vec<(i64, &str)> = all.iter().filter_map(|a| a.as_array()).flatten().filter_map(|i| Some((i["maxWidth"].as_i64().or(i["width"].as_i64()).unwrap_or(0), i["url"].as_str()?))).collect();
    all.sort();
    all.iter().find(|i| (200..=700).contains(&i.0)).or(all.last()).map(|i| i.1.into())
}

/// The first songs of a playlist (up to a hundred), from its embed page alone.
pub fn embed_songs(id: &str) -> Result<Vec<Song>> {
    spotify_first("playlist", id).map(|p| p.songs)
}

fn spotify_first(kind: &str, id: &str) -> Result<Page> {
    let e = embed(kind, id)?;
    let songs = e["trackList"].as_array().into_iter().flatten().filter(|t| t["entityType"].is_null() || t["entityType"] == "track").map(|t| {
        Arc::new(Track {
            title: s(&t["title"]),
            artist: s(&t["subtitle"]).replace('\u{a0}', " "),
            duration: t["duration"].as_f64().unwrap_or(0.0) / 1000.0,
            spotify_id: t["uri"].as_str().and_then(|u| u.rsplit(':').next()).map(Into::into),
            is_explicit: t["isExplicit"].as_bool(),
            ..Default::default()
        })
    }).collect();
    Ok(Page { songs, ..Default::default() })
}

fn spotify(kind: &str, id: &str, progress: &dyn Fn(usize, usize)) -> Result<Page> {
    let e = embed(kind, id)?;
    let name = if e["name"].is_string() { s(&e["name"]) } else { s(&e["title"]) };
    let image = picture(&e);
    if kind == "track" {
        let artist = e["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ");
        let t = Track { title: name.clone(), artist: artist.clone(), duration: e["duration"].as_f64().unwrap_or(0.0) / 1000.0, image_url: image.clone(), spotify_id: Some(id.into()), is_explicit: e["isExplicit"].as_bool(), ..Default::default() };
        return Ok(Page { title: name, subtitle: artist, image, songs: vec![Arc::new(t)], ..Default::default() });
    }
    let album = kind == "album";
    let read = |t: &Value| {
        (t["entityType"].is_null() || t["entityType"] == "track").then(|| {
            Arc::new(Track {
                title: s(&t["title"]),
                artist: s(&t["subtitle"]).replace('\u{a0}', " "),
                album: if album { name.clone() } else { String::new() },
                image_url: if album { image.clone() } else { None },
                duration: t["duration"].as_f64().unwrap_or(0.0) / 1000.0,
                spotify_id: t["uri"].as_str().and_then(|u| u.rsplit(':').next()).map(Into::into),
                is_explicit: t["isExplicit"].as_bool(),
                ..Default::default()
            })
        })
    };
    let mut songs: Vec<Song> = e["trackList"].as_array().into_iter().flatten().filter_map(read).collect();
    let owner = s(&e["subtitle"]);
    if !album {
        // Undocumented: without it, the first 100 stay.
        match rest(id, &songs, progress) {
            Ok(more) => songs.extend(more),
            Err(e) => store::log(&format!("spotify: only the first {} songs: {e}", songs.len())),
        }
    }
    Ok(Page {
        collection: Some(Collection { id: id.into(), name: name.clone(), owner: owner.clone(), image_url: image.clone(), kind: if album { Kind::Album } else { Kind::Playlist }, added: None }),
        title: name,
        subtitle: owner,
        image,
        songs,
        ..Default::default()
    })
}

fn backend(url: &str) -> Result<Value> {
    for wait in [0, 2, 4, 8] {
        std::thread::sleep(std::time::Duration::from_secs(wait));
        let token = TOKEN.lock().unwrap().clone().ok_or(Error::Other("no token".into()))?;
        match net::get_json(url, &[("Authorization", &format!("Bearer {token}")), ("Accept", "application/json")]) {
            Err(Error::Status(429)) => continue,
            a => return a,
        }
    }
    Err(Error::Status(429))
}

/// The songs of a long playlist past the ones that are here.
fn rest(id: &str, have: &[Song], progress: &dyn Fn(usize, usize)) -> Result<Vec<Song>> {
    if have.len() < 95 {
        return Ok(vec![]);
    }
    let mut uris: Vec<String> = Vec::new();
    loop {
        let v = backend(&format!("https://spclient.wg.spotify.com/playlist/v2/playlist/{id}?from={}&length=500", uris.len()))?;
        let items = v.pointer("/contents/items").and_then(Value::as_array).cloned().unwrap_or_default();
        uris.extend(items.iter().filter_map(|i| i["uri"].as_str()).map(Into::into));
        if items.is_empty() || v.pointer("/contents/truncated") != Some(&Value::Bool(true)) {
            break;
        }
    }
    let here: std::collections::HashSet<&str> = have.iter().filter_map(|t| t.spotify_id.as_deref()).collect();
    let missing: Vec<&str> = uris.iter().filter_map(|u| u.strip_prefix("spotify:track:")).filter(|i| !here.contains(i)).collect();
    let total = have.len() + missing.len();
    let mut out: Vec<Song> = Vec::new();
    for part in missing.chunks(48) {
        let found: Vec<Option<Song>> = std::thread::scope(|s| {
            let jobs: Vec<_> = part.chunks(6).map(|c| s.spawn(move || c.iter().map(|id| details(id).ok()).collect::<Vec<_>>())).collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        });
        out.extend(found.into_iter().flatten());
        progress(have.len() + out.len(), total);
    }
    Ok(out)
}

/// Spotify's ids are base 62; its backend wants the number in hex.
fn hex_id(id: &str) -> String {
    let n = id.bytes().fold(0u128, |n, b| {
        let d = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'z' => b - b'a' + 10,
            _ => b.wrapping_sub(b'A').wrapping_add(36),
        };
        n.wrapping_mul(62).wrapping_add(d as u128)
    });
    format!("{n:032x}")
}

fn details(id: &str) -> Result<Song> {
    let v = backend(&format!("https://spclient.wg.spotify.com/metadata/4/track/{}?market=from_token", hex_id(id)))?;
    let covers = v.pointer("/album/cover_group/image").and_then(Value::as_array).cloned().unwrap_or_default();
    let cover = covers.iter().find(|i| i["size"] == "DEFAULT").or(covers.first());
    Ok(Arc::new(Track {
        title: s(&v["name"]),
        artist: v["artist"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", "),
        album: s(&v["album"]["name"]),
        duration: v["duration"].as_f64().unwrap_or(0.0) / 1000.0,
        image_url: cover.and_then(|c| c["file_id"].as_str()).map(|f| format!("https://i.scdn.co/image/{f}")),
        spotify_id: Some(id.into()),
        is_explicit: Some(v["explicit"] == true),
        ..Default::default()
    }))
}

// ---------------------------------------------------------------- covers of Spotify's songs

pub static COVERS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(store::load("covers.json")));

/// A song's cover: its own, or the one found for it.
pub fn cover(t: &Track) -> Option<String> {
    t.image_url.clone().or_else(|| COVERS.lock().unwrap().get(t.spotify_id.as_deref()?).cloned())
}

pub fn find_cover(id: &str) -> Result<()> {
    let v = net::get_json(&format!("https://open.spotify.com/oembed?url=https://open.spotify.com/track/{id}"), &[])?;
    if let Some(u) = v["thumbnail_url"].as_str() {
        COVERS.lock().unwrap().insert(id.into(), u.into());
    }
    Ok(())
}

pub fn save_covers() {
    store::save("covers.json", &*COVERS.lock().unwrap());
}

// ---------------------------------------------------------------- Apple Music and SoundCloud (their web pages' own data)

/// What stands between two pieces of a page.
fn between<'a>(html: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &html[html.find(from)? + from.len()..];
    rest.find(to).map(|i| &rest[..i])
}

fn apple_art(v: &Value, size: u32) -> Option<String> {
    Some(v.pointer("/dictionary/url")?.as_str()?.replace("{w}", &size.to_string()).replace("{h}", &size.to_string()).replace("{f}", "jpg"))
}

fn apple(kind: &str, url: &str, song: &str) -> Result<Page> {
    let html = net::get_text(url, &[])?;
    if kind == "song" && !url.contains("/album/") {
        let v: Value = between(&html, r#"<script id=schema:song type="application/ld+json">"#, "</script>").and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
        if v["name"].is_null() {
            return net::other("Couldn't read that Apple Music song.");
        }
        let by = if v.pointer("/audio/byArtist/0").is_some() { &v["audio"]["byArtist"][0]["name"] } else { &v["audio"]["byArtist"]["name"] };
        let t = Track {
            title: net::unescape_html(&s(&v["name"])),
            artist: net::unescape_html(&s(by)),
            album: net::unescape_html(&s(&v["audio"]["inAlbum"]["name"])),
            duration: iso_span(v["timeRequired"].as_str().unwrap_or("")),
            image_url: v["image"].as_str().map(|u| u.replace("1200x630bb", "300x300bb")),
            ..Default::default()
        };
        return Ok(one(t));
    }
    let v: Value = between(&html, r#"<script type="application/json" id="serialized-server-data">"#, "</script>").and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
    let Some(sections) = v.pointer("/data/0/data/sections").and_then(Value::as_array) else { return net::other("Couldn't read that Apple Music page. Is it public?") };
    let none = Value::Null;
    let header = sections.iter().find(|s| s["itemKind"] == "containerDetailHeaderLockup").map_or(&none, |s| &s["items"][0]);
    let items = || sections.iter().filter(|s| s["itemKind"] == "trackLockup").filter_map(|s| s["items"].as_array()).flatten();
    let name = header["title"].as_str().unwrap_or("Apple Music").to_string();
    let on_album = url.contains("/album/");
    let read = |t: &Value| Track {
        title: s(&t["title"]),
        artist: t["artistName"].as_str().or(t.pointer("/subtitleLinks/0/title").and_then(Value::as_str)).unwrap_or("").into(),
        album: t.pointer("/tertiaryLinks/0/title").and_then(Value::as_str).map_or(if on_album { name.clone() } else { String::new() }, Into::into),
        duration: t["duration"].as_f64().unwrap_or(0.0) / 1000.0,
        image_url: apple_art(&t["artwork"], 300).or_else(|| apple_art(&header["artwork"], 300).filter(|_| on_album)),
        is_explicit: t["showExplicitBadge"].as_bool(),
        ..Default::default()
    };
    if kind == "song" {
        return match items().find(|t| t.pointer("/contentDescriptor/identifiers/storeAdamID").is_some_and(|i| i.as_str() == Some(song) || i.to_string() == song)) {
            Some(t) => Ok(one(read(t))),
            None => net::other("Couldn't find that song on its Apple Music album."),
        };
    }
    let songs: Vec<Song> = items().filter(|t| t["isDisabled"] != true).map(|t| Arc::new(read(t))).collect();
    let owner = header.pointer("/subtitleLinks/0/title").and_then(Value::as_str).unwrap_or("Apple Music").to_string();
    Ok(list(url, name, owner, apple_art(&header["artwork"], 600), if on_album { Kind::AppleAlbum } else { Kind::ApplePlaylist }, songs))
}

fn soundcloud(kind: &str, url: &str) -> Result<Page> {
    let html = net::get_text(url, &[])?;
    let v: Value = between(&html, "window.__sc_hydration = ", ";</script>").and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
    let what = if kind == "song" { "sound" } else { "playlist" };
    let Some(d) = v.as_array().into_iter().flatten().find(|x| x["hydratable"] == what).map(|x| &x["data"]) else { return net::other("Couldn't read that SoundCloud page. Is it public?") };
    let art = |v: &Value| v.as_str().map(|u| u.replace("-large.", "-t500x500."));
    let read = |t: &Value| Track {
        title: s(&t["title"]),
        // The artist the uploader named, if any; otherwise whoever uploaded it.
        artist: t.pointer("/publisher_metadata/artist").and_then(Value::as_str).filter(|a| !a.is_empty()).or(t.pointer("/user/username").and_then(Value::as_str)).unwrap_or("").into(),
        album: t.pointer("/publisher_metadata/album_title").and_then(Value::as_str).unwrap_or("").into(),
        duration: t["full_duration"].as_f64().or(t["duration"].as_f64()).unwrap_or(0.0) / 1000.0,
        image_url: art(&t["artwork_url"]).or_else(|| art(&t["user"]["avatar_url"])),
        ..Default::default()
    };
    if kind == "song" {
        return Ok(one(read(d)));
    }
    // The page has the details of the first few songs only; the rest are bare numbers.
    let songs: Vec<Song> = d["tracks"].as_array().into_iter().flatten().filter(|t| t["title"].is_string()).map(|t| Arc::new(read(t))).collect();
    let owner = d.pointer("/user/username").and_then(Value::as_str).unwrap_or("SoundCloud").to_string();
    let image = art(&d["artwork_url"]).or_else(|| songs.first().and_then(|s| s.image_url.clone()));
    Ok(list(url, d["title"].as_str().unwrap_or("SoundCloud").into(), owner, image, Kind::SoundCloudPlaylist, songs))
}

/// Amazon Music's shops: the end of the address, the shop's number and its country.
fn market(host: &str) -> Option<(&'static str, &'static str)> {
    Some(match host.strip_prefix("music.amazon.")? {
        "com" => ("ATVPDKIKX0DER", "US"),
        "ca" => ("A2EUQ1WTGCTBG2", "CA"),
        "co.uk" => ("A1F83G8C2ARO7P", "GB"),
        "de" => ("A1PA6795UKMFR9", "DE"),
        "fr" => ("A13V1IB3VIYZZH", "FR"),
        "it" => ("APJ6JRA9NG5V4", "IT"),
        "es" => ("A1RKKUPIHCS9HS", "ES"),
        "co.jp" => ("A1VC38T7YXB528", "JP"),
        "com.au" => ("A39IBJ37TRP1C6", "AU"),
        "com.br" => ("A2Q3Y263D00KWC", "BR"),
        "com.mx" => ("A1AM78C64UM0Y8", "MX"),
        "in" => ("A21TJRUUN4KGV", "IN"),
        _ => return None,
    })
}

/// Amazon Music's player for other websites: it lists what's on a playlist or an album, for anyone.
fn amazon(kind: &str, url: &str) -> Result<Page> {
    let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("music.amazon.com");
    let (shop, country) = market(host).unwrap_or(("ATVPDKIKX0DER", "US"));
    let id = url.rsplit('/').next().unwrap_or("");
    let html = net::get_text(&format!("https://{host}/embed/{id}/?marketplaceId={shop}&musicTerritory={country}"), &[])?;
    match read_amazon(&html, kind, url) {
        Some(p) => Ok(p),
        None => net::other("Couldn't read that Amazon Music page. Is it public, and from your country's Amazon?"),
    }
}

fn read_amazon(html: &str, kind: &str, url: &str) -> Option<Page> {
    let words = |s: &str| net::unescape_html(s).replace("&#x27;", "'").replace("&#x3D;", "=").replace("&#x60;", "`").split_whitespace().collect::<Vec<_>>().join(" ");
    // What a link in a piece of the page says: the text between its tags.
    let said = |part: &str, from: &str| between(&part[part.find(from)?..], ">", "</a>").map(words);
    let head = &html[html.find("class=\"headerDetails\"")?..];
    let name = said(head, "id=\"contentTitle\"")?;
    let art = |u: &str, size: u32| {
        // ".../I/61Ul._SY96_.jpg": the size is part of the name.
        let at = u.rfind("._").filter(|_| !u.contains("%7C"));
        at.map_or(u.to_string(), |i| format!("{}._SY{size}_.jpg", &u[..i]))
    };
    let image = html.find("headerImg").and_then(|i| between(&html[i..], "<img src=\"", "\"")).map(|u| art(&words(u), 600));
    let by = between(head, "class=\"headerMetaData grey truncate\">", "class=\"invertedControls\"").and_then(|p| said(p, "<a ")).unwrap_or_default();
    let songs: Vec<Song> = html.split("<li class=\"trackItem").skip(1).filter_map(|part| {
        let link = |from: &str| said(&part[part.find(from)?..], "<a ");
        let title = link("trackListTitle")?;
        let explicit = title.ends_with("[Explicit]");
        Some(Arc::new(Track {
            title: title.trim_end_matches("[Explicit]").trim().into(),
            artist: link("trackListArtist").filter(|a| !a.is_empty()).unwrap_or_else(|| by.clone()),
            album: if kind == "album" { name.clone() } else { String::new() },
            image_url: between(part, "background-image: url('", "'").map(|u| art(&words(u), 300)).or_else(|| image.clone().filter(|_| kind != "playlist")),
            is_explicit: Some(explicit),
            ..Default::default()
        }))
    }).collect();
    if songs.is_empty() {
        let t = Track { title: name.trim_end_matches("[Explicit]").trim().into(), artist: by, image_url: image, is_explicit: Some(name.ends_with("[Explicit]")), ..Default::default() };
        return (kind == "song").then(|| one(t));
    }
    if kind == "song" {
        return Some(one(Track::clone(&songs[0])));
    }
    let owner = if by.is_empty() { "Amazon Music".into() } else { by };
    Some(list(url, name, owner, image, if kind == "album" { Kind::AmazonAlbum } else { Kind::AmazonPlaylist }, songs))
}

/// "PT3M25S" in seconds.
pub fn iso_span(s: &str) -> f64 {
    let (mut all, mut n) = (0.0, String::new());
    for c in s.trim_start_matches("PT").chars() {
        let unit = match c { 'H' => 3600.0, 'M' => 60.0, 'S' => 1.0, _ => { n.push(c); continue; } };
        all += n.parse::<f64>().unwrap_or(0.0) * unit;
        n.clear();
    }
    all
}

/// A single song, as a page.
fn one(t: Track) -> Page {
    Page { title: t.title.clone(), subtitle: t.artist.clone(), image: t.image_url.clone(), songs: vec![Arc::new(t)], ..Default::default() }
}

fn list(id: &str, name: String, owner: String, image: Option<String>, kind: Kind, songs: Vec<Song>) -> Page {
    let collection = Some(Collection { id: id.into(), name: name.clone(), owner: owner.clone(), image_url: image.clone(), kind, added: None });
    Page { title: name, subtitle: owner, image, songs, collection, ..Default::default() }
}

// ---------------------------------------------------------------- Deezer

fn deezer(kind: &str, id: &str) -> Result<Page> {
    let v = net::get_json(&format!("https://api.deezer.com/{kind}/{id}"), &[])?;
    if !v["error"].is_null() {
        return net::other("Deezer doesn't show that one. Is it public?");
    }
    let name = s(&v["title"]);
    let cover = |v: &Value| v["cover_big"].as_str().or(v["picture_big"].as_str()).map(Into::into);
    let read = |t: &Value| Arc::new(Track {
        title: s(&t["title"]),
        artist: s(&t["artist"]["name"]),
        album: if kind == "album" { name.clone() } else { s(&t["album"]["title"]) },
        duration: t["duration"].as_f64().unwrap_or(0.0),
        is_explicit: t["explicit_lyrics"].as_bool(),
        image_url: cover(&t["album"]).or_else(|| cover(&v)),
        ..Default::default()
    });
    if kind == "track" {
        let t = read(&v);
        return Ok(Page { title: name.clone(), subtitle: t.artist.clone(), image: t.image_url.clone(), songs: vec![t], ..Default::default() });
    }
    let mut songs: Vec<Song> = v.pointer("/tracks/data").and_then(Value::as_array).into_iter().flatten().map(read).collect();
    let total = v["nb_tracks"].as_u64().unwrap_or(0) as usize;
    while songs.len() < total {
        let more = net::get_json(&format!("https://api.deezer.com/{kind}/{id}/tracks?index={}&limit=100", songs.len()), &[])?;
        let found: Vec<Song> = more["data"].as_array().into_iter().flatten().map(read).collect();
        if found.is_empty() {
            break;
        }
        songs.extend(found);
    }
    let owner = if kind == "album" { s(&v["artist"]["name"]) } else { s(&v["creator"]["name"]) };
    Ok(Page {
        collection: Some(Collection { id: format!("deezer:{id}"), name: name.clone(), owner: owner.clone(), image_url: cover(&v), kind: if kind == "album" { Kind::DeezerAlbum } else { Kind::DeezerPlaylist }, added: None }),
        title: name.clone(),
        subtitle: owner,
        image: cover(&v),
        songs,
        ..Default::default()
    })
}

/// The address a collection has on the web.
pub fn address(c: &Collection) -> Option<String> {
    let id = &c.id;
    Some(match c.kind {
        // (What someone likes there has no address.)
        Kind::Playlist if id.contains(':') => return None,
        Kind::Playlist => format!("https://open.spotify.com/playlist/{id}"),
        Kind::Album => format!("https://open.spotify.com/album/{id}"),
        Kind::YouTubePlaylist => format!("https://www.youtube.com/playlist?list={id}"),
        Kind::MusicAlbum => format!("https://music.youtube.com/browse/{id}"),
        Kind::MusicPlaylist => format!("https://music.youtube.com/playlist?list={}", id.strip_prefix("VL").unwrap_or(id)),
        Kind::DeezerPlaylist | Kind::DeezerAlbum => format!("https://www.deezer.com/{}/{}", if c.kind.is_album() { "album" } else { "playlist" }, id.strip_prefix("deezer:")?),
        _ => id.starts_with("http").then(|| id.clone())?,
    })
}

/// The link a kept collection came from.
pub fn of(c: &Collection) -> Option<Link> {
    Some(match c.kind {
        Kind::Playlist => Link::Spotify { kind: "playlist".into(), id: c.id.clone() },
        Kind::Album => Link::Spotify { kind: "album".into(), id: c.id.clone() },
        Kind::YouTubePlaylist | Kind::MusicPlaylist => Link::Playlist(c.id.clone()),
        Kind::MusicAlbum => Link::Album(c.id.clone()),
        Kind::DeezerPlaylist | Kind::DeezerAlbum => Link::Deezer { kind: if c.kind.is_album() { "album" } else { "playlist" }.into(), id: c.id.strip_prefix("deezer:").unwrap_or(&c.id).into() },
        Kind::ApplePlaylist | Kind::AppleAlbum => Link::Apple { kind: if c.kind.is_album() { "album" } else { "playlist" }.into(), url: c.id.clone(), song: String::new() },
        Kind::SoundCloudPlaylist => Link::SoundCloud { kind: "playlist".into(), url: c.id.clone() },
        Kind::AmazonPlaylist | Kind::AmazonAlbum => Link::Amazon { kind: if c.kind.is_album() { "album" } else { "playlist" }.into(), url: c.id.clone() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_links_lead_where_they_end_up() {
        let deezer = |kind: &str, id: &str| Some(Link::Deezer { kind: kind.into(), id: id.into() });
        // The page of a playlist names the one who made it first: that isn't what was shared.
        let page = r#"<a href="https://www.deezer.com/en/profile/987654321">x</a><link href="https://www.deezer.com/en/playlist/7">"#;
        assert_eq!(landed("https://www.deezer.com/en/playlist/1234567890?host=66&utm_source=user_sharing", page), deezer("playlist", "1234567890"));
        assert_eq!(landed("https://www.deezer.com/en/album/15260777?host=1", ""), deezer("album", "15260777"));
        // An artist isn't one of the albums on that page, and a link that's gone isn't anything.
        assert_eq!(landed("https://www.deezer.com/en/artist/687?host=1", r#""https://www.deezer.com/en/album/1""#), None);
        assert_eq!(landed("https://www.deezer.com/deezer-links-404", r#""https://www.deezer.com/search/""#), None);
        // Spotify's says it on the page.
        let page = r#"<a href="https://open.spotify.com/">y</a><a href="https://open.spotify.com/playlist/0aB1cD2eF3gH4iJ5kL6mN7?si=s1">x</a>"#;
        assert_eq!(landed("https://spotify.app.link/aB3dE5fG7hJ?_p=c2", page), Some(Link::Spotify { kind: "playlist".into(), id: "0aB1cD2eF3gH4iJ5kL6mN7".into() }));
        assert!(matches!(landed("https://soundcloud.com/podlodka/podlodka-166?ref=clipboard", ""), Some(Link::SoundCloud { .. })));
        assert_eq!(parse("Listen to this playlist on Deezer: https://link.deezer.com/s/33nn9 \n"), Some(Link::Short("https://link.deezer.com/s/33nn9".into())));
    }

    #[test]
    fn apple_and_soundcloud_links() {
        let kind = |s: &str| match parse(s) {
            Some(Link::Apple { kind, song, .. }) => format!("apple {kind} {song}"),
            Some(Link::SoundCloud { kind, url }) => format!("sc {kind} {url}"),
            Some(Link::Short(_)) => "short".into(),
            _ => "no".into(),
        };
        assert_eq!(kind("https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb"), "apple playlist ");
        assert_eq!(kind("https://music.apple.com/us/album/graduation/1451901307?i=1451901314"), "apple song 1451901314");
        assert_eq!(kind("https://music.apple.com/us/album/graduation/1451901307"), "apple album ");
        assert_eq!(kind("https://music.apple.com/us/song/stronger/1451901314"), "apple song 1451901314");
        assert_eq!(kind("https://music.apple.com/us/browse"), "no");
        assert_eq!(kind("https://soundcloud.com/user/sets/one?si=1"), "sc playlist https://soundcloud.com/user/sets/one");
        assert_eq!(kind("https://soundcloud.com/user/song"), "sc song https://soundcloud.com/user/song");
        assert_eq!(kind("https://soundcloud.com/user/likes"), "no");
        assert_eq!(kind("https://on.soundcloud.com/abc"), "short");
        assert_eq!(iso_span("PT3M25S"), 205.0);
    }

    #[test]
    fn links() {
        let sp = |k: &str, i: &str| Some(Link::Spotify { kind: k.into(), id: i.into() });
        assert_eq!(parse("https://open.spotify.com/intl-de/playlist/37i9dQ?si=abc"), sp("playlist", "37i9dQ"));
        assert_eq!(parse("spotify:album:1A2"), sp("album", "1A2"));
        assert_eq!(parse("https://music.youtube.com/watch?v=abc&list=RD"), Some(Link::Video("abc".into())));
        assert_eq!(parse("https://music.youtube.com/playlist?list=PL1"), Some(Link::Playlist("PL1".into())));
        assert_eq!(parse("https://youtu.be/xyz?t=4"), None, "videos aren't music");
        assert_eq!(parse("https://www.youtube.com/playlist?list=PL1"), None);
        let am = |k: &str, u: &str| Some(Link::Amazon { kind: k.into(), url: u.into() });
        assert_eq!(parse("https://music.amazon.com/user-playlists/8d35a746d2b4465ba797a8e04400ff90dede?ref=dm_sh"), am("playlist", "https://music.amazon.com/user-playlists/8d35a746d2b4465ba797a8e04400ff90dede"));
        assert_eq!(parse("https://music.amazon.de/albums/B0GGW819YD"), am("album", "https://music.amazon.de/albums/B0GGW819YD"));
        assert_eq!(parse("https://music.amazon.com/albums/B0GGW819YD?trackAsin=B0GGW77DVS&ref=x"), am("song", "https://music.amazon.com/tracks/B0GGW77DVS"));
        assert_eq!(parse("https://music.amazon.com/artists/B0G5VCWWQ3"), None);
        assert_eq!(parse("https://music.amazon.com.evil.example/albums/B0GGW819YD"), None);
        assert_eq!(parse("https://www.deezer.com/en/album/302127"), Some(Link::Deezer { kind: "album".into(), id: "302127".into() }));
        assert_eq!(parse("daft punk"), None);
        assert_eq!(parse("https://example.com/playlist/1"), None);
    }

    /// The way Amazon's player for other websites lists songs.
    #[test]
    fn amazon_pages() {
        let page = r#"<a class="headerImg refLink"> <img src="https://m.media-amazon.com/images/I/61Ul._SY176_.jpg" alt=""> </a>
            <div class="headerDetails"> <a id="contentTitle" href="x" tabindex="0">Mine &amp; Yours </a>
            <div class="headerMetaData grey truncate"> <span> 2 songs </span> </div> <div class="invertedControls"></div></div>
            <li class="trackItem user"> <div style="background-image: url('https://m.media-amazon.com/images/I/9._SY96_.jpg');"></div>
            <div class="trackListTitle truncate"> <a href="u" aria-label="song, By God"> By God [Explicit] </a> </div>
            <div class="trackListArtist truncate"> <a href="u"> Zach Bryan &amp; Lana Del Rey </a> </div> </li>
            <li class="trackItem user"> <div class="trackListTitle truncate"> <a href="u"> It&#x27;s Two </a> </div> <div class="trackListArtist truncate"> <a href="u"> B </a> </div> </li>"#;
        let p = read_amazon(page, "playlist", "https://music.amazon.com/user-playlists/1").unwrap();
        assert_eq!((p.title.as_str(), p.subtitle.as_str(), p.songs.len()), ("Mine & Yours", "Amazon Music", 2));
        assert_eq!((p.songs[0].title.as_str(), p.songs[0].artist.as_str(), p.songs[0].is_explicit), ("By God", "Zach Bryan & Lana Del Rey", Some(true)));
        assert_eq!(p.songs[0].image_url.as_deref(), Some("https://m.media-amazon.com/images/I/9._SY300_.jpg"));
        assert_eq!((p.songs[1].title.as_str(), p.songs[1].is_explicit), ("It's Two", Some(false)));
        assert_eq!(p.image.as_deref(), Some("https://m.media-amazon.com/images/I/61Ul._SY600_.jpg"));
    }

    #[test]
    fn everyone_on_a_song() {
        let n = |s: &str| crate::model::names(s).join("|");
        assert_eq!(n("A$AP Rocky, Joe Fox, Kanye West"), "A$AP Rocky|Joe Fox|Kanye West");
        assert_eq!(n("Madvillain, Madlib & MF Doom"), "Madvillain|Madlib|MF Doom");
        assert_eq!(n("Tyler, The Creator, Kali Uchis"), "Tyler, The Creator|Kali Uchis");
        assert_eq!(n("Earth, Wind & Fire"), "Earth, Wind & Fire");
        assert_eq!(n("Bob Marley & The Wailers"), "Bob Marley & The Wailers");
        assert_eq!(n("Garth Brooks feat. Kelly Clarkson"), "Garth Brooks|Kelly Clarkson");
        assert_eq!(n("MF DOOM"), "MF DOOM");
        assert_eq!(n(""), "");
    }

    #[test]
    fn spotify_ids_in_hex() {
        assert_eq!(hex_id("6rqhFgbbKwnb9MLmUQDhG6"), "d3aca7e43e3b452cbfa9ddd2eab9497e");
    }
}
