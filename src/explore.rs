// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Explore: an album you may like in the spotlight, what's hot with a list per type of music, and rows that go on
//! sideways. The charts are the same for everyone; what's put first goes by what you play.

use crate::app::{App, spawn};
use crate::lang::{t, tf};
use crate::model::*;
use crate::net::{self, Result};
use crate::{links, store, taste, ytm};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// An album on Apple Music's chart: what it's called, who made it, its cover and its date.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartAlbum {
    title: String,
    artist: String,
    /// "Album", "EP" or "Single".
    kind: String,
    style: Option<String>,
    /// Days since 1970.
    released: Option<i64>,
    art: Option<String>,
    place: usize,
}

/// What Explore was last made from, kept on disk so it's there at once the next time.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    built: i64,
    country: String,
    albums: Vec<ChartAlbum>,
    artists: Vec<Tile>,
    moods: Vec<Tile>,
}

#[derive(Clone)]
pub struct Spot {
    pub tile: Tile,
    pub kind: String,
    pub when: String,
    pub style: String,
}

#[derive(Default)]
pub struct Explore {
    data: Option<Data>,
    pub spotlight: Shared<Vec<Spot>>,
    pub spot: usize,
    pub rows: Shared<Vec<Section>>,
    pub busy: bool,
    pub failed: bool,
    pub hot_id: String,
    pub hot: Vec<Song>,
    pub hot_busy: bool,
    /// The lists, the types of music you play most first.
    pub options: Vec<&'static Hot>,
    /// The rows whose rest was asked for already.
    pub asked: std::collections::HashSet<String>,
    had: HashMap<String, (Instant, Vec<Song>)>,
}

pub struct Hot {
    pub id: &'static str,
    pub name: &'static str,
    playlist: &'static str,
    style: &'static str,
}

const fn hot(id: &'static str, name: &'static str, playlist: &'static str, style: &'static str) -> Hot {
    Hot { id, name, playlist, style }
}

static LISTS: [Hot; 16] = [
    hot("hits", "Hits", "37i9dQZF1DXcBWIGoYBM5M", ""),
    hot("new", "New this week", "37i9dQZF1DX4JAvHpjipBk", ""),
    hot("hiphop", "Hip-hop", "37i9dQZF1DX0XUsuxWHRQd", "Hip-hop"),
    hot("pop", "Pop", "37i9dQZF1DWUa8ZRTfalHk", "Pop"),
    hot("rnb", "R&B", "37i9dQZF1DX4SBhb3fqCJd", "R&B and soul"),
    hot("rock", "Rock", "37i9dQZF1DXcF6B6QPhFDv", "Rock"),
    hot("alternative", "Alternative", "37i9dQZF1DX82GYcclJ3Ug", "Alternative"),
    hot("dance", "Dance", "37i9dQZF1DX4dyzvuaRJ0n", "Dance"),
    hot("latin", "Latin", "37i9dQZF1DX10zKzsJ2jva", "Latin"),
    hot("country", "Country", "37i9dQZF1DX1lVhptIYRda", "Country"),
    hot("afrobeats", "Afrobeats", "37i9dQZF1DWYkaDif7Ztbp", "Afrobeats"),
    hot("kpop", "K-pop", "37i9dQZF1DX9tPFwDMOaN1", "K-pop"),
    hot("metal", "Metal", "37i9dQZF1DWTcqUzwhNmKv", "Metal"),
    hot("dancehall", "Dancehall", "37i9dQZF1DXan38dNVDdl4", "Reggae"),
    hot("punjabi", "Punjabi", "37i9dQZF1DX5cZuAHLNjGz", "Indian"),
    hot("global", "Global 50", "37i9dQZEVXbMDoHDwVN2tF", ""),
];

/// The countries Settings offers, besides this PC's own.
pub const COUNTRIES: [(&str, &str); 26] = [
    ("us", "the United States"), ("gb", "the United Kingdom"), ("ca", "Canada"), ("au", "Australia"), ("fr", "France"), ("de", "Germany"), ("es", "Spain"),
    ("it", "Italy"), ("nl", "the Netherlands"), ("be", "Belgium"), ("ch", "Switzerland"), ("se", "Sweden"), ("no", "Norway"), ("dk", "Denmark"), ("pl", "Poland"),
    ("pt", "Portugal"), ("br", "Brazil"), ("mx", "Mexico"), ("ar", "Argentina"), ("co", "Colombia"), ("jp", "Japan"), ("kr", "South Korea"), ("in", "India"),
    ("ng", "Nigeria"), ("za", "South Africa"), ("tr", "Türkiye"),
];

