// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! YouTube Music, through the API its own website uses: search, artists, albums, playlists, charts, moods and
//! radio. No account and no key. Songs from here play the exact upload it lists.

use crate::model::*;
use crate::net::{self, Result, find, find_all};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

const SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
const VIDEOS: &str = "EgWKAQIQAWoKEAkQBRAKEAMQBA==";
const ARTISTS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA==";
const ALBUMS: &str = "EgWKAQIYAWoKEAkQBRAKEAMQBA==";
const FEATURED: &str = "EgeKAQQoADgBagwQDhAKEAMQBRAJEAQ=";
const COMMUNITY: &str = "EgeKAQQoAEABagoQCRAFEAoQAxAE";

pub fn post(endpoint: &str, mut body: Value) -> Result<Value> {
    body["context"] = json!({"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20250101.01.00", "hl": "en", "gl": "US"}});
    net::youtube("music.youtube.com", endpoint, &body, &[("Origin", "https://music.youtube.com")])
}

fn browse_raw(id: &str, params: Option<&str>) -> Result<Value> {
    let mut body = json!({"browseId": id});
    if let Some(p) = params.filter(|p| !p.is_empty()) {
        body["params"] = net::unescape(p).into();
    }
    post("browse", body)
}

// ---------------------------------------------------------------- reading its answers

pub fn text(v: &Value) -> String {
    if let Some(s) = v["simpleText"].as_str() {
        return s.into();
    }
    v["runs"].as_array().into_iter().flatten().filter_map(|r| r["text"].as_str()).collect()
}

pub fn duration(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(parts.iter().fold(0.0, |t, p| t * 60.0 + p.parse::<f64>().unwrap_or(0.0)))
}

/// Google's pictures come in any size: the address says which.
pub fn sized(url: &str, size: u32) -> String {
    if !url.contains("googleusercontent.com") && !url.contains("ggpht.com") {
        return url.into();
    }
    let Some(at) = url.rfind('=') else { return url.into() };
    let (head, tail) = url.split_at(at);
    let rest = tail.split_once('-').map_or("", |x| x.1);
    if tail.starts_with("=w") {
        let rest = rest.split_once('-').map_or(String::new(), |x| format!("-{}", x.1));
        return format!("{head}=w{size}-h{size}{rest}");
    }
    if tail.starts_with("=s") {
        return if rest.is_empty() { format!("{head}=s{size}") } else { format!("{head}=s{size}-{rest}") };
    }
    url.into()
}

fn image(v: &Value, size: u32) -> Option<String> {
    let url = find(v, "thumbnails")?.as_array()?.last()?["url"].as_str()?;
    let url = if url.starts_with("//") { format!("https:{url}") } else { url.into() };
    Some(sized(&url, size))
}

/// A picture that's much wider than it's high, at about the size of a window.
fn wide(v: &Value) -> Option<String> {
    let mut all: Vec<(f64, &str)> = find(v, "thumbnails")?.as_array()?.iter().filter_map(|t| {
        let (w, h) = (t["width"].as_f64()?, t["height"].as_f64()?);
        (h > 0.0 && w / h >= 1.7).then_some((w, t["url"].as_str()?))
    }).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.iter().find(|t| t.0 >= 1400.0).or(all.last()).map(|t| t.1.into())
}

fn browse_id(nav: &Value) -> Option<&str> {
    nav.pointer("/browseEndpoint/browseId")?.as_str()
}

fn page_type(nav: &Value) -> &str {
    nav.pointer("/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType").and_then(Value::as_str).unwrap_or("")
}

/// Splits runs at the " • " between them.
fn segments(runs: &Value) -> Vec<Vec<&Value>> {
    let mut out: Vec<Vec<&Value>> = vec![vec![]];
    for r in runs.as_array().into_iter().flatten() {
        if r["text"].as_str().is_some_and(|t| t.trim() == "•") { out.push(vec![]) } else { out.last_mut().unwrap().push(r) }
    }
    out.retain(|s| !s.is_empty());
    out
}

fn joined(seg: &[&Value]) -> String {
    seg.iter().filter_map(|r| r["text"].as_str()).collect::<String>().trim().to_string()
}

