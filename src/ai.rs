// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Which songs are made with AI. Yield doesn't guess: a song is when YouTube labels it so ("Made with AI", since October
//! 2026). YouTube is asked song by song, for nothing but the label, slowly and once: every answer is kept. Until it's this
//! song's turn, it counts as one if three others of the artist have the label and not a single one is known without it.
//! A list people keep by hand (assets/ai-artists.json) counts only when that's wanted: it can be wrong.

use crate::app::{App, post};
use crate::home::Taste;
use crate::lang::t;
use crate::model::*;
use crate::{net, store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

const FILE: &str = "ai-songs.json";
/// The list as it's now, for the ones that don't update Yield.
const LIST: &str = "https://raw.githubusercontent.com/YesD3v/Yield/main/assets/ai-artists.json";
/// YouTube Music's phone app is the one that gets the label.
const CLIENT: &str = "9.50.51";
const AGENT: &str = "com.google.android.apps.youtube.music/9.50.51 (Linux; U; Android 16) gzip";
const ONLY: &str = "currentVideoEndpoint.watchEndpoint.videoId,playerOverlays.playerOverlayRenderer.subtitleBadges.musicInlineBadgeRenderer(label,onTap.elementsCommand.showActionSheetCommand.sheetId)";
/// This many questions in this time at most: whoever asks YouTube too much is turned away, and then songs don't play.
const MOST: usize = 60;
const IN: Duration = Duration::from_secs(30 * 60);
/// Looked at again after so many days: YouTube still puts its labels on older songs.
const AGAIN: u16 = 30;
/// Songs without a label that are remembered.
const KEPT: usize = 6000;

/// Who says that a song is made with AI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Says {
    YouTube,
    /// It says so about the artist's other songs.
    Others,
    List,
}

impl Says {
    pub fn why(self) -> &'static str {
        t(match self {
            Says::YouTube => "Made with AI, says YouTube",
            Says::Others => "YouTube labels this artist's other songs as AI",
            Says::List => "On a list of artists who use AI",
        })
    }
}

/// A song YouTube has labeled, and whose it is.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Made {
    artist: Option<String>,
    name: String,
    album: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    made: HashMap<String, Made>,
    /// The ones without a label, and the day they were asked for. (As numbers: there are many.)
    not: HashMap<u64, u16>,
    /// How many of those each artist and each album has.
    none: HashMap<u64, u16>,
    /// What somebody said isn't: songs, and channels of artists.
    fine: HashSet<String>,
    artists: Vec<String>,
    /// The day the list was last fetched.
    listed: u16,
}

#[derive(Default)]
struct Known {
    kept: Kept,
    list: HashSet<u64>,
    /// How many labeled songs each artist and each album has, and artists by their name.
    all: HashMap<u64, u16>,
    names: HashMap<String, u16>,
}

