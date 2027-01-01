// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What you're not interested in, and which type of music an artist makes. Everything Yield picks for you goes by
//! both; what you open or search for yourself isn't touched.

use crate::app::{App, Item, spawn};
use crate::icons::{self, Icon};
use crate::lang::{t, tf};
use crate::model::*;
use crate::{net, store};
use regex_lite::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- types of music

/// Every type of music told apart, the biggest first.
pub const STYLES: [&str; 24] = [
    "Hip-hop", "Pop", "R&B and soul", "Rock", "Alternative", "Dance", "Latin", "Country", "Afrobeats", "K-pop", "Metal", "Reggae", "Folk", "Jazz", "Blues",
    "Classical", "Gospel", "Indian", "J-pop", "Soundtracks", "Ambient", "Holiday", "Kids", "World",
];

/// Words in a genre's name, the more telling ones first ("Christian Rap" is gospel, "Latin Jazz" is Latin).
const WORDS: [(&str, &str); 24] = [
    ("K-pop", "k-pop|kpop|korean"),
    ("J-pop", "j-pop|jpop|j-rock|anime|japan|kayokyoku|enka"),
    ("Gospel", "christian|gospel|worship|praise"),
    ("Holiday", "holiday|christmas"),
    ("Kids", "children|kids|family|lullab|sing-along"),
    ("Soundtracks", "soundtrack|score|musicals|video game|bande originale"),
    ("Latin", "latin|reggaeton|mexican|música|salsa|bachata|cumbia|bolero|tejano|flamenco|brazil|sertanejo|mpb|samba|pagode|corrido|urbano"),
    ("Afrobeats", "afro|africa|amapiano|highlife|alté"),
    ("Reggae", "reggae|dancehall|caribbean|soca|lovers rock|ska"),
    ("Indian", "india|bollywood|punjabi|tamil|telugu|hindi|bhojpuri|haryanvi|devotional|ghazal|sufi|malayalam|kannada|marathi|bengali|urdu|desi"),
    ("Hip-hop", "hip-hop|hip hop|rap|drill|grime"),
    ("Metal", "metal"),
    ("Alternative", "alternative|indie|punk|emo|grunge|new wave|goth|shoegaze|college rock|britpop"),
    ("Country", "country|bluegrass|americana|honky"),
    ("R&B and soul", "r&b|soul|funk|motown|disco|doo wop"),
    ("Jazz", "jazz|bop|swing|big band|ragtime|dixieland"),
    ("Blues", "blues"),
    ("Classical", "classical|opera|orchestra|baroque|chamber|choral|symphon|renaissance|minimalism"),
    ("Folk", "folk|singer/songwriter|songwriter|acoustic|celtic"),
    ("Ambient", "new age|ambient|meditation|healing|relax|nature|environmental|instrumental|easy listening"),
    ("Dance", "dance|electro|électro|house|techno|trance|dubstep|drum|jungle|bass|garage|breakbeat|downtempo|rave|edm"),
    ("Rock", "rock|surf|psychedelic"),
    ("Pop", "pop|adult contemporary|vocal|chanson|schlager|variété"),
    ("World", "world|worldwide|monde|arabic|turkish|middle east|polynesian|francophone|fado|russian"),
];

/// Apple's own numbers for its genres (their names come in each country's language).
pub fn by_number(id: &str) -> Option<&'static str> {
    Some(match id {
        "18" => "Hip-hop", "14" | "23" => "Pop", "15" => "R&B and soul", "21" => "Rock", "20" => "Alternative", "17" | "7" => "Dance", "12" | "1122" => "Latin", "6" => "Country",
        "51" => "K-pop", "1153" => "Metal", "24" => "Reggae", "10" => "Folk", "11" => "Jazz", "2" => "Blues", "5" | "9" => "Classical", "22" => "Gospel", "1262" => "Indian",
        "27" | "28" | "29" | "30" => "J-pop", "16" => "Soundtracks", "13" | "25" => "Ambient", "8" => "Holiday", "4" => "Kids", "19" => "World",
        _ => return None,
    })
}

