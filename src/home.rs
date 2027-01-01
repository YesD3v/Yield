// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Home, built from what you play with public pages only.
//!
//! Taste: each artist gets a score from your plays (a full listen counts, a quick skip counts against), likes and
//! library, with older plays fading out. Neighbourhood: short random walks with restarts from your top artists over
//! "Fans also like" (Pixie, Eksombatchai et al., WWW 2018); an artist reached from several of yours counts more.
//! Songs: each artist's most popular ones, weighted by how close the artist is. The walks are seeded by the date, so
//! it changes once a day.
//!
//! Artists come from Spotify's public pages where a song has its id, and from YouTube Music's where it doesn't, or where Spotify
//! can't be reached.

use crate::covers::{self, Picture};
use crate::lang::{t, tf};
use crate::model::*;
use crate::net::{self, Error, Result};
use crate::{habits, images, links, store, taste, ytm};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    /// The day it was made, counted from 1970.
    pub day: i64,
    pub sections: Shared<Vec<Section>>,
    /// This year's releases by artists close to yours, for Explore.
    pub fresh: Vec<Tile>,
    /// The artists closest to yours that you don't play yet.
    pub similar: Vec<String>,
}

impl Home {
    pub fn is_today(&self) -> bool {
        self.day == store::now_secs() / 86_400
    }

    /// Every mix's songs: what "My Mix" plays.
    pub fn my_mix(&self) -> Vec<Song> {
        let mut seen = HashSet::new();
        self.sections.iter().flat_map(|s| &s.items).filter(|i| i.kind == TileKind::Mix).flat_map(|i| &i.tracks).filter(|s| seen.insert(s.key())).cloned().collect()
    }
}

/// Home's rows, for Settings: (the name it's hidden by, the name, what's in it).
pub const ROWS: [(&str, &str, &str); 8] = [
    ("Your Mixes", "Your Mixes", "Discover Mix and your Daily Mixes"),
    ("Songs you might like", "Songs you might like", "New songs, one by one"),
    ("More mixes for you", "More mixes for you", "On Repeat, Rewind and a mix for each of your top artists"),
    ("New from artists you follow", "New from artists you follow", "Their albums and singles, as they come out"),
    ("New releases for you", "New releases for you", "From artists you listen to"),
    ("Your top artists", "Your top artists", "Who you play most"),
    ("Artists you might like", "Artists you might like", "Who fans of your favourites listen to"),
    ("Recently played", "Recently played", "Your last songs"),
];

/// How it picks (Settings, Recommendations). As it comes, everything is in the middle.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Taste {
    pub fresh: f64,
    pub depth: f64,
    pub reach: String,
    pub repeats: String,
    pub pace: String,
    pub explicit: bool,
    /// Songs made with AI: kept out of what's picked and found, marked in the library, and the ones of artists on a list as well.
    pub ai_hide: bool,
    pub ai_tag: bool,
    pub ai_list: bool,
    pub mix_length: usize,
    pub use_plays: bool,
    pub use_skips: bool,
    pub use_liked: bool,
    pub use_playlists: bool,
    /// Types of music to play more or less of: "more" or "less". (None at all is a thing turned down, see taste.rs.)
    pub styles: std::collections::BTreeMap<String, String>,
    /// Songs and artists that were skipped too often and got another chance, and when (see habits.rs).
    pub again: std::collections::BTreeMap<String, String>,
    pub hidden_rows: Vec<String>,
    pub new_picks: String,
    pub charts: String,
    pub keep_playing: bool,
    pub fresh_shuffle: bool,
    pub smart_shuffle: bool,
    pub smart_every: usize,
}

impl Default for Taste {
    fn default() -> Self {
        let n = || "normal".to_string();
        Taste {
            fresh: 50.0,
            depth: 50.0,
            reach: n(),
            repeats: n(),
            pace: n(),
            explicit: true,
            ai_hide: true,
            ai_tag: true,
            ai_list: false,
            mix_length: 30,
            use_plays: true,
            use_skips: true,
            use_liked: true,
            use_playlists: true,
            styles: Default::default(),
            again: Default::default(),
            hidden_rows: vec![],
            new_picks: "daily".into(),
            charts: String::new(),
            keep_playing: true,
            fresh_shuffle: true,
            smart_shuffle: true,
            smart_every: 2,
        }
    }
}

impl Taste {
    /// The part of a mix that's new to you: 40% as it comes.
    fn share(&self) -> f64 {
        if self.fresh <= 50.0 { self.fresh / 50.0 * 0.4 } else { 0.4 + (self.fresh - 50.0) / 50.0 * 0.6 }
    }
    fn by(&self, what: &str, low: f64, high: f64, usual: f64) -> f64 {
        match what {
            "close" | "slow" | "little" => low,
            "far" | "quick" | "lots" => high,
            _ => usual,
        }
    }
    fn per_new_artist(&self) -> usize {
        self.by(&self.repeats, 1.0, 5.0, 2.0) as usize
    }
    fn per_artist(&self, size: usize) -> usize {
        if self.repeats == "little" { (size / 8).max(2) } else { usize::MAX }
    }
    /// How much a song counts for its place in an artist's most played ones (0 is the top one).
    fn popularity(&self, rank: usize) -> f64 {
        let bend = if self.depth <= 50.0 { 1.0 + (50.0 - self.depth) / 50.0 * 1.3 } else { 1.0 - (self.depth - 50.0) / 50.0 * 1.7 };
        (1.0 / (1.0 + 0.35 * rank as f64)).powf(bend)
    }
    fn fame(&self, listeners: i64) -> f64 {
        if self.depth == 50.0 || listeners <= 0 { 1.0 } else { (listeners as f64 / 2e6).powf((50.0 - self.depth) / 50.0 * 0.35).clamp(0.15, 6.0) }
    }
    pub fn allows(&self, s: &Track) -> bool {
        (self.explicit || s.is_explicit != Some(true)) && !taste::rules().song(s) && !crate::ai::hides(s) && !(self.use_skips && habits::now().out(s))
    }
    /// More, less or as usual of an artist, by the type of music they make; 0 if that or the artist was turned down.
    fn weight(&self, artist: &str) -> f64 {
        if taste::rules().artist(artist) {
            return 0.0;
        }
        let skipped = if self.use_skips { habits::now().artist(artist) } else { 1.0 };
        skipped * match taste::style_of(artist).and_then(|s| self.styles.get(s)).map(String::as_str) {
            Some("more") => 3.0,
            Some("less") => 0.3,
            _ => 1.0,
        }
    }
    /// Only then do the artists' types of music have to be known.
    fn by_style(&self) -> bool {
        !self.styles.is_empty() || taste::rules().has_styles()
    }
}