/// (The same in every version of Yield: these are kept.)
fn key(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn today() -> u16 {
    (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 86_400) as u16
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct List {
    artists: Vec<String>,
}

impl Known {
    fn of(kept: Kept) -> Known {
        let mut k = Known { kept, ..Default::default() };
        let own: List;
        let list = if k.kept.artists.is_empty() {
            own = serde_json::from_str(include_str!("../assets/ai-artists.json")).unwrap_or_default();
            &own.artists
        } else {
            &k.kept.artists
        };
        k.list = list.iter().map(|s| key(s)).collect();
        for m in k.kept.made.values().cloned().collect::<Vec<_>>() {
            k.count(&m);
        }
        k
    }

    fn count(&mut self, m: &Made) {
        for a in m.artist.iter().chain(&m.album) {
            *self.all.entry(key(a)).or_default() += 1;
        }
        *self.names.entry(m.name.to_lowercase()).or_default() += 1;
    }

    /// Labeled songs of an artist or an album, and the ones without a label.
    fn songs(&self, id: &str) -> (u16, u16) {
        let k = key(id);
        (self.all.get(&k).copied().unwrap_or(0), self.kept.none.get(&k).copied().unwrap_or(0))
    }

    /// An album is, when all that's known of it is. (Of a single there's only one song.)
    fn album(&self, id: &str, single: bool) -> bool {
        let (yes, no) = self.songs(id);
        !self.kept.fine.contains(id) && yes >= if single { 1 } else { 2 } && no == 0
    }

    fn artist(&self, id: Option<&str>) -> Option<Says> {
        let id = id?;
        if self.kept.fine.contains(id) {
            return None;
        }
        // (One song without the label is enough, and the others only count for themselves.)
        if matches!(self.songs(id), (3.., 0)) {
            return Some(Says::Others);
        }
        self.listed(id)
    }

    fn listed(&self, id: &str) -> Option<Says> {
        (LISTED.load(Ordering::Relaxed) == 1 && self.list.contains(&key(id))).then_some(Says::List)
    }

    fn song(&self, t: &Track, video: Option<&str>) -> Option<Says> {
        if self.kept.fine.contains(&t.key()) || video.is_some_and(|v| self.kept.fine.contains(v)) || t.artist_id.as_deref().is_some_and(|a| self.kept.fine.contains(a)) {
            return None;
        }
        if self.kept.made.contains_key(video.unwrap_or(&t.key())) {
            return Some(Says::YouTube);
        }
        // YouTube was asked, and has no label for it: then nothing is concluded from others.
        if video.is_some_and(|v| self.kept.not.contains_key(&key(v))) {
            return t.artist_id.as_deref().and_then(|a| self.listed(a));
        }
        self.artist(t.artist_id.as_deref())
    }

    /// Whether YouTube has to be asked about this one: not when it's known, nor when the artist's songs have no labels.
    fn asks(&self, video: &str, artist: Option<&str>) -> bool {
        let none = artist.is_some_and(|a| matches!(self.songs(a), (0, 3..)));
        !none && !self.kept.made.contains_key(video) && self.kept.not.get(&key(video)).is_none_or(|day| today().saturating_sub(*day) >= AGAIN)
    }
}

static KNOWN: LazyLock<RwLock<Known>> = LazyLock::new(|| RwLock::new(Known::of(store::load(FILE))));
static HIDES: AtomicU8 = AtomicU8::new(0);
static TAGS: AtomicU8 = AtomicU8::new(0);
static LISTED: AtomicU8 = AtomicU8::new(0);

/// What's wanted, from the settings.
pub fn wants(s: &Taste) {
    HIDES.store(u8::from(s.ai_hide), Ordering::Relaxed);
    TAGS.store(u8::from(s.ai_tag), Ordering::Relaxed);
    LISTED.store(u8::from(s.ai_list), Ordering::Relaxed);
}

static ROUND: AtomicU32 = AtomicU32::new(0);

/// Another number as soon as something is known that wasn't.
pub fn round() -> u32 {
    ROUND.load(Ordering::Relaxed) * 4 + u32::from(LISTED.load(Ordering::Relaxed))
}

pub fn tags() -> bool {
    TAGS.load(Ordering::Relaxed) == 1
}

fn hides_any() -> bool {
    HIDES.load(Ordering::Relaxed) == 1
}

fn on() -> bool {
    hides_any() || tags()
}

fn video(t: &Track) -> Option<String> {
    t.youtube_id.clone().or_else(|| crate::yt::YT.known(t))
}

/// Who says that this song is made with AI, if anybody does.
pub fn says(t: &Track) -> Option<Says> {
    if t.local_path.is_some() {
        return None;
    }
    KNOWN.read().unwrap().song(t, video(t).as_deref())
}

/// The same, if songs made with AI are marked. The song is looked up for the next time if it isn't known.
pub fn tag(t: &Track) -> Option<Says> {
    if !tags() {
        return None;
    }
    look(t);
    says(t)
}

/// Whether it stays out of Search, Explore, Home, mixes and radio.
pub fn hides(t: &Track) -> bool {
    hides_any() && says(t).is_some()
}

/// Whether all that's known of an album is made with AI.
pub fn album(id: &str) -> Option<Says> {
    KNOWN.read().unwrap().album(id, false).then_some(Says::YouTube)
}

/// The same for an artist, an album or a song on a tile.
pub fn tile(i: &Tile) -> Option<Says> {
    if i.kind == TileKind::Track {
        return i.tracks.get(i.index).and_then(|s| says(s));
    }
    let k = KNOWN.read().unwrap();
    match i.kind {
        TileKind::Artist | TileKind::SpotArtist => k.artist(i.id.as_deref()),
        TileKind::Album | TileKind::SpotAlbum | TileKind::Named => {
            let by = if i.by.is_empty() { &i.subtitle } else { &i.by };
            let single = i.subtitle.contains("Single");
            let by = by.trim_start_matches("Album · ").trim_start_matches("Single · ").trim_start_matches("EP · ").split(" · ").next().unwrap_or("").to_lowercase();
            (i.id.as_ref().is_some_and(|a| k.album(a, single)) || k.names.get(&by).is_some_and(|n| *n >= 3)).then_some(Says::YouTube)
        }
        _ => None,
    }
}

pub fn hides_tile(i: &Tile) -> bool {
    hides_any() && tile(i).is_some()
}

pub fn tag_tile(i: &Tile) -> Option<Says> {
    if !tags() { None } else { tile(i) }
}

// ---------------------------------------------------------------- asking YouTube

struct Line {
    waiting: VecDeque<Track>,
    /// Asked for, or on the way, since Yield was started.
    seen: HashSet<u64>,
    /// When the last questions were.
    asked: VecDeque<Instant>,
    at_it: usize,
    /// YouTube said no: not before then.
    not_before: Option<Instant>,
}

static LINE: LazyLock<Mutex<Line>> = LazyLock::new(|| Mutex::new(Line { waiting: VecDeque::new(), seen: HashSet::new(), asked: VecDeque::new(), at_it: 0, not_before: None }));

impl Line {
    /// Whether anything may be asked now.
    fn open(&mut self) -> bool {
        while self.asked.front().is_some_and(|a| a.elapsed() > IN) {
            self.asked.pop_front();
        }
        self.asked.len() < MOST && self.not_before.is_none_or(|n| Instant::now() >= n) && net::allowed().is_ok()
    }
}

/// This song is on screen, plays or is about to: its label is asked for, if it isn't known.
pub fn look(t: &Track) {
    if !on() || t.local_path.is_some() {
        return;
    }
    let Some(v) = &t.youtube_id else {
        // (From another service: known once it was matched.)
        if let Some(v) = crate::yt::YT.known(t) {
            look(&Track { youtube_id: Some(v), ..t.clone() });
        }
        return;
    };
    let mut line = LINE.lock().unwrap();
    if line.seen.contains(&key(v)) || !line.open() {
        return;
    }
    if !line.seen.insert(key(v)) || !KNOWN.read().unwrap().asks(v, t.artist_id.as_deref()) {
        return;
    }
    // The newest first: that's what is being looked at.
    line.waiting.push_front(t.clone());
    if let Some(old) = (line.waiting.len() > 80).then(|| line.waiting.pop_back()).flatten() {
        line.seen.remove(&key(old.youtube_id.as_deref().unwrap_or("")));
    }
    if line.at_it < 3 {
        line.at_it += 1;
        drop(line);
        std::thread::spawn(work);
    }
}

/// Lets go of what's still waiting, for another time.
fn give_up(line: &mut Line) {
    for t in std::mem::take(&mut line.waiting) {
        line.seen.remove(&key(t.youtube_id.as_deref().unwrap_or("")));
    }
    line.at_it -= 1;
}

fn work() {
    fresh_list();
    let mut found = false;
    loop {
        let t = {
            let mut line = LINE.lock().unwrap();
            if !line.open() {
                break give_up(&mut line);
            }
            let Some(t) = line.waiting.pop_front() else {
                line.at_it -= 1;
                break;
            };
            line.asked.push_back(Instant::now());
            t
        };
        let v = t.youtube_id.clone().unwrap_or_default();
        match ask(&v) {
            Ok(made) => found |= learn(&t, &v, made),
            Err(e) => {
                let mut line = LINE.lock().unwrap();
                if matches!(e, net::Error::Status(403 | 429)) {
                    line.not_before = Some(Instant::now() + Duration::from_secs(3600));
                    store::log(&format!("ai: YouTube won't say more for now: {e}"));
                    break give_up(&mut line);
                }
            }
        }
        if found {
            found = false;
            post(|app| app.ai_found());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    KEEP.lock().unwrap().get_or_insert_with(Instant::now);
    post(|_| save_soon());
}

static KEEP: Mutex<Option<Instant>> = Mutex::new(None);

fn save_soon() {
    if KEEP.lock().unwrap().take().is_some() {
        std::thread::spawn(|| store::save(FILE, &KNOWN.read().unwrap().kept));
    }
}

/// Whether YouTube labels a video as made with AI.
fn ask(video: &str) -> net::Result<bool> {
    let body = json!({"videoId": video, "isAudioOnly": true, "context": {"client": {"clientName": "ANDROID_MUSIC", "clientVersion": CLIENT, "androidSdkVersion": 36, "osName": "Android", "osVersion": "16", "hl": "en", "gl": "US"}}});
    let v = net::youtube("music.youtube.com", "next", &body, &[("User-Agent", AGENT), ("X-Goog-FieldMask", ONLY)])?;
    read(&v, video).ok_or(net::Error::Other("no word about this song".into()))
}

/// What the answer says, if it's one about this video.
fn read(v: &Value, video: &str) -> Option<bool> {
    if v.pointer("/currentVideoEndpoint/watchEndpoint/videoId")?.as_str()? != video {
        return None;
    }
    let badges = v.pointer("/playerOverlays/playerOverlayRenderer/subtitleBadges").and_then(Value::as_array);
    Some(badges.into_iter().flatten().any(|b| {
        let b = &b["musicInlineBadgeRenderer"];
        b.pointer("/onTap/elementsCommand/showActionSheetCommand/sheetId").and_then(Value::as_str) == Some("ai_label") || b.pointer("/label/runs/0/text").and_then(Value::as_str) == Some("AI")
    }))
}

/// Remembers an answer. True if there's something to hide or to mark now.
fn learn(t: &Track, video: &str, made: bool) -> bool {
    let mut k = KNOWN.write().unwrap();
    if made {
        let m = Made { artist: t.artist_id.clone(), name: t.primary_artist().into(), album: t.album_id.clone() };
        k.kept.not.remove(&key(video));
        if k.kept.made.insert(video.into(), m.clone()).is_none() {
            k.count(&m);
        }
        return true;
    }
    if k.kept.not.len() >= KEPT {
        let mut days: Vec<u16> = k.kept.not.values().copied().collect();
        days.sort_unstable();
        let old = days[KEPT / 4];
        k.kept.not.retain(|_, d| *d > old);
    }
    // (Asked for again after a month, it isn't counted twice.)
    if k.kept.not.insert(key(video), today()).is_none() {
        for a in t.artist_id.iter().chain(&t.album_id) {
            *k.kept.none.entry(key(a)).or_default() += 1;
        }
    }
    false
}

/// (For pictures: these are made with AI, whatever anybody says. It isn't kept.)
pub fn pretend(t: &Track) {
    let v = video(t).unwrap_or_else(|| t.key());
    LINE.lock().unwrap().seen.insert(key(&v));
    let m = Made { artist: None, name: String::new(), album: t.album_id.clone() };
    let mut k = KNOWN.write().unwrap();
    k.count(&m);
    k.kept.made.insert(v, m);
}

/// Somebody knows better: this one isn't made with AI.
pub fn fine(what: &str, is: bool) {
    let mut k = KNOWN.write().unwrap();
    if is { k.kept.fine.insert(what.into()); } else { k.kept.fine.remove(what); }
    store::save(FILE, &k.kept);
    ROUND.fetch_add(1, Ordering::Relaxed);
}

/// Once a week the list is fetched again, if it's wanted.
fn fresh_list() {
    if LISTED.load(Ordering::Relaxed) == 0 || today().saturating_sub(KNOWN.read().unwrap().kept.listed) < 7 {
        return;
    }
    std::thread::spawn(|| {
        let Ok(new) = net::get_text(LIST, &[]).and_then(|s| serde_json::from_str::<List>(&s).map_err(|e| net::Error::Other(e.to_string()))) else { return };
        let right = |l: &[String]| l.len() < 100_000 && l.iter().all(|s| s.len() == 24 && s.starts_with("UC"));
        let mut k = KNOWN.write().unwrap();
        k.kept.listed = today();
        if !new.artists.is_empty() && right(&new.artists) {
            k.kept.artists = new.artists;
            let kept = std::mem::take(&mut k.kept);
            *k = Known::of(kept);
        }
        store::save(FILE, &k.kept);
    });
}

impl App {
    /// YouTube says that something on screen is made with AI: it leaves what's picked for you.
    pub fn ai_found(&mut self) {
        ROUND.fetch_add(1, Ordering::Relaxed);
        if hides_any() {
            self.drop_from_picks();
            self.drop_from_queue(&crate::taste::rules());
        }
    }

    /// The settings about AI changed.
    pub fn ai_changed(&mut self) {
        wants(&self.set.taste);
        self.drop_from_picks();
    }

    /// "Remove the AI tag", in a song's menu.
    pub fn not_ai(&mut self, s: &Song) {
        // The artist, if it's about all of theirs; else only the song.
        let what = match says(s) {
            Some(Says::YouTube) if video(s).is_some_and(|v| KNOWN.read().unwrap().kept.made.contains_key(&v)) => video(s).unwrap_or_else(|| s.key()),
            _ => s.artist_id.clone().unwrap_or_else(|| s.key()),
        };
        fine(&what, true);
        self.offer(&format!("{}  ·  {}", t("The AI tag is gone"), t("Undo")), move |_| fine(&what, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(video: &str, artist: &str) -> Track {
        Track { title: "A song".into(), artist: format!("Name of {artist}"), youtube_id: Some(video.into()), artist_id: Some(artist.into()), album_id: Some(format!("album of {artist}")), ..Default::default() }
    }

    #[test]
    fn what_youtube_says() {
        let of = |badges: Value| json!({"currentVideoEndpoint": {"watchEndpoint": {"videoId": "RyVRsPHyXfw"}}, "playerOverlays": {"playerOverlayRenderer": badges}});
        let ai = of(json!({"subtitleBadges": [{"musicInlineBadgeRenderer": {"label": {"runs": [{"text": "AI"}]}}}]}));
        assert_eq!(read(&ai, "RyVRsPHyXfw"), Some(true));
        let other = of(json!({"subtitleBadges": [{"musicInlineBadgeRenderer": {"onTap": {"elementsCommand": {"showActionSheetCommand": {"sheetId": "ai_label"}}}, "label": {"runs": [{"text": "KI"}]}}}]}));
        assert_eq!(read(&other, "RyVRsPHyXfw"), Some(true));
        assert_eq!(read(&of(json!({})), "RyVRsPHyXfw"), Some(false));
        assert_eq!(read(&of(json!({"subtitleBadges": [{"musicInlineBadgeRenderer": {"label": {"runs": [{"text": "E"}]}}}]})), "RyVRsPHyXfw"), Some(false));
        // Another song, or nothing: that's no answer, and never "not AI".
        assert_eq!(read(&ai, "J7p4bzqLvCw"), None);
        assert_eq!(read(&json!({}), "RyVRsPHyXfw"), None);
    }

    #[test]
    fn who_counts() {
        let mut k = Known::of(Kept { artists: vec!["UClisted".into()], ..Default::default() });
        // The list only counts when it's wanted.
        assert_eq!(k.song(&song("v0", "UClisted"), Some("v0")), None);
        LISTED.store(1, Ordering::Relaxed);
        assert_eq!(k.song(&song("v0", "UClisted"), Some("v0")), Some(Says::List));
        LISTED.store(0, Ordering::Relaxed);
        assert_eq!(k.song(&song("v0", "UChuman"), Some("v0")), None);
        // One or two songs with a label are only these songs. From three on it's the artist.
        for (n, v) in ["a", "b", "c"].into_iter().enumerate() {
            let m = Made { artist: Some("UCband".into()), name: "The Band".into(), album: Some("MPalbum".into()) };
            k.kept.made.insert(v.into(), m.clone());
            k.count(&m);
            assert_eq!(k.song(&song(v, "UCband"), Some(v)), Some(Says::YouTube));
            assert_eq!(k.song(&song("z", "UCband"), Some("z")), (n == 2).then_some(Says::Others));
        }
        // YouTube has no label for this one: then it isn't, whatever the others are.
        k.kept.not.insert(key("z"), today());
        assert_eq!(k.song(&song("z", "UCband"), Some("z")), None);
        // Somebody who tried it once or twice among many songs isn't one.
        k.all.insert(key("UCtries"), 3);
        for (no, is) in [(9, false), (1, false), (0, true), (2, false)] {
            k.kept.none.insert(key("UCtries"), no);
            assert_eq!(k.artist(Some("UCtries")).is_some(), is);
        }
        // An album with one such song isn't, with two and none without it is. A single has only one.
        assert!(k.album("MPalbum", false) && !k.album("MPother", true));
        k.all.insert(key("MPone"), 1);
        assert!(!k.album("MPone", false) && k.album("MPone", true));
        // How many had no label is still known after a restart.
        let again: Kept = serde_json::from_str(&serde_json::to_string(&k.kept).unwrap()).unwrap();
        let again = Known::of(again);
        assert_eq!((again.songs("UCtries").1, again.songs("UCband").0, again.album("MPalbum", false)), (2, 3, true));
        // What somebody said isn't, isn't.
        k.kept.fine.insert("UCband".into());
        assert_eq!(k.song(&song("a", "UCband"), Some("a")), None);
    }

    #[test]
    fn what_is_asked() {
        let mut k = Known::default();
        assert!(k.asks("v", Some("UCa")));
        k.kept.not.insert(key("v"), today());
        assert!(!k.asks("v", Some("UCa")));
        k.kept.not.insert(key("v"), today() - AGAIN);
        assert!(k.asks("v", Some("UCa")));
        // Three songs without a label: the others of that artist needn't be asked for.
        k.kept.none.insert(key("UCa"), 3);
        assert!(!k.asks("w", Some("UCa")) && k.asks("w", Some("UCb")) && k.asks("w", None));
    }

    #[test]
    fn the_list_is_right() {
        let l: List = serde_json::from_str(include_str!("../assets/ai-artists.json")).unwrap();
        assert!(l.artists.len() > 700 && l.artists.iter().all(|s| s.len() == 24 && s.starts_with("UC")));
    }
}