/// The type of music a genre's name belongs to; None if it isn't one (a mood, say).
pub fn match_style(genre: &str) -> Option<&'static str> {
    let g = genre.to_lowercase();
    WORDS.iter().find(|w| w.1.split('|').any(|x| g.contains(x))).map(|w| w.0)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Known {
    /// Empty when Apple doesn't know the artist.
    style: String,
    at_utc: String,
}

struct Learned {
    known: HashMap<String, Known>,
    rest_until: Option<Instant>,
}

static LEARNED: LazyLock<Mutex<Learned>> = LazyLock::new(|| Mutex::new(Learned { known: store::load("artist-styles.json"), rest_until: None }));

fn artist_of(artist: &str) -> String {
    artist.split(',').next().unwrap_or("").trim().to_string()
}

/// What's remembered of the (first) artist, without asking anyone.
pub fn style_of(artist: &str) -> Option<&'static str> {
    let l = LEARNED.lock().unwrap();
    let k = l.known.get(&artist_of(artist).to_lowercase())?;
    STYLES.iter().find(|s| **s == k.style).copied()
}

/// Neither YouTube nor Spotify says it on its public pages, so Apple Music's public search is asked, once per artist.
pub fn look_up(artist: &str) -> Option<&'static str> {
    let name = artist_of(artist);
    let key = name.to_lowercase();
    if key.is_empty() || matches!(key.as_str(), "various artists" | "unknown artist") {
        return None;
    }
    {
        let l = LEARNED.lock().unwrap();
        if l.known.contains_key(&key) || l.rest_until.is_some_and(|r| r > Instant::now()) {
            drop(l);
            return style_of(&name);
        }
    }
    let url = format!("https://itunes.apple.com/search?media=music&entity=musicArtist&country=us&limit=5&term={}", net::escape(&name));
    let v = match net::get_json(&url, &[]) {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, net::Error::Status(403 | 429)) {
                LEARNED.lock().unwrap().rest_until = Some(Instant::now() + Duration::from_secs(120)); // too many at once: later
            }
            return None;
        }
    };
    let found = v["results"].as_array().cloned().unwrap_or_default();
    // The artist with that very name; failing that, whatever the search thinks is closest.
    let hit = found.iter().find(|a| squash(a["artistName"].as_str().unwrap_or("")) == squash(&name)).or(found.first());
    let genre = hit.and_then(|h| h["primaryGenreName"].as_str());
    let style = hit.and_then(|h| by_number(&h["primaryGenreId"].to_string())).or_else(|| genre.and_then(match_style)).or(genre.map(|_| "World"));
    let mut l = LEARNED.lock().unwrap();
    if l.known.len() >= 3000 {
        let mut old: Vec<(String, String)> = l.known.iter().map(|(k, v)| (v.at_utc.clone(), k.clone())).collect();
        old.sort();
        old.iter().take(200).for_each(|o| { l.known.remove(&o.1); });
    }
    l.known.insert(key, Known { style: style.unwrap_or("").into(), at_utc: store::now_iso() });
    style
}

/// Looks up the ones that aren't known yet, unhurried.
pub fn learn(artists: &[String], most: usize) {
    let wanted: Vec<&String> = {
        let l = LEARNED.lock().unwrap();
        artists.iter().filter(|a| !l.known.contains_key(&artist_of(a).to_lowercase())).take(most).collect()
    };
    if wanted.is_empty() {
        return;
    }
    for pair in wanted.chunks(2) {
        std::thread::scope(|s| pair.iter().for_each(|a| { s.spawn(|| look_up(a)); }));
        if net::is_offline() || LEARNED.lock().unwrap().rest_until.is_some_and(|r| r > Instant::now()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(160));
    }
    store::save("artist-styles.json", &LEARNED.lock().unwrap().known);
}

// ---------------------------------------------------------------- not interested

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Not {
    #[default]
    Song,
    Artist,
    Album,
    Style,
    Tile,
}

impl Serialize for Not {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(*self as u8)
    }
}