pub fn country(chosen: &str) -> String {
    if chosen.len() == 2 { chosen.to_lowercase() } else { crate::win::region() }
}

pub fn country_name(code: &str) -> &str {
    COUNTRIES.iter().find(|c| c.0 == code).map_or(code, |c| c.1)
}

/// Played all night by people asleep, not listened to.
fn is_noise(s: &str) -> bool {
    let s = s.to_lowercase();
    ["lullab", "white noise", "brown noise", "pink noise", "green noise", "rain sound", "sleep", "meditation", "relaxing", "study music", "calm baby", "sounds of nature"].iter().any(|w| s.contains(w))
}

fn days(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468
}

/// The hundred most played albums in a country, the most played first.
fn albums(country: &str) -> Result<Vec<ChartAlbum>> {
    let v = net::get_json(&format!("https://rss.applemarketingtools.com/api/v2/{country}/music/most-played/100/albums.json"), &[])?;
    let word = |v: &serde_json::Value| v.as_str().unwrap_or("").trim().to_string();
    let mut out = Vec::new();
    for a in v.pointer("/feed/results").and_then(|r| r.as_array()).into_iter().flatten() {
        let (mut title, artist) = (word(&a["name"]), word(&a["artistName"]));
        if title.is_empty() || artist.is_empty() || is_noise(&title) || is_noise(&artist) {
            continue;
        }
        let mut kind = "Album";
        for (end, k) in [(" - Single", "Single"), (" - EP", "EP")] {
            if let Some(s) = title.strip_suffix(end) {
                (title, kind) = (s.to_string(), k);
                break;
            }
        }
        let date = word(&a["releaseDate"]);
        let mut d = date.split('-').filter_map(|p| p.parse::<i64>().ok());
        out.push(ChartAlbum {
            style: a["genres"].as_array().into_iter().flatten().filter(|g| g["genreId"] != "34").find_map(|g| taste::by_number(g["genreId"].as_str()?).or_else(|| taste::match_style(g["name"].as_str()?))).map(Into::into),
            released: (|| Some(days(d.next()?, d.next()?, d.next()?)))(),
            art: a["artworkUrl100"].as_str().map(Into::into),
            place: out.len() + 1,
            kind: kind.into(),
            title,
            artist,
        });
    }
    Ok(out)
}