/// The artists in a piece of a line, each with their page.
fn credits(seg: &[&Value]) -> Vec<Credit> {
    let all: Vec<Credit> = seg.iter().filter(|r| matches!(page_type(&r["navigationEndpoint"]), "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL"))
        .filter_map(|r| Some(Credit { name: r["text"].as_str()?.trim().into(), id: browse_id(&r["navigationEndpoint"]).map(Into::into) })).collect();
    // (Some have no page, and are only words between the others: then the line itself says who's there.)
    let words = seg.iter().filter(|r| r["navigationEndpoint"].is_null()).filter_map(|r| r["text"].as_str()).any(|w| !matches!(w.trim(), "," | "&" | "" | "and"));
    if words { vec![] } else { all }
}

fn first_id(seg: &[&Value]) -> Option<String> {
    seg.iter().find_map(|r| browse_id(&r["navigationEndpoint"])).map(str::to_string)
}

fn is_count(s: &str) -> bool {
    ["like", "likes", "plays", "views", "play", "view"].iter().any(|w| s.split_whitespace().last() == Some(w))
}

fn is_year(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit())
}

/// What an album's own page knows about every one of its songs.
#[derive(Default, Clone)]
struct Around {
    artist: String,
    artist_id: Option<String>,
    album: String,
    album_id: Option<String>,
    cover: Option<String>,
}

fn to_track(kind: &str, n: &Value, around: &Around) -> Option<Track> {
    if kind == "musicTwoRowItemRenderer" {
        let id = n.pointer("/navigationEndpoint/watchEndpoint/videoId")?.as_str()?;
        let segs = segments(&n["subtitle"]["runs"]);
        let seg = segs.iter().find(|s| s.iter().any(|r| page_type(&r["navigationEndpoint"]) == "MUSIC_PAGE_TYPE_ARTIST")).or(segs.first()).cloned().unwrap_or_default();
        return Some(Track { title: text(&n["title"]), artist: joined(&seg), image_url: image(&n["thumbnailRenderer"], 300), youtube_id: Some(id.into()), artist_id: first_id(&seg), artists: credits(&seg), ..Default::default() });
    }
    if kind != "musicResponsiveListItemRenderer" {
        return None;
    }
    let id = n.pointer("/playlistItemData/videoId")
        .or_else(|| n.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))?.as_str()?;
    let cols = n["flexColumns"].as_array()?;
    if browse_id(&n["navigationEndpoint"]).is_some() {
        return None; // an artist, an album or a playlist
    }
    let col = |c: &Value| c["musicResponsiveListItemFlexColumnRenderer"]["text"].clone();
    let mut t = Track { title: text(&col(cols.first()?)), youtube_id: Some(id.into()), ..Default::default() };
    let (mut artist, mut album, mut loose) = (None, None, None);
    for (c, column) in cols.iter().enumerate().skip(1) {
        let said = col(column);
        for seg in segments(&said["runs"]) {
            let words = joined(&seg);
            let has = |k: &str| seg.iter().any(|r| page_type(&r["navigationEndpoint"]) == k);
            if words.is_empty() {
                continue;
            } else if has("MUSIC_PAGE_TYPE_ARTIST") || has("MUSIC_PAGE_TYPE_USER_CHANNEL") {
                if artist.is_none() {
                    t.artist_id = seg.iter().filter(|r| page_type(&r["navigationEndpoint"]) == "MUSIC_PAGE_TYPE_ARTIST").find_map(|r| browse_id(&r["navigationEndpoint"])).map(Into::into);
                    t.artists = credits(&seg);
                    artist = Some(words);
                }
            } else if has("MUSIC_PAGE_TYPE_ALBUM") {
                t.album_id = first_id(&seg);
                album = Some(words);
            } else if let Some(d) = duration(&words) {
                t.duration = d;
            } else if words.ends_with(" plays") {
                t.plays = words;
            } else if !matches!(words.as_str(), "Song" | "Video" | "Episode") && !is_count(&words) && !is_year(&words) && c == 1 {
                loose.get_or_insert(words);
            }
        }
    }
    for f in n["fixedColumns"].as_array().into_iter().flatten() {
        if let Some(d) = duration(&text(&f["musicResponsiveListItemFixedColumnRenderer"]["text"])) {
            t.duration = d;
        }
    }
    if artist.is_none() {
        t.artist_id = around.artist_id.clone();
    }
    if album.is_none() {
        t.album_id = around.album_id.clone();
    }
    t.artist = artist.or(loose).unwrap_or_else(|| around.artist.clone());
    t.album = album.unwrap_or_else(|| around.album.clone());
    t.is_explicit = Some(n["badges"].to_string().contains("MUSIC_EXPLICIT_BADGE"));
    t.image_url = image(&n["thumbnail"], 300).or_else(|| around.cover.clone());
    Some(t)
}