impl<'de> Deserialize<'de> for Not {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Not, D::Error> {
        Ok([Not::Song, Not::Artist, Not::Album, Not::Style, Not::Tile][u8::deserialize(d)?.min(4) as usize])
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Entry {
    pub kind: Not,
    /// What it's recognized by.
    pub key: String,
    pub name: String,
    /// For the list in Settings: whose song or album it is.
    pub detail: String,
    /// A song's own id as well, so it's known by that too.
    pub id: Option<String>,
    pub at_utc: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Data {
    entries: Vec<Entry>,
    /// Ids of songs from before there were entries.
    songs: HashSet<String>,
}

impl Entry {
    fn new(kind: Not, key: String, name: &str, detail: &str) -> Entry {
        Entry { kind, key, name: name.into(), detail: detail.into(), ..Default::default() }
    }
    fn is(&self, o: &Entry) -> bool {
        self.kind == o.kind && self.key.eq_ignore_ascii_case(&o.key)
    }
    pub fn shown(&self) -> &str {
        if self.kind == Not::Style { t(&self.name) } else { &self.name }
    }
    fn icon(&self) -> &'static Icon {
        match self.kind {
            Not::Song => &icons::NOTE,
            Not::Artist => &icons::ARTIST,
            Not::Album => &icons::ALBUM,
            Not::Style => &icons::GLOBE,
            Not::Tile => &icons::PLAYLIST,
        }
    }
}

/// "artist|title", without "(feat. …)" and other extras, so other versions of a song count too.
pub fn title_key(title: &str, artist: &str) -> String {
    let mut s = title;
    if let Some(i) = s.find(['(', '[']).filter(|i| *i > 0) {
        s = &s[..i];
    }
    if let Some(i) = s.find(" - ").filter(|i| *i > 0) {
        s = &s[..i];
    }
    format!("{}|{}", artist.split(',').next().unwrap_or("").trim(), s.trim()).to_lowercase()
}

fn artist_key(a: &str) -> String {
    a.trim().to_lowercase()
}

/// "artist|album", editions of an album counting as the same one.
fn album_key(album: &str, artist: &str) -> String {
    static EXTRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*[\(\[][^\)\]]*[\)\]]|\s+-\s+(single|ep)$").unwrap());
    let name = EXTRA.replace_all(album, "").trim().to_string();
    format!("{}|{}", split(artist).first().map_or(String::new(), |a| a.to_lowercase()), if name.is_empty() { album.to_lowercase() } else { name.to_lowercase() })
}

/// Everyone credited on a song: "A, B & C" is three artists ("Tyler, The Creator" is one, and so is "Bob Marley & The
/// Wailers").
pub fn split(artists: &str) -> Vec<String> {
    static ONE_ACT: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"(?i)tyler, the creator|earth, wind & fire|crosby, stills(,| &) nash( & young)?|emerson, lake & palmer|peter, paul (&|and) mary|blood, sweat & tears|simon & garfunkel|(daryl )?hall & (john )?oates|mumford & sons|macklemore & ryan lewis|iron & wine|brooks & dunn|above & beyond|angus & julia stone|sam & dave|ike & tina turner|captain & tennille|belle & sebastian|matt & kim|marina & the diamonds|coheed & cambria").unwrap());
    static FEAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+(?:feat|ft)\.?\s+").unwrap());
    const ON_THEIR_OWN: [&str; 14] = ["weeknd", "game", "kid laroi", "chainsmokers", "alchemist", "neptunes", "notorious", "roots", "black eyed peas", "lonely island", "neighbourhood", "1975", "marías", "avalanches"];
    let text = ONE_ACT.replace_all(artists, |c: &regex_lite::Captures| c[0].replace(',', "\u{1}").replace('&', "\u{2}"));
    let text = FEAT.replace_all(&text, ",").to_string();
    // In a list the "&" before the last name is only an "and". Between two names it may be one act's, unless the
    // second is somebody in their own right.
    let list = text.contains(',');
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',') {
        let mut names: Vec<String> = Vec::new();
        for piece in part.split(" & ") {
            let p = piece.trim().to_lowercase();
            let theirs = p.strip_prefix("the ").is_some_and(|r| !ON_THEIR_OWN.iter().any(|o| r.starts_with(o))) || ["his ", "her ", "friends"].iter().any(|w| p.starts_with(w));
            match names.last_mut() {
                Some(last) if !list && theirs => *last = format!("{last} & {piece}"),
                _ => names.push(piece.into()),
            }
        }
        for n in names {
            let n = n.replace('\u{1}', ",").replace('\u{2}', "&").trim().to_string();
            if !n.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                out.push(n);
            }
        }
    }
    out
}