impl ChartAlbum {
    fn tile(&self, size: u32, date: bool) -> Tile {
        // ".../100x100bb.jpg" says how big.
        let image = self.art.as_ref().and_then(|a| a.rsplit_once('/').map(|(head, tail)| format!("{head}/{size}x{size}bb.{}", tail.rsplit('.').next().unwrap_or("jpg"))));
        let subtitle = match self.released.filter(|_| date) {
            Some(d) => {
                let (_, m, d) = store::civil(d);
                format!("{} · {}", self.artist, tf("{0} {1}", &[&t(MONTHS[m as usize - 1].get(..3).unwrap_or("")), &d]))
            }
            None => self.artist.clone(),
        };
        Tile { kind: TileKind::Named, title: self.title.clone(), by: self.artist.clone(), subtitle, image, ..Default::default() }
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn when(released: Option<i64>) -> String {
    let Some(r) = released else { return String::new() };
    let today = store::now_secs() / 86_400;
    let (y, m, _) = store::civil(r);
    match today - r {
        ..0 => t("Out soon").into(),
        0 => t("Out today").into(),
        1 => t("Out yesterday").into(),
        n @ 2..14 => tf("Out {0} days ago", &[&n]),
        n @ 14..75 => tf("Out {0} weeks ago", &[&(n / 7)]),
        _ if y == store::civil(today).0 => tf("Out in {0}", &[&t(MONTHS[m as usize - 1])]),
        _ => tf("From {0}", &[&y]),
    }
}

impl App {
    pub fn load_explore(&mut self) {
        if self.explore.data.is_none() {
            let d: Data = store::load("explore-yield.json");
            if !d.albums.is_empty() || !d.moods.is_empty() {
                self.explore.data = Some(d);
            }
        }
        self.arrange_explore();
        if self.explore.hot.is_empty() {
            self.load_hot();
        }
        let country = country(&self.set.taste.charts);
        let fresh = self.explore.data.as_ref().is_some_and(|d| d.country == country && store::now_secs() - d.built < 3 * 3600);
        if fresh || std::mem::replace(&mut self.explore.busy, true) {
            return;
        }
        let code = country.clone();
        let work = move || {
            std::thread::scope(|s| {
                let (a, b, c) = (s.spawn(|| albums(&code)), s.spawn(|| ytm::top_artists(&code)), s.spawn(ytm::moods));
                (a.join().ok().and_then(Result::ok).unwrap_or_default(), b.join().ok().and_then(Result::ok).unwrap_or_default(), c.join().ok().and_then(Result::ok).unwrap_or_default())
            })
        };
        spawn(work, move |app, (albums, artists, moods)| {
            app.explore.busy = false;
            let whole = !albums.is_empty() && !artists.is_empty() && !moods.is_empty();
            let old = app.explore.data.take().unwrap_or_default();
            let or = |new: Vec<Tile>, old: Vec<Tile>| if new.is_empty() { old } else { new };
            // A part that couldn't be had stays as it was.
            let d = Data { built: if whole { store::now_secs() } else { 0 }, albums: if albums.is_empty() && old.country == country { old.albums } else { albums }, artists: or(artists, old.artists), moods: or(moods, old.moods), country };
            app.explore.failed = d.albums.is_empty() && d.artists.is_empty() && d.moods.is_empty();
            if !app.explore.failed {
                store::save("explore-yield.json", &d);
                app.explore.data = Some(d);
                app.arrange_explore();
            }
        });
    }

    pub fn arrange_explore(&mut self) {
        // How much of what's played is of which type of music, as far as the charts know the artists.
        let Some(mut data) = self.explore.data.clone() else { return };
        let not = taste::rules();
        data.albums.retain(|a| !not.style(a.style.as_deref()) && !not.tile(&a.tile(100, false)));
        data.artists.retain(|a| !not.tile(a));
        data.moods.retain(|a| !not.tile(a));
        self.explore.hot.retain(|s| !not.song(s) && !crate::ai::hides(s));
        let mut plays: HashMap<String, f64> = HashMap::new();
        for l in self.listening.iter().take(600) {
            for a in l.artist.split(',') {
                *plays.entry(a.trim().to_lowercase()).or_default() += l.fraction;
            }
        }
        let by = |s: &str| s.split([',', '&']).map(|a| a.trim().to_lowercase()).collect::<Vec<_>>();
        let mut shares: HashMap<String, f64> = HashMap::new();
        for a in &data.albums {
            if let Some(s) = &a.style {
                *shares.entry(s.clone()).or_default() += by(&a.artist).iter().filter_map(|n| plays.get(n)).sum::<f64>();
            }
        }
        let total: f64 = shares.values().sum::<f64>().max(0.001);
        shares.values_mut().for_each(|v| *v /= total);
        let similar: HashSet<String> = self.home.similar.iter().map(|s| s.to_lowercase()).collect();
        let today = store::now_secs() / 86_400;
        let age = |a: &ChartAlbum| a.released.map_or(9999, |r| (today - r).max(0));
        let fit = |a: &ChartAlbum| {
            let who = by(&a.artist);
            0.2 + 2.4 * a.style.as_ref().and_then(|s| shares.get(s)).copied().unwrap_or(0.0)
                + if who.iter().any(|n| plays.contains_key(n)) { 1.1 } else if who.iter().any(|n| similar.contains(n)) { 0.7 } else { 0.0 }
                + 0.7 * (1.0 - a.place as f64 / 100.0)
                + if age(a) <= 14 { 0.35 } else if age(a) <= 45 { 0.15 } else { 0.0 }
        };
        let mut best: Vec<&ChartAlbum> = data.albums.iter().filter(|a| a.kind != "Single").collect();
        best.sort_by(|a, b| fit(b).total_cmp(&fit(a)));
        let recent: Vec<&ChartAlbum> = best.iter().filter(|a| age(a) <= 75).copied().collect();
        let front: Vec<&ChartAlbum> = if recent.len() >= 3 { &recent } else { &best }.iter().take(6).copied().collect();
        self.explore.spotlight = front.iter().map(|a| Spot { tile: a.tile(600, false), kind: t(&a.kind).into(), when: when(a.released), style: a.style.as_deref().map_or("", t).into() }).collect::<Vec<_>>().into();
        let place = country_name(&data.country);
        let mut rows = Vec::new();
        let mut row = |title: &str, subtitle: String, items: Vec<Tile>, double: bool| {
            if items.len() >= 3 {
                rows.push(Section { title: title.into(), subtitle, items, double, ..Default::default() });
            }
        };
        row("New albums", "Out lately, the ones that fit you first".into(), recent.iter().filter(|a| front.iter().all(|f| f.place != a.place)).map(|a| a.tile(300, true)).collect(), false);
        row("From artists like yours", "This year's releases by artists you don't play yet".into(), self.home.fresh.iter().filter(|t| !not.tile(t)).cloned().collect(), false);
        row("Top albums", tf("Most played in {0} right now", &[&t(place)]), data.albums.iter().map(|a| a.tile(300, false)).collect(), false);
        row("Top artists", tf("Most played in {0} right now", &[&t(place)]), data.artists.clone(), false);
        row("Moods & genres", String::new(), data.moods.clone(), true);
        self.explore.rows = rows.into();
        self.explore.asked.clear();
        let mut options: Vec<&Hot> = LISTS.iter().collect();
        let share = |h: &Hot| shares.get(h.style).copied().unwrap_or(0.0);
        options.sort_by(|a, b| {
            let rank = |h: &Hot| match h.id { "hits" => 0, "new" => 1, _ if !h.style.is_empty() => 2, _ => 3 };
            rank(a).cmp(&rank(b)).then(share(b).total_cmp(&share(a)))
        });
        self.explore.options = options;
    }

    pub fn load_hot(&mut self) {
        if self.explore.options.is_empty() {
            self.explore.options = LISTS.iter().collect();
        }
        let list = self.set.hot_list.as_ref().and_then(|id| LISTS.iter().find(|l| l.id == id)).unwrap_or(self.explore.options[0]);
        self.explore.hot_id = list.id.into();
        if let Some((_, songs)) = self.explore.had.get(list.id).filter(|h| h.0.elapsed() < Duration::from_secs(2 * 3600)) {
            self.explore.hot = songs.clone();
            return;
        }
        (self.explore.hot_busy, self.explore.hot) = (true, vec![]);
        let rules = self.set.taste.clone();
        spawn(move || links::embed_songs(list.playlist).map(|s| s.into_iter().filter(|s| rules.allows(s)).collect::<Vec<_>>()), |app, found| {
            let songs = found.unwrap_or_else(|e| {
                store::log(&format!("explore: {}: {e}", list.name));
                vec![]
            });
            if !songs.is_empty() {
                app.explore.had.insert(list.id.into(), (Instant::now(), songs.clone())); // (one that failed is asked for again)
            }
            if app.explore.hot_id == list.id {
                (app.explore.hot, app.explore.hot_busy) = (songs, false);
            }
        });
    }

    pub fn pick_hot(&mut self, id: &str) {
        self.set.hot_list = Some(id.into());
        self.save_settings();
        self.load_hot();
    }

    /// The list that's hot, as a page of its own.
    pub fn open_hot(&mut self) {
        if let Some(l) = LISTS.iter().find(|l| l.id == self.explore.hot_id) {
            self.go(crate::app::View::Link(format!("spotify:playlist:{}", l.playlist)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(store::civil(days(2026, 12, 18)), (2026, 12, 18));
        let today = store::now_secs() / 86_400;
        assert_eq!(when(Some(today)), "Out today");
        assert_eq!(when(Some(today - 9)), "Out 9 days ago");
        assert_eq!(when(Some(today - 30)), "Out 4 weeks ago");
    }

    #[test]
    fn covers_come_in_any_size() {
        let a = ChartAlbum { title: "x".into(), artist: "y".into(), art: Some("https://is1-ssl.mzstatic.com/image/thumb/a/b.jpg/100x100bb.jpg".into()), ..Default::default() };
        assert_eq!(a.tile(600, false).image.unwrap(), "https://is1-ssl.mzstatic.com/image/thumb/a/b.jpg/600x600bb.jpg");
    }
}