/// Yield's own cover for a playlist made by YouTube itself (its charts, its moods and genres).
fn own_cover(id: &str, title: &str, by: &str) -> Option<String> {
    let chart = by.contains("YouTube Charts") || id.starts_with("VLPL4fGSI1pDJn");
    let own = chart || id.starts_with("VLRDCLAK") || by.contains("YouTube Music");
    (own && !title.is_empty()).then(|| format!("{}:{id}|{title}", if chart { "chart" } else { "list" }))
}

fn tile_kind(nav: &Value) -> Option<TileKind> {
    match page_type(nav) {
        "MUSIC_PAGE_TYPE_ALBUM" => Some(TileKind::Album),
        "MUSIC_PAGE_TYPE_ARTIST" => Some(TileKind::Artist),
        "MUSIC_PAGE_TYPE_PLAYLIST" => Some(TileKind::Playlist),
        _ => None,
    }
}

/// "Artist • 206M monthly audience": what it is can be seen. ("Album" stays: it may be a single.)
fn about(sub: &str) -> String {
    let mut parts: Vec<&str> = sub.split(" • ").collect();
    if parts.len() > 1 && matches!(parts[0], "Artist" | "Playlist") {
        parts.remove(0);
    }
    parts.join(" · ")
}

fn to_tile(kind: &str, n: &Value) -> Option<Tile> {
    let nav = &n["navigationEndpoint"];
    match kind {
        "musicNavigationButtonRenderer" => {
            let to = &n["clickCommand"]["browseEndpoint"];
            Some(Tile {
                kind: TileKind::Category,
                image: Some(format!("genre:{}", text(&n["buttonText"]))),
                title: text(&n["buttonText"]),
                id: Some(to["browseId"].as_str()?.into()),
                params: to["params"].as_str().map(Into::into),
                color: n.pointer("/solid/leftStripeColor").and_then(Value::as_i64).map(|c| c as u32),
                ..Default::default()
            })
        }
        "musicTwoRowItemRenderer" => {
            let (id, title, subtitle) = (browse_id(nav)?, text(&n["title"]), text(&n["subtitle"]).replace(" • ", " · "));
            let image = own_cover(id, &title, &subtitle).or_else(|| image(&n["thumbnailRenderer"], 400));
            Some(Tile { kind: tile_kind(nav)?, image, title, subtitle, id: Some(id.into()), ..Default::default() })
        }
        "musicResponsiveListItemRenderer" => {
            let col = |i: usize| text(&n["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
            Some(Tile { kind: tile_kind(nav)?, title: col(0), subtitle: about(&col(1)), id: Some(browse_id(nav)?.into()), image: image(&n["thumbnail"], 400), ..Default::default() })
        }
        _ => None,
    }
}

/// What's inside each entry of a list ({"musicTwoRowItemRenderer": {...}}).
fn items(contents: &Value) -> Vec<(&str, &Value)> {
    contents.as_array().into_iter().flatten().filter_map(|e| e.as_object()?.iter().next().map(|(k, v)| (k.as_str(), v))).collect()
}

/// Rows of tiles, in the order they're on the page.
fn sections(v: &Value) -> Vec<Section> {
    fn walk<'a>(v: &'a Value, out: &mut Vec<(&'a str, &'a Value)>) {
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    match k.as_str() {
                        "musicCarouselShelfRenderer" | "gridRenderer" => out.push((k, v)),
                        "musicShelfRenderer" | "musicPlaylistShelfRenderer" => {}
                        _ => walk(v, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut shelves = Vec::new();
    walk(v, &mut shelves);
    let read = |(key, shelf): (&str, &Value)| {
        let h = &shelf["header"];
        let header = if h["musicCarouselShelfBasicHeaderRenderer"].is_null() { &h["gridHeaderRenderer"] } else { &h["musicCarouselShelfBasicHeaderRenderer"] };
        let more = header.pointer("/moreContentButton/buttonRenderer/navigationEndpoint/browseEndpoint").or_else(|| header.pointer("/title/runs/0/navigationEndpoint/browseEndpoint"));
        let list = if shelf["contents"].is_null() { &shelf["items"] } else { &shelf["contents"] };
        let mut s = Section {
            title: text(&header["title"]),
            wrap: key == "gridRenderer",
            more_id: more.and_then(|m| m["browseId"].as_str()).filter(|id| !id.starts_with("FEmusic_moods_and_genres_category")).map(Into::into),
            more_params: more.and_then(|m| m["params"].as_str()).map(Into::into),
            ..Default::default()
        };
        let mut songs: Vec<Song> = Vec::new();
        for (k, n) in items(list) {
            if let Some(t) = to_tile(k, n) {
                s.items.push(t);
            } else if let Some(t) = to_track(k, n, &Around::default()) {
                songs.push(Arc::new(t));
            }
        }
        // Songs play on through their row.
        s.items.extend(songs.iter().enumerate().map(|(i, t)| song_tile(t, &songs, i)));
        (!s.items.is_empty()).then_some(s)
    };
    shelves.into_iter().filter_map(read).collect()
}

pub fn song_tile(t: &Song, row: &[Song], index: usize) -> Tile {
    Tile { kind: TileKind::Track, title: t.title.clone(), subtitle: t.artist.clone(), image: t.image_url.clone(), tracks: row.to_vec(), index, ..Default::default() }
}

fn rows(list: &Value, around: &Around) -> Vec<Song> {
    items(list).into_iter().filter_map(|(k, n)| to_track(k, n, around)).map(Arc::new).collect()
}

// ---------------------------------------------------------------- search

fn search_raw(query: &str, filter: &str) -> Result<Value> {
    post("search", json!({"query": query, "params": filter}))
}

pub fn search_songs(query: &str) -> Result<Vec<Song>> {
    let v = search_raw(query, SONGS)?;
    Ok(find_all(&v, "musicResponsiveListItemRenderer").into_iter().filter_map(|n| to_track("musicResponsiveListItemRenderer", n, &Around::default())).take(30).map(Arc::new).collect())
}

/// Official music videos: what they're called, by whom, and how long.
pub fn search_official(query: &str) -> Result<Vec<crate::yt::Candidate>> {
    let v = search_raw(query, VIDEOS)?;
    Ok(find_all(&v, "musicResponsiveListItemRenderer").into_iter().filter_map(|n| {
        find(n, "musicVideoType").filter(|k| *k == "MUSIC_VIDEO_TYPE_OMV")?;
        let column = |i: usize| &n["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"];
        let about: Vec<String> = segments(column(1)).iter().map(|s| joined(s)).collect();
        Some(crate::yt::Candidate {
            id: n["playlistItemData"]["videoId"].as_str()?.into(),
            title: column(0)[0]["text"].as_str()?.into(),
            artists: about.first().cloned().unwrap_or_default(),
            duration: about.last().and_then(|d| duration(d)).unwrap_or(0.0),
            explicit: None,
            music: false,
            image: None,
        })
    }).take(12).collect())
}

fn ask_tiles(query: &str, filter: &str, kind: TileKind, max: usize) -> Result<Vec<Tile>> {
    let v = search_raw(query, filter)?;
    let mut seen = HashSet::new();
    Ok(find_all(&v, "musicResponsiveListItemRenderer").into_iter().filter_map(|n| to_tile("musicResponsiveListItemRenderer", n))
        .filter(|t| t.kind == kind && seen.insert(t.id.clone())).take(max).collect())
}

/// A bit of everything with one question: the artists, albums and playlists that fit best, the best one of all first among its
/// kind. (Each kind on its own, with more of it, is a question of its own, and playlists are two.)
pub fn search_all(query: &str) -> Result<Vec<Tile>> {
    Ok(read_all(&post("search", json!({"query": query}))?))
}

fn read_all(v: &Value) -> Vec<Tile> {
    // (That one stands on a card.)
    let card = find(v, "musicCardShelfRenderer").and_then(|c| {
        let nav = &c["title"]["runs"][0]["navigationEndpoint"];
        Some(Tile { kind: tile_kind(nav)?, title: text(&c["title"]), subtitle: about(&text(&c["subtitle"])), id: Some(browse_id(nav)?.into()), image: image(&c["thumbnail"], 400), ..Default::default() })
    });
    let mut seen = HashSet::new();
    let list = find_all(v, "musicResponsiveListItemRenderer").into_iter().filter_map(|n| to_tile("musicResponsiveListItemRenderer", n));
    let all: Vec<Tile> = card.into_iter().chain(list).filter(|t| seen.insert(t.id.clone())).collect();
    [(TileKind::Artist, 6), (TileKind::Album, 12), (TileKind::Playlist, 12)].into_iter().flat_map(|(k, most)| all.iter().filter(move |t| t.kind == k).take(most).cloned().collect::<Vec<_>>()).collect()
}

pub fn search_artists(query: &str) -> Result<Vec<Tile>> {
    ask_tiles(query, ARTISTS, TileKind::Artist, 12)
}

pub fn search_albums(query: &str) -> Result<Vec<Tile>> {
    ask_tiles(query, ALBUMS, TileKind::Album, 16)
}

pub fn search_playlists(query: &str) -> Result<Vec<Tile>> {
    let (own, made) = (ask_tiles(query, FEATURED, TileKind::Playlist, 10), ask_tiles(query, COMMUNITY, TileKind::Playlist, 16));
    // (One of them is enough to show something.)
    let (mut found, made) = match (own, made) {
        (Err(e), Err(_)) => return Err(e),
        (own, made) => (own.unwrap_or_default(), made.unwrap_or_default()),
    };
    for t in made {
        if !found.iter().any(|f| f.id == t.id) {
            found.push(t);
        }
    }
    Ok(found)
}

/// Playlists made by listeners.
pub fn community(query: &str) -> Vec<Tile> {
    ask_tiles(query, COMMUNITY, TileKind::Playlist, 16).unwrap_or_default()
}

/// The artist with this name.
pub fn find_artist(name: &str) -> Option<Tile> {
    the_artist(name).ok()?
}

/// The same, for their page: when nothing answers, that's said, and not that there's no such artist.
pub fn the_artist(name: &str) -> Result<Option<Tile>> {
    let found = ask_tiles(name, ARTISTS, TileKind::Artist, 12)?;
    Ok(found.iter().find(|a| squash(&a.title) == squash(name)).or(found.first()).cloned())
}

/// An album title without edition tags: "(Deluxe Edition)", "[Explicit]", " - Remastered".
fn album_base(title: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0);
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    squash(out.split(" - ").next().unwrap_or(""))
}

/// The album with this title by this artist. Never one that only contains the name: "Yeezus 2" isn't "Yeezus".
pub fn find_album(album: &str, artist: &str) -> Result<Option<Tile>> {
    let found = search_albums(&format!("{artist} {album}"))?;
    let who = squash(artist);
    let by = |t: &&Tile| who.is_empty() || squash(&t.subtitle).contains(&who);
    let base = album_base(album);
    Ok(found.iter().filter(by).find(|t| squash(&t.title) == squash(album)).or_else(|| found.iter().filter(by).find(|t| !base.is_empty() && album_base(&t.title) == base)).cloned())
}

// ---------------------------------------------------------------- pages
fn numbers(listeners: &str, subscribers: &str, v: &Value) -> Vec<(String, String)> {
    let about = find(v, "musicDescriptionShelfRenderer").map(|d| text(&d["subheader"])).unwrap_or_default();
    let views = about.split(' ').next().unwrap_or("").to_string();
    [(listeners.to_string(), "monthly listeners"), (subscribers.to_string(), "subscribers"), (views, "views")].into_iter().filter(|n| !n.0.is_empty()).map(|n| (n.0, n.1.into())).collect()
}

/// The rows of an artist's page, and nothing else.
pub fn releases(channel: &str) -> Result<Vec<Section>> {
    Ok(sections(&browse_raw(channel, None)?))
}

pub fn artist(channel: &str) -> Result<Page> {
    let mut page = artist_alone(channel)?;
    let shown: HashSet<_> = page.sections.iter().flat_map(|s| &s.items).filter_map(|t| t.id.clone()).collect();
    // (That's a search, so only when there haven't been many.)
    let made = if crate::yt::YT.may_look_aside() { community(&page.title) } else { vec![] };
    let made: Vec<Tile> = made.into_iter().filter(|t| t.id.as_ref().is_some_and(|i| !shown.contains(i))).collect();
    if !made.is_empty() {
        page.sections.push(Section { title: "Community playlists".into(), subtitle: "Made by listeners".into(), items: made, ..Default::default() });
    }
    Ok(page)
}

/// What's on their own page, without the playlists other people made with them.
pub fn artist_alone(channel: &str) -> Result<Page> {
    let v = browse_raw(channel, None)?;
    let h = &v["header"];
    let header = if h["musicImmersiveHeaderRenderer"].is_null() { &h["musicVisualHeaderRenderer"] } else { &h["musicImmersiveHeaderRenderer"] };
    let audience = text(&header["monthlyListenerCount"]);
    let listeners = audience.split(' ').next().unwrap_or("").to_string();
    let subscribers = text(&header["subscriptionButton"]["subscribeButtonRenderer"]["subscriberCountText"]);
    let watch = header.pointer("/startRadioButton/buttonRenderer/navigationEndpoint/watchEndpoint");
    let mut page = Page {
        title: text(&header["title"]),
        subtitle: if !listeners.is_empty() { format!("{listeners} monthly listeners") } else if !subscribers.is_empty() { format!("{subscribers} subscribers") } else { "Artist".into() },
        bio: text(&header["description"]).split("From Wikipedia (").next().unwrap_or("").trim().into(),
        bio_from_wikipedia: text(&header["description"]).contains("From Wikipedia"),
        numbers: numbers(&listeners, &subscribers, &v),
        image: image(&v["microformat"], 544).or_else(|| image(&header["thumbnail"], 544)),
        banner: wide(&header["thumbnail"]),
        is_artist: true,
        radio: watch.map(|w| (w["videoId"].as_str().map(Into::into), w["playlistId"].as_str().map(Into::into))),
        collection: Some(Collection { id: channel.into(), ..Default::default() }),
        ..Default::default()
    };
    if let Some(shelf) = find(&v, "musicShelfRenderer") {
        page.songs_title = text(&shelf["title"]);
        page.all_songs_id = shelf.pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId").or_else(|| shelf.pointer("/bottomEndpoint/browseEndpoint/browseId")).and_then(Value::as_str).map(Into::into);
        page.songs = rows(&shelf["contents"], &Around { artist: page.title.clone(), artist_id: Some(channel.into()), ..Default::default() });
    }
    page.sections = sections(&v);
    Ok(page)
}

fn page_header(v: &Value) -> &Value {
    find(v, "musicResponsiveHeaderRenderer").or_else(|| find(v, "musicDetailHeaderRenderer")).unwrap_or(&Value::Null)
}

fn header_words(header: &Value) -> String {
    let d = text(&header["description"]["musicDescriptionShelfRenderer"]["description"]);
    let d = if d.is_empty() { text(&header["description"]) } else { d };
    if d.chars().count() > 400 { format!("{}…", d.chars().take(400).collect::<String>().trim_end()) } else { d }
}

pub fn album(id: &str) -> Result<Page> {
    let v = browse_raw(id, None)?;
    let header = page_header(&v);
    let by = text(&header["straplineTextOne"]);
    let artist_id = header["straplineTextOne"]["runs"].as_array().into_iter().flatten().find_map(|r| browse_id(&r["navigationEndpoint"])).map(str::to_string);
    let title = text(&header["title"]);
    let kind_and_year = text(&header["subtitle"]);
    let cover = image(&header["thumbnail"], 544);
    let around = Around { artist: by.clone(), artist_id, album: title.clone(), album_id: Some(id.into()), cover: image(&header["thumbnail"], 300) };
    let songs = find(&v, "musicShelfRenderer").map(|s| rows(&s["contents"], &around)).unwrap_or_default();
    if title.is_empty() && songs.is_empty() {
        return net::other("YouTube Music doesn't have that album");
    }
    Ok(Page {
        subtitle: by.clone(),
        year: kind_and_year.split(" • ").find(|s| is_year(s.trim())).unwrap_or("").trim().into(),
        description: header_words(header),
        collection: Some(Collection { id: id.into(), name: title.clone(), owner: by, image_url: cover.clone(), kind: Kind::MusicAlbum, added: None }),
        sections: sections(&v),
        image: cover,
        title,
        songs,
        ..Default::default()
    })
}

/// A playlist, all of its songs (up to `max`).
pub fn playlist(id: &str, max: usize) -> Result<Page> {
    let id = if id.starts_with("VL") { id.to_string() } else { format!("VL{id}") };
    let v = browse_raw(&id, None)?;
    let header = page_header(&v);
    let mut owner = text(&header["straplineTextOne"]);
    if owner.is_empty() {
        owner = text(&header["subtitle"]).split(" • ").nth(1).unwrap_or("YouTube Music").into();
    }
    let title = text(&header["title"]);
    let shelf = find(&v, "musicPlaylistShelfRenderer").or_else(|| find(&v, "musicShelfRenderer")).unwrap_or(&Value::Null);
    let next = |list: &Value| list.as_array()?.last()?.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")?.as_str().map(str::to_string);
    let mut songs = rows(&shelf["contents"], &Around::default());
    let mut token = next(&shelf["contents"]).or_else(|| shelf.pointer("/continuations/0/nextContinuationData/continuation")?.as_str().map(Into::into));
    while let Some(t) = token.take().filter(|_| songs.len() < max) {
        let more = post("browse", json!({"continuation": t}))?;
        let list = more.pointer("/onResponseReceivedActions/0/appendContinuationItemsAction/continuationItems").or_else(|| more.pointer("/continuationContents/musicPlaylistShelfContinuation/contents")).unwrap_or(&Value::Null);
        let found = rows(list, &Around::default());
        if found.is_empty() {
            break;
        }
        songs.extend(found);
        token = next(list).or_else(|| more.pointer("/continuationContents/musicPlaylistShelfContinuation/continuations/0/nextContinuationData/continuation")?.as_str().map(Into::into));
    }
    if title.is_empty() && songs.is_empty() {
        return net::other("that playlist is empty or private");
    }
    let cover = image(&header["thumbnail"], 544);
    Ok(Page {
        subtitle: owner.clone(),
        description: header_words(header),
        collection: Some(Collection { id, name: title.clone(), owner, image_url: cover.clone(), kind: Kind::MusicPlaylist, added: None }),
        image: cover,
        title,
        songs,
        ..Default::default()
    })
}

/// Any page made of rows (a mood, new releases, all of an artist's albums).
pub fn browse(id: &str, params: Option<&str>) -> Result<Page> {
    let v = browse_raw(id, params)?;
    Ok(Page { title: find(&v, "musicHeaderRenderer").map(|h| text(&h["title"])).unwrap_or_default(), sections: sections(&v), ..Default::default() })
}

pub fn moods() -> Result<Vec<Tile>> {
    let mut seen = HashSet::new();
    Ok(browse("FEmusic_moods_and_genres", None)?.sections.into_iter().flat_map(|s| s.items).filter(|t| t.kind == TileKind::Category && seen.insert(t.title.clone())).collect())
}

/// The forty artists played most in a country right now, the first one the most.
pub fn top_artists(country: &str) -> Result<Vec<Tile>> {
    let v = post("browse", json!({"browseId": "FEmusic_charts", "formData": {"selectedValues": [country.to_uppercase()]}}))?;
    let mut seen = HashSet::new();
    Ok(sections(&v).into_iter().flat_map(|s| s.items).filter(|t| t.kind == TileKind::Artist && seen.insert(t.id.clone())).collect())
}

/// Songs like this one (or an artist's mix), as YouTube Music's own "Up next" builds it.
pub fn radio(video: Option<&str>, list: Option<&str>, max: usize) -> Result<Vec<Song>> {
    let mut body = json!({"playlistId": list.map_or_else(|| format!("RDAMVM{}", video.unwrap_or("")), Into::into), "params": "wAEB"});
    if let Some(v) = video {
        body["videoId"] = v.into();
    }
    let mut v = post("next", body)?;
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for _ in 0..3 {
        for n in find_all(&v, "playlistPanelVideoRenderer") {
            if let Some(t) = panel_track(n) {
                if seen.insert(t.youtube_id.clone()) {
                    out.push(Arc::new(t));
                }
            }
        }
        let token = find(&v, "nextRadioContinuationData").or_else(|| find(&v, "nextContinuationData")).and_then(|c| c["continuation"].as_str()).map(str::to_string);
        let Some(token) = token.filter(|_| out.len() < max) else { break };
        v = post("next", json!({"continuation": token}))?;
    }
    out.truncate(max);
    Ok(out)
}

fn panel_track(n: &Value) -> Option<Track> {
    let mut t = Track { title: text(&n["title"]), youtube_id: Some(n["videoId"].as_str()?.into()), duration: duration(&text(&n["lengthText"])).unwrap_or(0.0), image_url: image(n, 300), ..Default::default() };
    for seg in segments(&n["longBylineText"]["runs"]) {
        let kind = seg.iter().map(|r| page_type(&r["navigationEndpoint"])).find(|k| !k.is_empty()).unwrap_or("");
        let words = joined(&seg);
        if kind == "MUSIC_PAGE_TYPE_ALBUM" {
            t.album_id = first_id(&seg);
            t.album = words;
        } else if t.artist.is_empty() && (kind == "MUSIC_PAGE_TYPE_ARTIST" || kind.is_empty() && !is_year(&words) && !is_count(&words)) {
            t.artist_id = first_id(&seg);
            t.artist = words;
        }
    }
    if t.artist.is_empty() {
        t.artist = text(&n["shortBylineText"]);
    }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bit of everything: the best match stands on a card of its own, and what isn't an artist, an album or a playlist stays out.
    #[test]
    fn one_search_finds_everything() {
        let nav = |id: &str, kind: &str| json!({"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": format!("MUSIC_PAGE_TYPE_{kind}")}}}});
        let row = |title: &str, about: &str, id: &str, kind: &str| {
            let col = |t: &str| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": t}]}}});
            json!({"musicResponsiveListItemRenderer": {"flexColumns": [col(title), col(about)], "navigationEndpoint": nav(id, kind)}})
        };
        let v = json!({"contents": {"sectionListRenderer": {"contents": [
            {"musicCardShelfRenderer": {
                "title": {"runs": [{"text": "Paper Lanterns", "navigationEndpoint": nav("UCone", "ARTIST")}]},
                "subtitle": {"runs": [{"text": "Artist"}, {"text": " • "}, {"text": "2M monthly audience"}]},
                "contents": [{"musicResponsiveListItemRenderer": {"flexColumns": [], "playlistItemData": {"videoId": "abc"}}}]
            }},
            {"musicShelfRenderer": {"contents": [
                row("Night Ferry", "Album • Paper Lanterns • 2024", "MPREb_1", "ALBUM"),
                row("Lantern songs", "Playlist • Somebody • 71 views", "VLPL1", "PLAYLIST"),
                row("Paper Lanterns", "Artist • 2M monthly audience", "UCone", "ARTIST"),
                row("Slow Harbor", "Artist • 9K subscribers", "UCtwo", "ARTIST"),
                row("Somebody", "Profile • @somebody", "UCthree", "USER_CHANNEL"),
                row("Lantern talk", "Podcast • Somebody", "MPSP1", "PODCAST_SHOW_DETAIL_PAGE"),
            ]}}
        ]}}});
        let all: Vec<(TileKind, String, String)> = read_all(&v).into_iter().map(|t| (t.kind, t.title, t.subtitle)).collect();
        assert_eq!(all, [
            (TileKind::Artist, "Paper Lanterns".to_string(), "2M monthly audience".to_string()), (TileKind::Artist, "Slow Harbor".into(), "9K subscribers".into()),
            (TileKind::Album, "Night Ferry".into(), "Album · Paper Lanterns · 2024".into()), (TileKind::Playlist, "Lantern songs".into(), "Somebody · 71 views".into()),
        ]);
    }

    /// An answer that was kept in a file (YIELD_SAMPLE).
    #[test]
    #[ignore]
    fn a_real_answer() {
        let v: Value = serde_json::from_slice(&std::fs::read(std::env::var("YIELD_SAMPLE").unwrap()).unwrap()).unwrap();
        for t in read_all(&v) {
            println!("{:?} | {} | {} | {:?} | {}", t.kind, t.title, t.subtitle, t.id, t.image.is_some());
        }
    }
}