fn tile_key(i: &Tile) -> String {
    let kind = match i.kind {
        TileKind::Track => "Track",
        TileKind::Mix => "Mix",
        TileKind::Album => "MusicAlbum",
        TileKind::Artist => "MusicArtist",
        TileKind::Playlist => "MusicPlaylist",
        TileKind::Category => "MusicCategory",
        TileKind::SpotAlbum => "Album",
        TileKind::SpotArtist => "Artist",
        TileKind::Named => "NamedAlbum",
    };
    format!("{kind}:{}", i.id.as_deref().unwrap_or(&i.title))
}

fn by_whom(i: &Tile) -> String {
    if !i.by.is_empty() {
        return i.by.clone();
    }
    // "Album · Kanye West · 2007"
    let parts: Vec<&str> = i.subtitle.split(" · ").collect();
    parts.iter().find(|p| !matches!(**p, "Album" | "Single" | "EP") && p.parse::<u32>().is_err()).unwrap_or(&"").to_string()
}

/// Everything turned down, as sets to look things up in. It doesn't change, so any thread may use it.
#[derive(Default)]
pub struct Rules {
    songs: HashSet<String>,
    artists: HashSet<String>,
    albums: HashSet<String>,
    styles: HashSet<String>,
    tiles: HashSet<String>,
    /// The main artists of the songs turned down: each one counts against them a little.
    pub song_artists: Vec<String>,
}

impl Rules {
    fn of(d: &Data) -> Rules {
        let of = |k: Not| d.entries.iter().filter(|e| e.kind == k).map(|e| if matches!(k, Not::Style | Not::Tile) { e.key.clone() } else { e.key.to_lowercase() }).collect::<HashSet<_>>();
        let mut songs = of(Not::Song);
        songs.extend(d.entries.iter().filter_map(|e| e.id.clone()));
        songs.extend(d.songs.iter().cloned());
        let song_artists = d.entries.iter().filter(|e| e.kind == Not::Song).filter_map(|e| split(&e.detail).into_iter().next()).collect();
        Rules { songs, artists: of(Not::Artist), albums: of(Not::Album), styles: of(Not::Style), tiles: of(Not::Tile), song_artists }
    }

    pub fn has_styles(&self) -> bool {
        !self.styles.is_empty()
    }
    pub fn style(&self, s: Option<&str>) -> bool {
        s.is_some_and(|s| self.styles.contains(s))
    }
    /// The artist, or the type of music they make (as far as that's known).
    pub fn artist(&self, a: &str) -> bool {
        self.artists.contains(&artist_key(a)) || self.has_styles() && self.style(style_of(a))
    }
    fn anyone(&self, artists: &str) -> bool {
        !self.artists.is_empty() && split(artists).iter().any(|a| self.artists.contains(&artist_key(a)))
    }
    fn album(&self, album: &str, artist: &str) -> bool {
        !self.albums.is_empty() && !album.is_empty() && self.albums.contains(&album_key(album, artist))
    }
    /// Whether anything about the song was turned down: itself, anyone on it, its album or its type of music.
    pub fn song(&self, s: &Track) -> bool {
        self.songs.contains(&s.key()) || self.songs.contains(&title_key(&s.title, &s.artist)) || self.album(&s.album, &s.artist) || self.anyone(&s.artist) || self.has_styles() && self.style(style_of(&s.artist))
    }
    pub fn tile(&self, i: &Tile) -> bool {
        self.tiles.contains(&tile_key(i))
            || crate::ai::hides_tile(i)
            || match i.kind {
                TileKind::Track => i.tracks.get(i.index).is_some_and(|s| self.song(s)),
                TileKind::Artist | TileKind::SpotArtist => self.artist(&i.title),
                TileKind::Album | TileKind::SpotAlbum | TileKind::Named => {
                    let by = by_whom(i);
                    self.album(&i.title, &by) || self.anyone(&by) || self.has_styles() && self.style(style_of(&by))
                }
                TileKind::Category => self.style(match_style(&i.title)),
                _ => false,
            }
    }
}