// ---------------------------------------------------------------- artists, from public pages

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ArtistRef {
    id: String,
    name: String,
    image_url: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Release {
    id: String,
    name: String,
    r#type: String,
    year: i64,
    image_url: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct TopTrack {
    id: String,
    title: String,
    artist: String,
    album: String,
    duration_ms: i64,
    explicit: bool,
    image_url: Option<String>,
    /// The song as YouTube Music has it. Then there's no `id`: that's Spotify's.
    #[serde(skip_serializing_if = "Option::is_none")]
    own: Option<Track>,
}

impl TopTrack {
    fn key(&self) -> String {
        self.own.as_ref().map_or_else(|| format!("sp:{}", self.id), Track::key)
    }
    fn song(&self) -> Song {
        if let Some(t) = &self.own {
            return Arc::new(t.clone());
        }
        Arc::new(Track {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            duration: self.duration_ms as f64 / 1000.0,
            spotify_id: Some(self.id.clone()),
            is_explicit: Some(self.explicit),
            image_url: self.image_url.clone(),
            ..Default::default()
        })
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ArtistPage {
    id: String,
    name: String,
    image_url: Option<String>,
    monthly_listeners: i64,
    top_tracks: Vec<TopTrack>,
    related: Vec<ArtistRef>,
    releases: Vec<Release>,
    fetched_utc: String,
}

impl ArtistPage {
    fn is_like(&self, other: &ArtistPage) -> bool {
        self.related.iter().any(|r| r.id == other.id)
    }
}

/// An artist's or album's id as YouTube Music has them. (Spotify's have neither.)
fn is_music(id: &str) -> bool {
    id.starts_with("UC") || id.starts_with("MPRE")
}

/// Several MB, needed for a few seconds a day: read when Home is built, and let go of right after.
struct Artists {
    pages: Mutex<HashMap<String, Arc<ArtistPage>>>,
    /// Who's on a song of Spotify's, by its id; and an artist on YouTube Music, by "by:" and their name.
    credits: Mutex<HashMap<String, Vec<ArtistRef>>>,
    /// Pages fetched before this are asked for again.
    fresh: String,
    /// How often in a row Spotify didn't answer. It can't be reached from everywhere: then it isn't waited for again and again.
    silent: AtomicUsize,
}

/// Does this for each of them, four at a time.
fn each<T: Sync, R: Send>(all: &[T], what: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..all.len().min(4) {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(x) = all.get(n) else { break };
                    let r = what(x);
                    done.lock().unwrap().push((n, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

fn iso_days_ago(days: i64) -> String {
    let (y, m, d) = store::civil(store::now_secs() / 86_400 - days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn picture(sources: &Value) -> Option<String> {
    let mut all: Vec<(i64, &str)> = sources.as_array()?.iter().filter_map(|s| Some((s["width"].as_i64().unwrap_or(0), s["url"].as_str()?))).collect();
    all.sort();
    all.iter().find(|s| (250..=400).contains(&s.0)).or(all.last()).map(|s| s.1.into())
}

fn id_of(uri: &Value) -> Option<String> {
    uri.as_str()?.rsplit(':').next().map(Into::into)
}

fn words(v: &Value) -> String {
    v.as_str().unwrap_or("").into()
}

fn base64(s: &str) -> Vec<u8> {
    let (mut out, mut bits, mut n) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}

impl Artists {
    fn load() -> Artists {
        Artists { pages: Mutex::new(store::load_large("spotify-artists.json")), credits: Mutex::new(store::load("spotify-track-artists.json")), fresh: iso_days_ago(4), silent: AtomicUsize::new(0) }
    }

    fn save(&self) {
        let old = iso_days_ago(30);
        self.pages.lock().unwrap().retain(|_, p| p.fetched_utc >= old);
        store::save("spotify-artists.json", &*self.pages.lock().unwrap());
        store::save("spotify-track-artists.json", &*self.credits.lock().unwrap());
    }

    fn cached(&self, id: &str) -> Option<Arc<ArtistPage>> {
        self.pages.lock().unwrap().get(id).cloned()
    }

    /// Gets these. Ones that can't be had stay as they were. `yours`: with more of their songs than an artist's page has.
    fn get(&self, ids: &[String], yours: bool) {
        let want: Vec<&String> = ids.iter().filter(|i| self.cached(i).is_none_or(|p| p.fetched_utc < self.fresh)).collect();
        each(&want, |id| match if is_music(id) { from_music(id, yours) } else { self.spotify(|| from_spotify(id)) } {
            Ok(p) => { self.pages.lock().unwrap().insert(id.to_string(), Arc::new(p)); }
            Err(e) => store::log(&format!("home: artist {id}: {e}")),
        });
    }

    /// Asks Spotify, unless it stayed silent three times by now.
    fn spotify<T>(&self, ask: impl FnOnce() -> Result<T>) -> Result<T> {
        if self.silent.load(Ordering::Relaxed) >= 3 {
            return Err(Error::Down("Spotify doesn't answer".into()));
        }
        let r = ask();
        match &r {
            Err(Error::Down(_) | Error::Status(_)) => { self.silent.fetch_add(1, Ordering::Relaxed); }
            _ => self.silent.store(0, Ordering::Relaxed),
        }
        r
    }

    /// Who's on this song of Spotify's.
    fn credits(&self, song: &str) -> Result<Vec<ArtistRef>> {
        if let Some(c) = self.credits.lock().unwrap().get(song) {
            return Ok(c.clone());
        }
        let e = self.spotify(|| links::embed("track", song))?;
        let found: Vec<ArtistRef> = e["artists"].as_array().into_iter().flatten().filter_map(|a| Some(ArtistRef { id: id_of(&a["uri"])?, name: a["name"].as_str()?.into(), image_url: None })).collect();
        self.credits.lock().unwrap().insert(song.into(), found.clone());
        Ok(found)
    }

    /// The artist of this very name on YouTube Music.
    fn named(&self, name: &str) -> Result<Option<ArtistRef>> {
        let key = format!("by:{name}");
        if let Some(c) = self.credits.lock().unwrap().get(&key) {
            return Ok(c.first().cloned());
        }
        let same = |t: &Tile| !squash(name).is_empty() && squash(&t.title) == squash(name);
        let found = ytm::the_artist(name)?.filter(same).and_then(|t| Some(ArtistRef { id: t.id?, name: t.title, image_url: t.image }));
        if let Some(a) = &found {
            self.credits.lock().unwrap().insert(key, vec![a.clone()]);
        }
        Ok(found)
    }

    /// Where an artist you play is: on Spotify by one of your songs, on YouTube Music by a song that says so, or by their name.
    fn find(&self, name: &str, at: Option<&Whereabouts>, spotify: bool) -> Result<Option<ArtistRef>> {
        if let Some((_, song)) = at.and_then(|w| w.song.as_ref()).filter(|_| spotify) {
            if let Some(a) = self.credits(song).unwrap_or_default().into_iter().find(|a| a.name.to_lowercase() == name) {
                return Ok(Some(a));
            }
        }
        match at.and_then(|w| w.id.as_ref()) {
            Some(id) => Ok(Some(ArtistRef { id: id.clone(), name: name.into(), image_url: None })),
            None => self.named(name),
        }
    }

    /// The first twelve of these whose pages can be had. Err if there are none because nothing answered.
    fn yours(&self, top: &[String], at: &HashMap<String, Whereabouts>) -> Result<Vec<ArtistRef>> {
        let unheard = AtomicBool::new(false);
        // (Where Spotify's pages can't be had, everybody is looked for on YouTube Music.)
        for spotify in [true, false] {
            let mut seeds: Vec<ArtistRef> = Vec::new();
            for some in top.chunks(12).take(2).take_while(|_| seeds.len() < 12).collect::<Vec<_>>() {
                let found = each(some, |name| self.find(name, at.get(name), spotify).unwrap_or_else(|e| {
                    store::log(&format!("home: {name}: {e}"));
                    unheard.store(true, Ordering::Relaxed);
                    None
                }));
                for a in found.into_iter().flatten() {
                    if seeds.iter().all(|s| s.id != a.id) {
                        seeds.push(a);
                    }
                }
            }
            seeds.truncate(12);
            self.get(&seeds.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), true);
            let known = seeds.len();
            seeds.retain(|s| self.cached(&s.id).is_some());
            if !seeds.is_empty() {
                return Ok(seeds);
            }
            if known > 0 {
                unheard.store(true, Ordering::Relaxed);
            }
        }
        if unheard.into_inner() { Err(Error::Down("no artist's page answered".into())) } else { Ok(vec![]) }
    }
}

/// "63.5M" as a number.
fn count(s: &str) -> i64 {
    let by = match s.chars().last() { Some('K') => 1e3, Some('M') => 1e6, Some('B') => 1e9, _ => 1.0 };
    (s.trim_end_matches(['K', 'M', 'B']).replace(',', "").parse::<f64>().unwrap_or(0.0) * by) as i64
}

fn from_music(id: &str, yours: bool) -> Result<ArtistPage> {
    let p = ytm::artist_alone(id)?;
    // (Their page has five songs, and the list behind it all of them.)
    let mut songs = p.all_songs_id.as_ref().filter(|_| yours).and_then(|l| ytm::playlist(l, 20).ok()).map(|l| l.songs).unwrap_or_default();
    if songs.len() < p.songs.len() {
        songs = p.songs.clone();
    }
    let all = |kind: TileKind| p.sections.iter().filter(move |s| s.items.iter().all(|i| i.kind == kind)).flat_map(|s| s.items.iter().map(move |i| (&s.title, i)));
    Ok(ArtistPage {
        id: id.into(),
        name: p.title.clone(),
        image_url: p.image.clone(),
        monthly_listeners: p.numbers.iter().find(|n| n.1 == "monthly listeners").map_or(0, |n| count(&n.0)),
        top_tracks: songs.into_iter().take(20).map(|s| TopTrack { title: s.title.clone(), artist: s.artist.clone(), own: Some((*s).clone()), ..Default::default() }).collect(),
        related: all(TileKind::Artist).filter_map(|(_, i)| Some(ArtistRef { id: i.id.clone()?, name: i.title.clone(), image_url: i.image.clone() })).collect(),
        // "Album · 2026", "Single · 2026", or the year alone under the row's name.
        releases: all(TileKind::Album).filter_map(|(row, i)| {
            let year = i.subtitle.split(" · ").find_map(|w| w.trim().parse::<i64>().ok())?;
            let kind = if i.subtitle.contains("EP") { "EP" } else if i.subtitle.contains("Single") || row.contains("Single") && !i.subtitle.contains("Album") { "SINGLE" } else { "ALBUM" };
            Some(Release { id: i.id.clone()?, name: i.title.clone(), r#type: kind.into(), year, image_url: i.image.clone() })
        }).collect(),
        fetched_utc: store::now_iso(),
    })
}

fn from_spotify(id: &str) -> Result<ArtistPage> {
    let html = net::get_text(&format!("https://open.spotify.com/artist/{id}"), &[("Accept-Language", "en")])?;
    let raw = html.split("id=\"initialState\"").nth(1).and_then(|r| r.split_once('>')).and_then(|r| r.1.split("</script>").next()).unwrap_or("").trim();
    let json: Value = if raw.starts_with('{') { serde_json::from_str(raw) } else { serde_json::from_slice(&base64(raw)) }.map_err(|_| Error::Other("Spotify's artist page changed".into()))?;
    let a = &json["entities"]["items"][format!("spotify:artist:{id}")];
    if a.is_null() {
        return net::other("no artist on that page");
    }
    let list = |v: &Value| v["items"].as_array().cloned().unwrap_or_default();
    let d = &a["discography"];
    let popular: Vec<TopTrack> = list(&d["topTracks"]).iter().map(|i| &i["track"]).filter_map(|t| {
        Some(TopTrack {
            id: id_of(&t["uri"])?,
            title: words(&t["name"]),
            artist: list(&t["artists"]).iter().filter_map(|x| x["profile"]["name"].as_str()).collect::<Vec<_>>().join(", "),
            album: words(&t["albumOfTrack"]["name"]),
            duration_ms: 0,
            explicit: t["contentRating"]["label"] == "EXPLICIT",
            image_url: picture(&t["albumOfTrack"]["coverArt"]["sources"]),
            own: None,
        })
    }).collect();
    let first = |v: &Value| list(v).iter().map(|x| x["releases"]["items"][0].clone()).collect::<Vec<_>>();
    let nodes = std::iter::once(d["latest"].clone()).chain(list(&d["popularReleasesAlbums"])).chain(first(&d["albums"])).chain(first(&d["singles"]));
    let mut seen = HashSet::new();
    let releases = nodes.filter_map(|r| {
        let id = id_of(&r["uri"])?;
        seen.insert(id.clone()).then(|| Release { id, name: words(&r["name"]), r#type: words(&r["type"]), year: r["date"]["year"].as_i64().unwrap_or(0), image_url: picture(&r["coverArt"]["sources"]) })
    }).collect();
    // The widget has the top ten (the page only five) and their lengths; the page has their covers.
    let mut top = popular.clone();
    if let Some(all) = links::embed("artist", id).ok().as_ref().and_then(|e| e["trackList"].as_array()).filter(|l| !l.is_empty()) {
        top = all.iter().filter_map(|t| {
            let id = id_of(&t["uri"])?;
            let p = popular.iter().find(|p| p.id == id).cloned().unwrap_or_default();
            Some(TopTrack {
                title: t["title"].as_str().map_or(p.title, Into::into),
                artist: t["subtitle"].as_str().map_or(p.artist, |s| s.replace('\u{a0}', " ")),
                duration_ms: t["duration"].as_i64().unwrap_or(0),
                explicit: t["isExplicit"].as_bool().unwrap_or(p.explicit),
                album: p.album,
                image_url: p.image_url,
                own: None,
                id,
            })
        }).collect();
    }
    Ok(ArtistPage {
        id: id.into(),
        name: words(&a["profile"]["name"]),
        image_url: picture(&a["visuals"]["avatarImage"]["sources"]),
        monthly_listeners: a["stats"]["monthlyListeners"].as_i64().unwrap_or(0),
        top_tracks: top,
        related: list(&a["relatedContent"]["relatedArtists"]).iter().filter_map(|r| Some(ArtistRef { id: id_of(&r["uri"])?, name: words(&r["profile"]["name"]), image_url: picture(&r["visuals"]["avatarImage"]["sources"]) })).collect(),
        releases,
        fetched_utc: store::now_iso(),
    })
}

/// An artist's photo on Spotify, if one of that very name has come by for the mixes. (All of them together are large, so
/// they're only looked through.)
pub fn photo_of(name: &str) -> Option<String> {
    photo_in(&std::fs::read_to_string(store::DATA.join("spotify-artists.json")).ok()?, name)
}

fn photo_in(all: &str, name: &str) -> Option<String> {
    let before = format!("\"Name\":{},\"ImageUrl\":\"", serde_json::to_string(name).ok()?);
    let from = all.find(&before)? + before.len();
    all[from..].split('"').next().filter(|u| u.starts_with("http")).map(Into::into)
}

// ---------------------------------------------------------------- helpers

/// Dice that fall the same way for the same seed.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn jitter(&mut self) -> f64 {
        0.85 + self.next() * 0.3
    }
}

/// Who's on a song, one by one. (Spotify only has commas between them: an "&" there is part of a name.)
fn people(s: &Track) -> Vec<String> {
    match &s.spotify_id {
        Some(_) => names_between(&s.artist, &[", "]),
        None => s.everyone().into_iter().map(|a| a.name).collect(),
    }
}

/// A song whatever its edition: "artist|title" without what's in brackets.
fn title_key(title: &str, artist: &str) -> String {
    format!("{}|{}", crate::model::names(artist).first().map_or("", String::as_str), clean_title(title)).to_lowercase()
}

fn name_key(s: &Track) -> String {
    title_key(&s.title, &s.artist)
}

pub fn song_of(l: &Listen) -> Song {
    let video = l.key.strip_prefix("yt:").map(str::to_string);
    Arc::new(Track {
        title: l.title.clone(),
        artist: l.artist.clone(),
        album: if video.is_some() { "YouTube".into() } else { String::new() },
        image_url: l.image_url.clone(),
        spotify_id: l.spotify_id.clone(),
        local_path: l.key.strip_prefix("file:").map(Into::into),
        youtube_id: video,
        ..Default::default()
    })
}

fn names(songs: &[Song]) -> String {
    let mut seen = HashSet::new();
    songs.iter().map(|s| s.primary_artist()).filter(|a| seen.insert(a.to_lowercase())).take(3).collect::<Vec<_>>().join(", ")
}

/// Never two songs by the same artist in a row, when that can be avoided.
fn spread(mut left: Vec<Song>) -> Vec<Song> {
    let mut out: Vec<Song> = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let last = out.last().map(|s| s.primary_artist().to_lowercase());
        let at = left.iter().position(|s| Some(s.primary_artist().to_lowercase()) != last).unwrap_or(0);
        out.push(left.remove(at));
    }
    out
}

/// Songs you know and new ones in turn, so that `share` of them are new from start to finish.
fn blend(known: &[Song], fresh: &[Song], share: f64) -> Vec<Song> {
    let (mut i, mut j, mut seen, mut out) = (0, 0, HashSet::new(), Vec::new());
    loop {
        let (left, right) = (i < known.len() && share < 1.0, j < fresh.len() && share > 0.0);
        if !left && !right {
            return out;
        }
        let next = if right && (!left || (j + 1) as f64 <= share * (i + j + 1) as f64 + 1e-9) { j += 1; &fresh[j - 1] } else { i += 1; &known[i - 1] };
        if seen.insert(name_key(next)) {
            out.push(next.clone());
        }
    }
}

fn not_too_many(songs: Vec<Song>, most: usize) -> Vec<Song> {
    let mut count: HashMap<String, usize> = HashMap::new();
    songs.into_iter().filter(|s| {
        let n = count.entry(s.primary_artist().to_lowercase()).or_default();
        *n += 1;
        *n <= most
    }).collect()
}

/// Sorts by a score worked out once for each, the highest first.
fn ranked<T>(items: impl Iterator<Item = (f64, T)>) -> Vec<T> {
    let mut all: Vec<(f64, T)> = items.collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|x| x.1).collect()
}

// ---------------------------------------------------------------- putting it together

#[derive(Default)]
struct Known {
    artists: HashMap<String, (f64, String)>,
    tracks: HashMap<String, f64>,
    info: Vec<(String, Song)>,
    artist_names: HashSet<String>,
    keys: HashSet<String>,
    titles: HashSet<String>,
}

/// What your songs say about where one of their artists is.
#[derive(Default)]
struct Whereabouts {
    /// One of Spotify's songs they're on, best one they're the first on (then it's 0).
    song: Option<(usize, String)>,
    /// Their id on YouTube Music.
    id: Option<String>,
}

impl Known {
    fn credit(&mut self, artists: Vec<String>, weight: f64) {
        // The main artist gets full credit, featured ones half; a skip only counts against the main one.
        for (i, a) in artists.into_iter().enumerate() {
            let w = if i == 0 { weight } else { weight.max(0.0) * 0.5 };
            self.artists.entry(a.to_lowercase()).or_insert((0.0, a)).0 += w;
        }
    }
    fn know(&mut self, s: &Song) {
        self.titles.insert(name_key(s));
        self.artist_names.extend(people(s).iter().map(|a| a.to_lowercase()));
        // (A file may be gone by now.)
        if self.keys.insert(s.key()) && s.local_path.is_none() {
            self.info.push((s.key(), s.clone()));
        }
    }
    fn whereabouts(&self) -> HashMap<String, Whereabouts> {
        let mut all: HashMap<String, Whereabouts> = HashMap::new();
        for (_, s) in &self.info {
            if let Some(id) = &s.spotify_id {
                for (n, name) in people(s).into_iter().enumerate() {
                    let at = &mut all.entry(name.to_lowercase()).or_default().song;
                    if at.as_ref().is_none_or(|a| n.min(1) < a.0) {
                        *at = Some((n.min(1), id.clone()));
                    }
                }
            }
            for a in s.everyone() {
                if let Some(id) = a.id.filter(|i| i.starts_with("UC")) {
                    all.entry(a.name.to_lowercase()).or_default().id.get_or_insert(id);
                }
            }
        }
        all
    }
    fn is_new(&self, t: &TopTrack) -> bool {
        !self.keys.contains(&t.key()) && !self.titles.contains(&title_key(&t.title, &t.artist))
    }
    /// Songs you know by these artists, the ones you play and like most first.
    fn by(&self, artists: &HashSet<String>, rules: &Taste, dice: &mut Dice, most: usize) -> Vec<Song> {
        let mut own = ranked(self.info.iter().filter(|(_, s)| people(s).iter().any(|a| artists.contains(&a.to_lowercase())) && rules.allows(s))
            .map(|(k, s)| (self.tracks.get(k).copied().unwrap_or(0.0) + 0.2, s)).filter(|x| x.0 > 0.0).map(|(p, s)| (p * dice.jitter(), s.clone())));
        own.truncate(most);
        own
    }
}

fn walk(seeds: &[ArtistRef], artists: &Artists, dice: &mut Dice, rules: &Taste) -> HashMap<String, f64> {
    let pages = artists.pages.lock().unwrap();
    let weights: Vec<f64> = (0..seeds.len()).map(|i| 1.0 / ((i + 1) as f64).sqrt()).collect();
    let total: f64 = weights.iter().sum();
    let (stop, near) = (rules.by(&rules.reach, 0.62, 0.16, 0.35), rules.by(&rules.reach, 0.6, 0.1, 0.3));
    let mut boosted: HashMap<String, f64> = HashMap::new();
    for (seed, weight) in seeds.iter().zip(&weights) {
        let mut visits: HashMap<&str, u32> = HashMap::new();
        let mut at = seed.id.as_str();
        for _ in 0..(6000.0 * weight / total) as usize {
            let mut page = pages.get(at);
            if page.is_none_or(|p| p.related.is_empty()) || dice.next() < stop {
                page = pages.get(&seed.id);
            }
            let Some(p) = page.filter(|p| !p.related.is_empty()) else { break };
            // The most similar come first: likelier next steps.
            let w = |rank: usize| 1.0 / (1.0 + near * rank as f64);
            let mut r = dice.next() * (0..p.related.len()).map(w).sum::<f64>();
            let next = p.related.iter().enumerate().find(|(i, _)| { r -= w(*i); r <= 0.0 }).map_or(p.related.last().unwrap(), |x| x.1);
            *visits.entry(&next.id).or_default() += 1;
            at = &next.id;
        }
        for (id, n) in visits {
            *boosted.entry(id.into()).or_default() += (n as f64).sqrt();
        }
    }
    boosted.values_mut().for_each(|v| *v *= *v);
    boosted
}

pub fn days_since(iso: &str) -> f64 {
    let n = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    ((store::now_secs() - days * 86_400 - n(11..13) * 3600) as f64 / 86_400.0).max(0.0)
}

fn learn(heard: &[Listen], liked: &[Song], library: &[Song], rules: &Taste) -> Known {
    let mut known = Known::default();
    let life = rules.by(&rules.pace, 75.0, 6.0, 21.0);
    // (What's liked or in the library knows more about a song than a play of it does.)
    liked.iter().chain(library).for_each(|s| known.know(s));
    // How much of each artist is skipped: a skip counts that much against them. (Nearly nothing for the one you hear all day.)
    let mut shares: HashMap<String, (f64, f64)> = HashMap::new();
    for l in heard {
        let c = shares.entry(people(&song_of(l)).into_iter().next().unwrap_or_default().to_lowercase()).or_default();
        if l.fraction < 0.4 && l.seconds < 30.0 { c.0 += 1.0 } else { c.1 += 1.0 }
    }
    for l in heard {
        let s = song_of(l);
        let signal = if l.fraction >= 0.8 { 1.0 } else if l.fraction >= 0.4 { 0.5 } else if l.seconds < 30.0 { -0.4 } else { 0.1 };
        if if signal > 0.0 { rules.use_plays } else { rules.use_skips } {
            let w = signal * 0.5f64.powf(days_since(&l.at_utc) / life);
            let who = people(&s);
            let share = who.first().and_then(|a| shares.get(&a.to_lowercase())).map_or(1.0, |c| c.0 / (c.0 + c.1));
            known.credit(who, if w < 0.0 { w * 1.6 * share } else { w });
            *known.tracks.entry(l.key.clone()).or_default() += w;
        }
        known.know(&s);
    }
    for s in liked.iter().filter(|_| rules.use_liked) {
        known.credit(people(s), 1.5);
        *known.tracks.entry(s.key()).or_default() += 1.5;
    }
    for s in library.iter().filter(|_| rules.use_playlists) {
        known.credit(people(s), 0.1);
    }
    // Each song you turned down counts a little against its artist.
    for a in &taste::rules().song_artists {
        known.credit(vec![a.clone()], -0.6);
    }
    known
}

/// How much you listen to each artist: the same score Home is built from.
pub fn scores(heard: &[Listen], liked: &[Song], library: &[Song], rules: &Taste) -> HashMap<String, f64> {
    learn(heard, liked, library, rules).artists.into_values().map(|(p, n)| (n, p)).collect()
}

pub fn build(heard: &[Listen], liked: &[Song], library: &[Song], rules: &Taste, seed: u64) -> Result<Home> {
    let mut known = learn(heard, liked, library, rules);
    if rules.by_style() {
        let top = ranked(known.artists.iter().filter(|a| a.1.0 > 0.0).map(|(_, (p, n))| (*p, n.clone())));
        taste::learn(&top[..top.len().min(60)], 60);
    }
    for (p, name) in known.artists.values_mut().filter(|a| a.0 > 0.0) {
        *p *= rules.weight(name);
    }
    let mut home = Home { day: store::now_secs() / 86_400, ..Default::default() };
    if known.artists.is_empty() {
        return Ok(home);
    }
    let mut dice = Dice(seed);
    let size = rules.mix_length.clamp(10, 100);
    let artists = Artists::load();

    // Your top artists. (Without a page of any of them there's still what you played: On Repeat, Rewind and your last songs.)
    let top = ranked(known.artists.iter().filter(|a| a.1.0 > 0.0).map(|(k, (p, _))| (*p, k.clone())));
    let seeds = artists.yours(&top, &known.whereabouts())?;

    // Walk "Fans also like", looking up the most promising unknown artists in between. (Fewer on YouTube Music: that's where the
    // songs come from too, and it shouldn't be asked too much.)
    let budget = rules.by(&rules.reach, 24.0, 60.0, 40.0) as usize;
    let budget = if seeds.iter().all(|s| is_music(&s.id)) { budget * 3 / 5 } else { budget };
    let mut fetched = 0;
    let mut scores = HashMap::new();
    for round in 0..3 {
        scores = walk(&seeds, &artists, &mut dice, rules);
        let mut ahead = ranked(scores.iter().filter(|s| artists.cached(s.0).is_none()).map(|(i, p)| (*p, i.clone())));
        ahead.truncate((budget - fetched) / (3 - round));
        if ahead.is_empty() {
            break;
        }
        fetched += ahead.len();
        artists.get(&ahead, false);
    }
    if fetched > 0 {
        scores = walk(&seeds, &artists, &mut dice, rules);
    }
    let seed_pages: Vec<Arc<ArtistPage>> = seeds.iter().filter_map(|s| artists.cached(&s.id)).collect();
    if rules.by_style() {
        let names = ranked(scores.iter().filter_map(|(id, p)| Some((*p, artists.cached(id)?.name.clone()))));
        taste::learn(&names[..names.len().min(70)], 70);
    }
    let mut near: Vec<(f64, Arc<ArtistPage>)> = ranked(scores.iter().filter(|s| seeds.iter().all(|x| x.id != *s.0)).filter_map(|(id, p)| {
        let page = artists.cached(id).filter(|p| !known.artist_names.contains(&p.name.to_lowercase()))?;
        let p = p * rules.fame(page.monthly_listeners) * rules.weight(&page.name).powi(2);
        (p > 0.0).then_some((p, (p, page)))
    }));
    // (Somebody may be there twice: from Spotify, and from YouTube Music.)
    let mut met = HashSet::new();
    near.retain(|n| met.insert(squash(&n.1.name)));

    let mix = |title: String, subtitle: String, about: String, cover: &str, songs: Vec<Song>, image: Option<String>| Tile {
        kind: TileKind::Mix,
        title,
        subtitle,
        description: about,
        cover_text: cover.into(),
        image: image.or_else(|| songs.iter().find_map(|s| links::cover(s))),
        tracks: songs,
        ..Default::default()
    };

    // ---- Your Mixes: a discovery mix, then Daily Mixes around your top artists
    let best = near.first().map_or(1.0, |n| n.0);
    let mut finds: Vec<(f64, Song)> = Vec::new();
    for (score, page) in near.iter().take((size * 2 / rules.per_new_artist()).max(40)) {
        let mut offered: Vec<(f64, Song)> = page.top_tracks.iter().filter(|t| known.is_new(t)).enumerate().map(|(rank, t)| (rules.popularity(rank), t.song())).filter(|x| rules.allows(&x.1)).collect();
        offered.sort_by(|a, b| b.0.total_cmp(&a.0));
        finds.extend(offered.into_iter().take(rules.per_new_artist()).map(|(likely, s)| (score / best * likely * dice.jitter(), s)));
    }
    let mut seen = HashSet::new();
    let mut discover: Vec<Song> = ranked(finds.into_iter()).into_iter().filter(|s| seen.insert(name_key(s))).collect();
    discover.truncate(size);
    let discover = spread(discover);
    let mut mixes = Vec::new();
    if !discover.is_empty() {
        mixes.push(mix("Discover Mix".into(), tf("New to you: {0}", &[&names(&discover)]), t("Songs you haven't played by artists that fans of your favourites listen to. New picks every day.").into(), "DISCOVER", discover.clone(), None));
    }
    // Artists that list each other as similar share a mix.
    let mut groups: Vec<Vec<Arc<ArtistPage>>> = Vec::new();
    for p in &seed_pages {
        if let Some(g) = groups.iter_mut().find(|g| g.iter().any(|q| q.is_like(p) || p.is_like(q))) {
            g.push(p.clone());
        } else if groups.len() < 5 {
            groups.push(vec![p.clone()]);
        }
    }
    let mut number = 1;
    for group in &groups {
        let who: HashSet<String> = group.iter().map(|p| p.name.to_lowercase()).collect();
        let own = known.by(&who, rules, &mut dice, size);
        // Their popular songs, then their closest neighbours'.
        let mut new: Vec<(f64, &TopTrack)> = Vec::new();
        for p in group {
            new.extend(p.top_tracks.iter().enumerate().map(|(r, t)| (rules.popularity(r) * 2.0, t)));
        }
        let mut met = HashSet::new();
        let around: Vec<Arc<ArtistPage>> = group.iter().flat_map(|p| p.related.iter().take(size / 5)).filter(|r| met.insert(r.id.clone())).filter_map(|r| artists.cached(&r.id)).collect();
        for p in &around {
            let close = 1.0 + (1.0 + scores.get(&p.id).copied().unwrap_or(0.0)).ln();
            let mut some: Vec<(f64, &TopTrack)> = p.top_tracks.iter().enumerate().map(|(r, t)| (rules.popularity(r) * close / 10.0 * rules.weight(&p.name), t)).collect();
            some.sort_by(|a, b| b.0.total_cmp(&a.0));
            new.extend(some.into_iter().take(3));
        }
        let fresh: Vec<Song> = ranked(new.into_iter().filter(|x| known.is_new(x.1)).map(|(p, t)| (p * dice.jitter(), t.song()))).into_iter().filter(|s| rules.allows(s)).take(size).collect();
        let mut songs = not_too_many(blend(&own, &fresh, rules.share()), rules.per_artist(size));
        songs.truncate(size);
        if songs.len() < 8 {
            continue;
        }
        let mut told = HashSet::new();
        let featured: Vec<String> = group.iter().map(|p| p.name.clone()).chain(group.iter().flat_map(|p| p.related.iter().take(2)).map(|r| r.name.clone())).filter(|n| rules.weight(n) > 0.0 && told.insert(n.to_lowercase())).take(3).collect();
        let all = group.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
        mixes.push(mix(format!("Daily Mix {number}"), tf("{0} and more", &[&featured.join(", ")]), tf("{0}, with songs you love and some you haven't heard yet.", &[&all]), &format!("MIX|{number}"), spread(songs), group[0].image_url.clone()));
        number += 1;
    }
    let tiles = |songs: &[Song]| songs.iter().enumerate().map(|(i, s)| crate::ytm::song_tile(s, songs, i)).collect::<Vec<_>>();
    let mut sections = Vec::new();
    let mut row = |title: &str, subtitle: &str, items: Vec<Tile>| {
        if !items.is_empty() {
            sections.push(Section { title: title.into(), subtitle: subtitle.into(), items, ..Default::default() });
        }
    };

    // ---- More mixes: what you can't stop playing, what you haven't played in a while, one per top artist
    let yours: HashMap<String, &Song> = liked.iter().chain(library).map(|s| (s.key(), s)).collect();
    let from = |l: &Listen| yours.get(&l.key).map_or_else(|| song_of(l), |s| (*s).clone());
    let recent: Vec<&Listen> = heard.iter().filter(|l| days_since(&l.at_utc) <= 30.0).collect();
    let mut more = Vec::new();
    if rules.use_plays {
        let mut count: HashMap<&str, (usize, &Listen)> = HashMap::new();
        for l in recent.iter().filter(|l| l.fraction >= 0.5 || l.seconds >= 90.0) {
            count.entry(&l.key).or_insert((0, l)).0 += 1;
        }
        let mut seen = HashSet::new();
        let repeat: Vec<Song> = ranked(count.values().filter(|c| c.0 >= 2).map(|c| (c.0 as f64, from(c.1)))).into_iter().filter(|s| rules.allows(s) && seen.insert(name_key(s))).take(size).collect();
        if repeat.len() >= 8 {
            more.push(mix("On Repeat".into(), names(&repeat), t("The songs you've played the most this past month, your number one first.").into(), "ON\nREPEAT", repeat, None));
        }
    }
    let lately: HashSet<String> = recent.iter().map(|l| title_key(&l.title, &l.artist)).collect();
    let mut seen = HashSet::new();
    let old = heard.iter().filter(|l| rules.use_plays && l.fraction >= 0.8 && days_since(&l.at_utc) > 30.0).map(&from);
    let mut rewind: Vec<Song> = liked.iter().filter(|_| rules.use_liked).cloned().chain(old).filter(|s| !lately.contains(&name_key(s)) && rules.allows(s) && seen.insert(name_key(s))).collect();
    rewind = ranked(rewind.into_iter().map(|s| (dice.next(), s)));
    rewind = not_too_many(rewind, rules.per_artist(size));
    rewind.truncate(size);
    if rewind.len() >= 8 {
        let rewind = spread(rewind);
        more.push(mix("Rewind".into(), names(&rewind), t("Songs you love that you haven't played in over a month.").into(), "REWIND", rewind, None));
    }
    // A mix named after an artist has a little more that's new in it than a Daily Mix.
    let share = if rules.share() > 0.0 && rules.share() < 1.0 { (rules.share() + 0.15).min(1.0) } else { rules.share() };
    for page in seed_pages.iter().take(6) {
        let own: Vec<Song> = known.by(&HashSet::from([page.name.to_lowercase()]), rules, &mut dice, size).into_iter().map(|s| yours.get(&s.key()).map_or(s, |y| (*y).clone())).collect();
        let popular: Vec<Song> = page.top_tracks.iter().filter(|t| known.is_new(t)).map(TopTrack::song).filter(|s| rules.allows(s)).collect();
        let mut similar = Vec::new();
        for p in page.related.iter().take((size / 3).max(8)).filter_map(|r| artists.cached(&r.id)) {
            let mut some: Vec<(f64, Song)> = p.top_tracks.iter().enumerate().filter(|(_, t)| known.is_new(t)).map(|(r, t)| (rules.popularity(r) * dice.jitter() * rules.weight(&p.name), t.song())).filter(|x| x.0 > 0.0 && rules.allows(&x.1)).collect();
            some.sort_by(|a, b| b.0.total_cmp(&a.0));
            similar.extend(some.into_iter().take(2));
        }
        // Two of theirs, then three like them, and so on.
        let (mut a, mut b, mut new) = (popular.into_iter(), ranked(similar.into_iter()).into_iter(), Vec::new());
        loop {
            let n = new.len();
            new.extend(a.by_ref().take(2));
            new.extend(b.by_ref().take(3));
            if new.len() == n {
                break;
            }
        }
        let mut songs = blend(&own, &new, share);
        songs.truncate(size);
        if songs.len() < 8 {
            continue;
        }
        let others: Vec<&str> = page.related.iter().filter(|r| rules.weight(&r.name) > 0.0).take(2).map(|r| r.name.as_str()).collect();
        let sub = if others.is_empty() { t("Their songs, and some like them").into() } else { tf("With {0} and more", &[&others.join(", ")]) };
        more.push(mix(format!("{} Mix", page.name), sub, tf("{0}: the songs you know, the ones you might not, and artists their fans listen to.", &[&page.name]), &cover_lines(&page.name), spread(songs), page.image_url.clone()));
    }

    // Every mix gets its cover: its own picture first, a song's when another mix already has that one.
    let (mut used, mut shown) = (Vec::new(), HashSet::new());
    for group in [&mut mixes, &mut more] {
        used.clear();
        for m in group.iter_mut() {
            let choices: Vec<String> = m.image.iter().cloned().chain(m.tracks.iter().filter_map(|s| links::cover(s))).take(5).collect();
            let found = choices.into_iter().filter(|u| !shown.contains(u)).find_map(|u| images::bytes(&u).and_then(|b| Picture::from(&b)).map(|p| (u, p)));
            let hue = covers::pick_hue(found.as_ref().map(|f| &f.1), &mut used);
            let url = found.map(|f| f.0).unwrap_or_default();
            shown.insert(url.clone());
            m.image = Some(format!("dots:{hue:.0}|{url}"));
        }
    }
    row("Your Mixes", "Built from what you play, new every day", mixes);
    let picks: Vec<Song> = discover.iter().take(16).cloned().collect();
    row("Songs you might like", "Based on the artists you listen to", tiles(&picks));
    row("More mixes for you", "Made by Yield around your favourites", more);

    // ---- New releases from your artists (this year and last): albums before singles, two from each
    let year = store::civil(home.day).0;
    let release = |r: &Release, by: &str| {
        let kind = match r.r#type.as_str() {
            "SINGLE" => "Single",
            "EP" => "EP",
            _ => "Album",
        };
        let from = if is_music(&r.id) { TileKind::Album } else { TileKind::SpotAlbum };
        Tile { kind: from, title: r.name.clone(), subtitle: format!("{kind} · {by} · {}", r.year), by: by.into(), image: r.image_url.clone(), id: Some(r.id.clone()), ..Default::default() }
    };
    let mut out: Vec<(i64, usize, Tile)> = Vec::new();
    let mut seen = HashSet::new();
    for (rank, p) in seed_pages.iter().enumerate() {
        let mut own: Vec<&Release> = p.releases.iter().filter(|r| r.year >= year - 1 && seen.insert(r.id.clone())).collect();
        own.sort_by_key(|r| (-r.year, r.r#type == "SINGLE"));
        out.extend(own.into_iter().take(2).map(|r| (-r.year, rank, release(r, &p.name))));
    }
    out.sort_by_key(|x| (x.0, x.1));
    row("New releases for you", "From artists you listen to", out.into_iter().take(16).map(|x| x.2).collect());
    let face = |p: &ArtistPage, sub: String| Tile { kind: if is_music(&p.id) { TileKind::Artist } else { TileKind::SpotArtist }, title: p.name.clone(), subtitle: sub, image: p.image_url.clone(), id: Some(p.id.clone()), ..Default::default() };
    row("Your top artists", "", seed_pages.iter().map(|p| face(p, t("Artist").into())).collect());
    let because = |p: &ArtistPage| seed_pages.iter().find(|s| s.is_like(p)).map_or_else(|| t("Suggested for you").to_string(), |s| tf("Fans of {0} like them", &[&s.name]));
    row("Artists you might like", "Fans of your favourites listen to them", near.iter().take(20).map(|(_, p)| face(p, because(p))).collect());
    let mut seen = HashSet::new();
    let played: Vec<Song> = heard.iter().filter(|l| l.seconds >= 20.0 && seen.insert(l.key.clone())).take(20).map(song_of).collect();
    row("Recently played", "", tiles(&played));

    home.fresh = near.iter().take(50).filter_map(|(_, p)| {
        let r = p.releases.iter().filter(|r| r.year == year).min_by_key(|r| match r.r#type.as_str() { "ALBUM" => 0, "EP" => 1, _ => 2 })?;
        Some(release(r, &p.name))
    }).filter(|i| !taste::rules().tile(i)).take(24).collect();
    // Tiles you turned down stay off Home (what you played recently is history, so it stays).
    for s in sections.iter_mut().filter(|s| s.title != "Recently played") {
        s.items.retain(|i| !taste::rules().tile(i));
    }
    sections.retain(|s| !s.items.is_empty());
    home.similar = near.iter().take(80).map(|n| n.1.name.clone()).collect();
    home.sections = sections.into();
    artists.save();
    Ok(home)
}

/// An artist's name as the letters on a mix's cover: long names on two lines, broken near the middle.
fn cover_lines(name: &str) -> String {
    let name = name.to_uppercase().replace('|', "");
    let long = name.chars().count();
    if long <= 7 {
        return name;
    }
    match name.char_indices().enumerate().filter(|(_, (_, c))| *c == ' ').min_by_key(|(n, _)| n.abs_diff(long / 2)) {
        Some((_, (at, _))) => format!("{}\n{}", &name[..at], &name[at + 1..]),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(artist: &str, title: &str) -> Song {
        Arc::new(Track { title: title.into(), artist: artist.into(), ..Default::default() })
    }

    #[test]
    fn a_photo_out_of_all_artists() {
        // (Written the way they're kept, so it's found as long as that stays the same.)
        let one = |id: &str, name: &str, image: Option<&str>| ArtistRef { id: id.into(), name: name.into(), image_url: image.map(Into::into) };
        let page = ArtistPage { id: "0".into(), name: "Mira \"Vale\"".into(), image_url: Some("https://a/0".into()), related: vec![one("1", "June", None), one("2", "June Harbor", Some("https://a/2"))], ..Default::default() };
        let all = serde_json::to_string(&HashMap::from([("0", page)])).unwrap();
        let of = |name: &str| photo_in(&all, name);
        assert_eq!((of("Mira \"Vale\"").as_deref(), of("June Harbor").as_deref(), of("June"), of("Nobody")), (Some("https://a/0"), Some("https://a/2"), None, None));
    }

    /// Songs somebody played from YouTube Music: nothing of them says where they'd be on Spotify.
    fn played(songs: &[(&str, &str)]) -> Vec<Listen> {
        songs.iter().map(|(artist, title)| Listen { key: format!("{artist}|{title}").to_lowercase(), title: title.to_string(), artist: artist.to_string(), at_utc: store::now_iso(), fraction: 1.0, seconds: 200.0, ..Default::default() }).collect()
    }

    /// Home for somebody whose songs are all from YouTube Music, over the internet. It keeps what it found:
    /// `YIELD_DATA_DIR=a-scratch-folder cargo test home_without_spotify -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn home_without_spotify() {
        assert!(std::env::var_os("YIELD_DATA_DIR").is_some(), "never in a real library");
        let heard = played(&[("Kanye West", "Flashing Lights"), ("JAY-Z", "Empire State Of Mind"), ("Frank Ocean", "Nights"), ("The Weeknd", "Blinding Lights"), ("SZA", "Kill Bill")]);
        let begun = std::time::Instant::now();
        let home = build(&heard, &[], &[], &Taste::default(), 7).unwrap();
        println!("in {:.1} s", begun.elapsed().as_secs_f64());
        for s in home.sections.iter() {
            println!("{}: {}", s.title, s.items.iter().map(|i| format!("{} ({})", i.title, if i.tracks.is_empty() { i.subtitle.clone() } else { i.tracks.len().to_string() })).collect::<Vec<_>>().join(", "));
        }
        assert!(["Your Mixes", "Your top artists", "Artists you might like", "Recently played"].iter().all(|r| home.sections.iter().any(|s| s.title == *r)));
    }

    /// The same with songs from both, and with Spotify out of reach.
    #[test]
    #[ignore]
    fn home_with_both() {
        assert!(std::env::var_os("YIELD_DATA_DIR").is_some(), "never in a real library");
        let mut heard = played(&[("Tyler, The Creator, Kali Uchis", "See You Again"), ("The Weeknd", "Blinding Lights"), ("SZA", "Kill Bill"), ("Frank Ocean", "Nights")]);
        for (l, id) in heard.iter_mut().zip(["7KA4W4McWYRpgf0fWsJZWB", "0VjIjW4GlUZAMYd2vXMi3b"]) {
            (l.spotify_id, l.key) = (Some(id.into()), format!("sp:{id}"));
        }
        let home = build(&heard, &[], &[], &Taste::default(), 7).unwrap();
        let row = |name: &str| home.sections.iter().find(|s| s.title == name).unwrap().items.iter().map(|i| (i.kind, i.title.clone())).collect::<Vec<_>>();
        let top = row("Your top artists");
        println!("{top:?}\n{:?}", row("Artists you might like"));
        assert!(top.iter().any(|a| *a == (TileKind::SpotArtist, "Tyler, The Creator".into())) && top.iter().any(|a| *a == (TileKind::Artist, "SZA".into())));

        let known = learn(&heard, &[], &[], &Taste::default());
        let away = Artists { pages: Default::default(), credits: Default::default(), fresh: iso_days_ago(4), silent: AtomicUsize::new(3) };
        let found = away.yours(&["the weeknd".into(), "tyler, the creator".into()], &known.whereabouts()).unwrap();
        println!("without Spotify: {:?}", found.iter().map(|a| (&a.id, &a.name)).collect::<Vec<_>>());
        assert!(found.len() == 2 && found.iter().all(|a| is_music(&a.id)));
    }

    #[test]
    fn everybody_on_a_song() {
        let of = |artist: &str, spotify: bool| people(&Track { artist: artist.into(), spotify_id: spotify.then(|| "1".into()), ..Default::default() }).join("|");
        assert_eq!(of("Tyler, The Creator, Kali Uchis", true), "Tyler, The Creator|Kali Uchis");
        assert_eq!(of("Kruder & Dorfmeister, June", true), "Kruder & Dorfmeister|June"); // (on Spotify that's one name)
        assert_eq!(of("Kanye West, JAY-Z & Big Sean", false), "Kanye West|JAY-Z|Big Sean");
        // The same song from both is the same song.
        assert_eq!(title_key("Empire State Of Mind", "JAY-Z & Alicia Keys"), title_key("Empire State Of Mind (feat. Alicia Keys)", "JAY-Z, Alicia Keys"));
    }

    #[test]
    fn songs_without_spotify_count_too() {
        let from = |id: &str, artist: &str, title: &str| Arc::new(Track { title: title.into(), artist: artist.into(), spotify_id: Some(id.into()), ..Default::default() });
        let credit = |name: &str, id: &str| Credit { name: name.into(), id: Some(id.into()) };
        let liked = vec![
            from("a", "June, Mira Vale", "One"),
            from("b", "Mira Vale", "Two"),
            Arc::new(Track { title: "Three".into(), artist: "Ondine & June".into(), youtube_id: Some("y3".into()), artists: vec![credit("Ondine", "UC1"), credit("June", "UC2")], ..Default::default() }),
            Arc::new(Track { title: "Four".into(), artist: "Nobody".into(), local_path: Some("c:/gone.mp3".into()), ..Default::default() }),
        ];
        let known = learn(&played(&[("Ondine & June", "Three")]), &liked, &[], &Taste::default());
        // The liked song itself is kept, and not only what a play says of it.
        assert!(known.info.iter().any(|(_, s)| s.youtube_id.as_deref() == Some("y3")) && known.info.len() == 3);
        let at = known.whereabouts();
        assert_eq!(at["mira vale"].song, Some((0, "b".into())), "the song they're first on says it best");
        assert_eq!((at["june"].song.clone(), at["june"].id.as_deref(), at["ondine"].id.as_deref()), (Some((0, "a".into())), Some("UC2"), Some("UC1")));
        assert!(known.artists["ondine"].0 > known.artists["june"].0 * 0.5 && !at.contains_key("nobody"));
        // One of YouTube Music's songs is new until it's known, whatever its edition.
        let top = |title: &str| TopTrack { title: title.into(), artist: "Ondine".into(), own: Some(Track { title: title.into(), artist: "Ondine".into(), youtube_id: Some("z".into()), ..Default::default() }), ..Default::default() };
        assert!(!known.is_new(&top("Three (Live)")) && known.is_new(&top("Five")));
        assert_eq!((top("Five").song().youtube_id.as_deref(), top("Five").song().spotify_id.as_deref()), (Some("z"), None));
        let kept: TopTrack = serde_json::from_str(&serde_json::to_string(&top("Five")).unwrap()).unwrap();
        assert_eq!(kept.key(), "ondine|five");
    }

    #[test]
    fn counts() {
        assert_eq!(["63.5M", "912K", "1,204", "1.1B", ""].map(count), [63_500_000, 912_000, 1204, 1_100_000_000, 0]);
    }

    #[test]
    fn all_of_them_in_their_order() {
        let many: Vec<u32> = (0..50).collect();
        assert_eq!(each(&many, |n| n * 2), many.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(each(&[] as &[u32], |n| *n).is_empty());
    }

    #[test]
    fn a_blend_keeps_its_share() {
        let known: Vec<Song> = (0..40).map(|i| song("a", &format!("known {i}"))).collect();
        let fresh: Vec<Song> = (0..40).map(|i| song("b", &format!("new {i}"))).collect();
        let mix = blend(&known, &fresh, 0.4);
        assert_eq!(mix[..30].iter().filter(|s| s.artist == "b").count(), 12);
        assert!(blend(&known, &fresh, 0.0).iter().all(|s| s.artist == "a"));
    }

    #[test]
    fn no_artist_twice_in_a_row() {
        let s = spread(vec![song("a", "1"), song("a", "2"), song("a", "3"), song("b", "4"), song("c", "5")]);
        assert!(s.windows(2).all(|w| w[0].artist != w[1].artist), "{:?}", s.iter().map(|s| &s.artist).collect::<Vec<_>>());
    }

    #[test]
    fn names_on_covers() {
        assert_eq!(cover_lines("Kanye West"), "KANYE\nWEST");
        assert_eq!(cover_lines("JAY-Z"), "JAY-Z");
        assert_eq!(cover_lines("Tyler, The Creator"), "TYLER, THE\nCREATOR");
    }

    #[test]
    fn days() {
        let now = store::now_iso();
        assert!(days_since(&now) < 0.05, "{now} {}", days_since(&now));
        assert!((days_since("2026-01-01T00:00:00Z") - (store::now_secs() as f64 / 86_400.0 - 20454.0)).abs() < 0.01);
    }

    #[test]
    fn decodes_base64() {
        assert_eq!(base64("eyJhIjoxfQ=="), b"{\"a\":1}");
    }
}