static TURNED_DOWN: LazyLock<Mutex<(Data, Arc<Rules>)>> = LazyLock::new(|| {
    let d: Data = store::load("not-interested.json");
    let r = Arc::new(Rules::of(&d));
    Mutex::new((d, r))
});

pub fn rules() -> Arc<Rules> {
    TURNED_DOWN.lock().unwrap().1.clone()
}

pub fn entries() -> Vec<Entry> {
    TURNED_DOWN.lock().unwrap().0.entries.clone()
}

fn change(f: impl FnOnce(&mut Data)) {
    let mut n = TURNED_DOWN.lock().unwrap();
    f(&mut n.0);
    n.1 = Arc::new(Rules::of(&n.0));
    store::save("not-interested.json", &n.0);
}

/// What somebody turned down on another device of theirs is turned down here, too.
pub fn bring(v: &serde_json::Value) {
    let Ok(more) = serde_json::from_value::<Data>(v.clone()) else { return };
    change(|d| {
        for e in more.entries {
            if !d.entries.iter().any(|x| x.is(&e)) {
                d.entries.push(e);
            }
        }
        d.songs.extend(more.songs);
    });
}

/// One thing that was turned down on another device, or allowed again. (`name`: its kind and its key.)
pub fn one(name: &str, v: Option<&serde_json::Value>) {
    let is = |e: &Entry| format!("{}|{}", e.kind as u8, e.key.to_lowercase()) == name;
    let new = v.and_then(|v| serde_json::from_value::<Entry>(v.clone()).ok()).filter(|e| is(e));
    change(|d| {
        d.entries.retain(|e| !is(e));
        if let Some(e) = new {
            d.entries.insert(0, e);
        }
    });
}

/// All of it as it is now, and as it was before.
pub fn all() -> serde_json::Value {
    serde_json::to_value(&TURNED_DOWN.lock().unwrap().0).unwrap_or_default()
}

pub fn put_back(v: serde_json::Value) {
    change(|d| *d = serde_json::from_value(v).unwrap_or_default());
}

fn add(e: &Entry) {
    change(|d| {
        d.entries.retain(|x| !x.is(e));
        d.entries.insert(0, Entry { at_utc: store::now_iso(), ..e.clone() });
    });
}

fn remove(e: &Entry) {
    change(|d| {
        d.entries.retain(|x| !x.is(e));
        if !d.entries.iter().any(|x| x.kind == Not::Song && x.id.is_none()) {
            d.songs.clear(); // the last one from before there were entries
        }
    });
}

fn style_entry(artist: &str) -> Option<Entry> {
    style_of(artist).map(|s| Entry::new(Not::Style, s.into(), s, ""))
}

/// What can be turned down about a song: itself, everyone on it, its album, and its type of music if that's known.
fn about_song(s: &Track) -> Vec<Entry> {
    let mut out = vec![Entry { id: Some(s.key()), ..Entry::new(Not::Song, title_key(&s.title, &s.artist), &s.title, &s.artist) }];
    out.extend(split(&s.artist).iter().take(5).map(|a| Entry::new(Not::Artist, artist_key(a), a, "")));
    if !s.album.is_empty() && s.album != "YouTube" {
        out.push(Entry::new(Not::Album, album_key(&s.album, &s.artist), &s.album, s.primary_artist()));
    }
    out.extend(style_entry(&s.artist));
    out
}

fn about_tile(i: &Tile) -> Vec<Entry> {
    let mut out = Vec::new();
    match i.kind {
        TileKind::Track => return i.tracks.get(i.index).map(|s| about_song(s)).unwrap_or_default(),
        TileKind::Artist | TileKind::SpotArtist => {
            out.push(Entry::new(Not::Artist, artist_key(&i.title), &i.title, ""));
            out.extend(style_entry(&i.title));
        }
        TileKind::Album | TileKind::SpotAlbum | TileKind::Named => {
            let by = by_whom(i);
            out.push(Entry::new(Not::Album, album_key(&i.title, &by), &i.title, &by));
            out.extend(split(&by).iter().take(4).map(|a| Entry::new(Not::Artist, artist_key(a), a, "")));
            out.extend(style_entry(&by));
        }
        TileKind::Category => out.extend(match_style(&i.title).map(|s| Entry::new(Not::Style, s.into(), s, ""))),
        TileKind::Mix | TileKind::Playlist => out.push(Entry::new(Not::Tile, tile_key(i), &i.title, if i.kind == TileKind::Mix { "Mix" } else { "Playlist" })),
    }
    out
}

// ---------------------------------------------------------------- what the app does with it

impl App {
    fn not_menu(entries: Vec<Entry>) -> Option<Item> {
        (!entries.is_empty()).then(|| {
            Item::More(&icons::NOT_INTERESTED, t("Not Interested").into(), Box::new(move |_| {
                entries.into_iter().map(|e| Item::Do(e.icon(), e.shown().to_string(), Box::new(move |a: &mut App| a.not_interested(e)))).collect()
            }))
        })
    }

    pub fn not_song(&self, s: &Track) -> Option<Item> {
        // (Its type of music is looked up for the next time, if it isn't known.)
        let who = s.artist.clone();
        if style_of(&who).is_none() {
            std::thread::spawn(move || learn(&[who], 1));
        }
        App::not_menu(about_song(s))
    }

    pub fn not_tile(&self, i: &Tile) -> Option<Item> {
        App::not_menu(about_tile(i))
    }

    /// Everything that's picked leaves it out from now on, and what's on screen goes at once.
    pub fn not_interested(&mut self, e: Entry) {
        let before = self.home.clone();
        add(&e);
        if e.kind == Not::Style {
            self.set.taste.styles.remove(&e.key);
        }
        self.drop_turned_down();
        let name = e.shown().to_string();
        let said = match e.kind {
            Not::Song => tf("“{0}” won't be picked for you again", &[&name]),
            Not::Album => tf("Nothing from “{0}” will be picked for you", &[&name]),
            Not::Artist | Not::Style => tf("No more {0} in your picks", &[&name]),
            Not::Tile => tf("“{0}” won't show up again", &[&name]),
        };
        // An artist or a whole type of music leaves gaps: the mixes are filled up again, once you're done clicking.
        if matches!(e.kind, Not::Artist | Not::Style) {
            self.taste_changed = Some(Instant::now() + Duration::from_secs(7));
        }
        self.offer(&format!("{said}  ·  {}", t("Undo")), move |a| {
            a.home = before;
            a.allow_again(&e);
        });
    }

    pub fn allow_again(&mut self, e: &Entry) {
        remove(e);
        self.taste_changed = if matches!(e.kind, Not::Artist | Not::Style) { Some(Instant::now() + Duration::from_secs(4)) } else { None };
        self.arrange_explore();
        let name = e.shown().to_string();
        self.done(&if matches!(e.kind, Not::Artist | Not::Style) { tf("{0} can be picked again", &[&name]) } else { tf("“{0}” can be picked again", &[&name]) });
    }

    pub fn allow_all(&mut self) {
        change(|d| *d = Data::default());
        self.taste_changed = Some(Instant::now());
        self.arrange_explore();
        self.done(t("Everything can be picked for you again"));
    }

    /// "never", "less", "normal" or "more" of a type of music.
    pub fn style_state(&self, style: &str) -> String {
        if rules().style(Some(style)) { "never".into() } else { self.set.taste.styles.get(style).cloned().unwrap_or("normal".into()) }
    }

    pub fn set_style(&mut self, style: &str, state: &str) {
        self.set.taste.styles.remove(style);
        if matches!(state, "more" | "less") {
            self.set.taste.styles.insert(style.into(), state.into());
        }
        let e = Entry::new(Not::Style, style.into(), style, "");
        if state == "never" { add(&e) } else if rules().style(Some(style)) { remove(&e) }
        self.save_settings();
        self.taste_changed = Some(Instant::now());
    }

    fn drop_turned_down(&mut self) {
        self.drop_from_picks();
        self.drop_from_queue(&rules());
    }

    /// What was picked before somebody turned it down, or before it was known to be made with AI, goes.
    pub fn drop_from_picks(&mut self) {
        let r = rules();
        for s in self.home.sections.iter_mut().filter(|s| s.title != "Recently played") {
            s.items.retain(|i| !r.tile(i));
            for i in s.items.iter_mut().filter(|i| i.kind == TileKind::Mix) {
                i.tracks.retain(|s| !r.song(s) && !crate::ai::hides(s));
            }
        }
        self.home.sections.retain(|s| !s.items.is_empty());
        self.arrange_explore();
    }

    /// What share of what you play each type of music is, worked out in the background now and then.
    pub fn learn_styles(&mut self) {
        if self.styles_at.is_some_and(|a| a.elapsed() < Duration::from_secs(1200)) {
            return;
        }
        self.styles_at = Some(Instant::now());
        self.styles_busy = true;
        let (heard, liked) = (self.listening.clone(), self.liked.clone());
        let library: Vec<Song> = self.playlists.iter().flat_map(|p| &p.tracks).cloned().collect();
        let taste = self.set.taste.clone();
        let work = move || {
            let scores = crate::home::scores(&heard, &liked, &library, &taste);
            let mut top: Vec<(&String, &f64)> = scores.iter().filter(|s| *s.1 > 0.0).collect();
            top.sort_by(|a, b| b.1.total_cmp(a.1));
            learn(&top.iter().take(40).map(|a| a.0.clone()).collect::<Vec<_>>(), 40);
            let mut shares: HashMap<&'static str, f64> = HashMap::new();
            for (a, v) in top {
                if let Some(s) = style_of(a) {
                    *shares.entry(s).or_default() += v;
                }
            }
            let all = shares.values().sum::<f64>().max(1e-9);
            shares.values_mut().for_each(|v| *v /= all);
            shares
        };
        spawn(work, |app, shares| {
            app.style_shares = shares;
            app.styles_busy = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artists_come_apart_where_they_should() {
        let s = |a: &str| split(a).join("/");
        assert_eq!(s("Kanye West, JAY-Z & Frank Ocean"), "Kanye West/JAY-Z/Frank Ocean");
        assert_eq!(s("Tyler, The Creator, Lil Wayne"), "Tyler, The Creator/Lil Wayne");
        assert_eq!(s("Bob Marley & The Wailers"), "Bob Marley & The Wailers");
        assert_eq!(s("Ariana Grande & The Weeknd"), "Ariana Grande/The Weeknd");
        assert_eq!(s("Drake feat. Rihanna"), "Drake/Rihanna");
        assert_eq!(s("Simon & Garfunkel"), "Simon & Garfunkel");
    }

    #[test]
    fn keys_stay_the_same() {
        assert_eq!(title_key("Fluffing a Duck", "Kevin MacLeod"), "kevin macleod|fluffing a duck");
        assert_eq!(title_key("Jail (feat. X) - Remix", "Kanye West, JAY-Z"), "kanye west|jail");
        assert_eq!(album_key("Graduation (Deluxe Edition)", "Kanye West, T-Pain"), "kanye west|graduation");
        assert_eq!(album_key("Bound 2 - Single", "Kanye West"), "kanye west|bound 2");
    }

    #[test]
    fn rules_know_what_was_turned_down() {
        let d = Data { entries: vec![Entry::new(Not::Artist, "drake".into(), "Drake", ""), Entry::new(Not::Album, "kanye west|ye".into(), "ye", "Kanye West")], ..Default::default() };
        let r = Rules::of(&d);
        let song = |a: &str, t: &str, al: &str| Track { artist: a.into(), title: t.into(), album: al.into(), ..Default::default() };
        assert!(r.song(&song("Future & Drake", "x", "")));
        assert!(r.song(&song("Kanye West", "Yikes", "ye (Explicit)")));
        assert!(!r.song(&song("Kanye West", "Stronger", "Graduation")));
        let tile = |k, title: &str, sub: &str| Tile { kind: k, title: title.into(), subtitle: sub.into(), ..Default::default() };
        assert!(r.tile(&tile(TileKind::Artist, "Drake", "")));
        assert!(r.tile(&tile(TileKind::Album, "Scorpion", "Album · Drake · 2018")));
        assert!(!r.tile(&tile(TileKind::Album, "Donda", "Album · Kanye West · 2021")));
    }

    #[test]
    fn genres_have_a_type() {
        assert_eq!(match_style("Christian Rap"), Some("Gospel"));
        assert_eq!(match_style("R&B & soul"), Some("R&B and soul"));
        assert_eq!(match_style("Feel good"), None);
        assert_eq!(by_number("18"), Some("Hip-hop"));
    }
}
