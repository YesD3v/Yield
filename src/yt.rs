// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Finds a song on YouTube and streams its audio into memory.
//!
//! YouTube gives everyone who asks a "visitor" id, and refuses the audio of about half of them: the addresses look
//! normal, but answer 403. So a visitor is tried on the end of the one file that's needed, swapped when it's
//! refused, and kept while it works (what's tried when none does is in `lookup`). YouTube's iPhone app gets the same
//! file's address much quicker, but that one only serves the first minute: both are asked at once, the song starts on
//! the quick one, and the rest comes from the other.

use crate::lookup::{self, Client, Way};
use crate::manners::{Looked, Manners};
use crate::model::{Song, Track, clean_title, squash};
use crate::net::{self, AGENT, Error, Result, find_all};
use crate::store;
use crate::ytm;
use serde_json::{Value, json};
use crate::lang::{t as t_, tf};
use std::collections::HashMap;
use std::fs::File;
use std::hash::Hash;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const SITE: &str = "www.youtube.com";
const VISITOR_AGENT: &str = "com.google.android.youtube/20.10.38 (Linux; U; ANDROID 11) gzip";
const QUICK_AGENT: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

// ---------------------------------------------------------------- work shared by whoever asks for it

type Slot<V> = Arc<(Mutex<Option<Result<V>>>, Condvar)>;

/// One answer per key: asked for twice, it's worked out once. Failures aren't remembered.
struct Once<K, V> {
    slots: Mutex<HashMap<K, (Slot<V>, Instant)>>,
    life: Duration,
}

impl<K: Hash + Eq + Clone, V: Clone> Once<K, V> {
    fn new(life: Duration) -> Self {
        Once { slots: Mutex::new(HashMap::new()), life }
    }

    fn get(&self, key: &K, work: impl FnOnce() -> Result<V>) -> Result<V> {
        let (slot, mine) = {
            let mut slots = self.slots.lock().unwrap();
            if slots.len() > 60 {
                // (What's still being worked out is somebody's who waits.)
                let mut ages: Vec<_> = slots.values().map(|(_, at)| *at).collect();
                ages.sort();
                let old = ages[ages.len() - 40];
                slots.retain(|_, (s, at)| at.elapsed() < self.life && *at >= old || s.0.try_lock().map_or(true, |a| a.is_none()));
            }
            match slots.get(key) {
                Some((s, at)) if at.elapsed() < self.life => (s.clone(), false),
                _ => {
                    let s: Slot<V> = Arc::new((Mutex::new(None), Condvar::new()));
                    slots.insert(key.clone(), (s.clone(), Instant::now()));
                    (s, true)
                }
            }
        };
        if mine {
            let answer = work();
            if answer.is_err() {
                self.forget(key);
            }
            *slot.0.lock().unwrap() = Some(answer.clone());
            slot.1.notify_all();
            return answer;
        }
        let mut answer = slot.0.lock().unwrap();
        while answer.is_none() {
            answer = slot.1.wait(answer).unwrap();
        }
        answer.clone().unwrap()
    }

    /// The answer is this now.
    fn put(&self, key: &K, answer: V) {
        self.put_from(key, answer, Duration::ZERO);
    }

    /// It has been this for so long already.
    fn put_from(&self, key: &K, answer: V, old: Duration) {
        let s: Slot<V> = Arc::new((Mutex::new(Some(Ok(answer))), Condvar::new()));
        // (A PC that was only just started doesn't know a time that long ago.)
        if let Some(at) = Instant::now().checked_sub(old) {
            self.slots.lock().unwrap().insert(key.clone(), (s, at));
        }
    }

    /// The answer, if it's there already.
    fn known(&self, key: &K) -> Option<V> {
        let slots = self.slots.lock().unwrap();
        let (s, at) = slots.get(key)?;
        let answer = s.0.try_lock().ok()?;
        answer.as_ref().filter(|_| at.elapsed() < self.life)?.clone().ok()
    }

    fn forget(&self, key: &K) {
        self.slots.lock().unwrap().remove(key);
    }

    fn clear(&self) {
        self.slots.lock().unwrap().clear();
    }
}

// ---------------------------------------------------------------- a song on its way in

struct Filling {
    /// Where it goes as it comes in, and how much of it is in there. (With the cache off nothing is written anywhere: then
    /// it's in `data`.)
    file: Option<Arc<File>>,
    written: u64,
    data: Vec<u8>,
    failed: Option<Error>,
}

impl Filling {
    fn have(&self) -> u64 {
        self.written + self.data.len() as u64
    }
}

/// A song's file while it downloads, and after. It never is in memory as a whole: skipping through ten songs would mean
/// ten of them. A reader that gets ahead of the download waits for it.
pub struct Buffer {
    pub id: String,
    pub length: u64,
    pub extension: &'static str,
    pub seconds: f64,
    state: Mutex<Filling>,
    more: Condvar,
    speed: AtomicU64,
    /// When it was asked for.
    since: Instant,
}

impl Buffer {
    fn new(id: &str, length: u64, extension: &'static str, seconds: f64) -> Arc<Self> {
        Self::into_file(id, length, extension, seconds, crate::place::wants(1).then(crate::place::aside).flatten())
    }

    fn into_file(id: &str, length: u64, extension: &'static str, seconds: f64, file: Option<File>) -> Arc<Self> {
        let seconds = if seconds > 1.0 { seconds } else { length as f64 / 16000.0 };
        let data = Vec::with_capacity(if file.is_some() { 0 } else { length as usize });
        Arc::new(Buffer {
            id: id.into(),
            length,
            extension,
            seconds,
            state: Mutex::new(Filling { file: file.map(Arc::new), written: 0, data, failed: None }),
            more: Condvar::new(),
            speed: AtomicU64::new(0),
            since: Instant::now(),
        })
    }

    pub fn available(&self) -> u64 {
        self.state.lock().unwrap().have()
    }

    pub fn complete(&self) -> bool {
        self.available() >= self.length
    }

    pub fn failed(&self) -> Option<Error> {
        self.state.lock().unwrap().failed.clone()
    }

    fn per_second(&self) -> f64 {
        self.length as f64 / self.seconds
    }

    /// It's all in, and in this file too: it's read from there from now on.
    fn settle(&self, file: File) {
        if file.metadata().is_ok_and(|m| m.len() == self.length) {
            let mut s = self.state.lock().unwrap();
            (s.file, s.written, s.data) = (Some(Arc::new(file)), self.length, Vec::new());
        }
    }

    /// (Only the thread that downloads it does this.)
    fn append(&self, bytes: &[u8]) {
        let (file, at) = {
            let s = self.state.lock().unwrap();
            (s.file.clone(), s.have())
        };
        let bytes = &bytes[..bytes.len().min((self.length - at) as usize)];
        if bytes.is_empty() {
            return;
        }
        // Nobody who reads it has to wait for the disk.
        let written = file.as_ref().is_some_and(|f| crate::place::write_at(f, bytes, at).is_ok());
        let mut s = self.state.lock().unwrap();
        if written {
            s.written += bytes.len() as u64;
        } else {
            if let Some(f) = s.file.take() {
                // The disk is full, say. The rest stays in memory, with what came before it.
                let mut before = vec![0; at as usize];
                if let Err(e) = read_whole(&f, &mut before) {
                    s.file = Some(f);
                    s.failed.get_or_insert(e.into());
                    self.more.notify_all();
                    return;
                }
                (s.data, s.written) = (before, 0);
            }
            s.data.extend_from_slice(bytes);
        }
        self.more.notify_all();
    }

    fn fail(&self, e: Error) {
        self.state.lock().unwrap().failed.get_or_insert(e);
        self.more.notify_all();
    }

    /// Enough is in to start, and at this speed the rest arrives before the music needs it. A slow connection
    /// builds up a lead first, but not for long.
    fn can_start(&self, waited: Duration) -> bool {
        let have = self.available() as f64;
        if have >= self.length as f64 {
            return true;
        }
        if have < (32.0 * 1024.0f64).max(self.per_second() * 2.0) {
            return false;
        }
        let speed = f64::from_bits(self.speed.load(Ordering::Relaxed));
        let lasts = speed > 0.0 && (self.length as f64 - have) / (speed * 0.8) <= self.seconds;
        lasts || waited > Duration::from_secs(6) && have >= self.per_second() * 5.0
    }

    /// Writes what's in of it to another file, a piece at a time.
    pub fn copy_to(&self, to: &mut File) -> io::Result<()> {
        let s = self.state.lock().unwrap();
        let Some(f) = s.file.clone() else { return to.write_all(&s.data) };
        let have = s.have();
        drop(s);
        let (mut piece, mut at) = (vec![0; 64 * 1024], 0);
        while at < have {
            let n = piece.len().min((have - at) as usize);
            read_part(&f, &mut piece[..n], at)?;
            to.write_all(&piece[..n])?;
            at += n as u64;
        }
        Ok(())
    }

    /// Waits until it's all in.
    pub fn wait(&self) -> Result<()> {
        while !self.complete() {
            if let Some(e) = self.failed() {
                return Err(e);
            }
            let s = self.state.lock().unwrap();
            drop(self.more.wait_timeout(s, Duration::from_millis(200)).unwrap());
        }
        Ok(())
    }

    pub fn reader(self: &Arc<Self>, closed: Arc<AtomicBool>) -> Reader {
        Reader { song: self.clone(), at: 0, closed, near: (0, vec![]) }
    }
}

/// All of `to`, from this place in the file.
fn read_part(f: &File, to: &mut [u8], at: u64) -> io::Result<()> {
    let mut have = 0;
    while have < to.len() {
        match crate::place::read_at(f, &mut to[have..], at + have as u64)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => have += n,
        }
    }
    Ok(())
}

fn read_whole(f: &File, to: &mut [u8]) -> io::Result<()> {
    read_part(f, to, 0)
}

pub struct Reader {
    song: Arc<Buffer>,
    at: u64,
    closed: Arc<AtomicBool>,
    /// A piece of the file, and where it's from: it isn't asked for every few bytes.
    near: (u64, Vec<u8>),
}

impl Reader {
    pub fn length(&self) -> u64 {
        self.song.length
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.song.length || out.is_empty() {
            return Ok(0);
        }
        let mut s = self.song.state.lock().unwrap();
        let since = Instant::now();
        while s.have() <= self.at {
            if self.closed.load(Ordering::Relaxed) {
                return Err(io::Error::other("closed"));
            }
            if let Some(e) = &s.failed {
                return Err(io::Error::other(e.to_string()));
            }
            if since.elapsed() > Duration::from_secs(300) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            s = self.song.more.wait_timeout(s, Duration::from_millis(100)).unwrap().0;
        }
        if let Some(f) = s.file.clone() {
            let more = s.have() - self.at;
            drop(s);
            let (start, piece) = &mut self.near;
            if !(*start..*start + piece.len() as u64).contains(&self.at) {
                piece.resize(more.min(64 * 1024) as usize, 0);
                let n = crate::place::read_at(&f, piece, self.at);
                piece.truncate(*n.as_ref().unwrap_or(&0));
                *start = self.at;
                if n? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            let from = (self.at - *start) as usize;
            let n = out.len().min(piece.len() - from);
            out[..n].copy_from_slice(&piece[from..from + n]);
            self.at += n as u64;
            return Ok(n);
        }
        let from = self.at as usize;
        let n = out.len().min(s.data.len() - from);
        out[..n].copy_from_slice(&s.data[from..from + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(n) => self.at as i64 + n,
            SeekFrom::End(n) => self.song.length as i64 + n,
        };
        self.at = at.clamp(0, self.song.length as i64) as u64;
        Ok(self.at)
    }
}

// ---------------------------------------------------------------- finding the audio

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stream {
    url: String,
    /// As whom it was asked for, and has to be fetched.
    #[serde(skip)]
    agent: &'static str,
    itag: u64,
    mp4: bool,
    bitrate: u64,
    length: u64,
    seconds: f64,
}

impl Stream {
    /// The audio files in an answer.
    pub fn all(v: &Value, agent: &'static str) -> Vec<Stream> {
        let formats = v.pointer("/streamingData/adaptiveFormats").and_then(Value::as_array);
        let read = |f: &Value| {
            let mime = text(f, "/mimeType")?;
            // Not the loudness-normalized twins, nor dubbed versions.
            if !mime.starts_with("audio/") || f["isDrc"] == true || f.pointer("/audioTrack/audioIsDefault") == Some(&Value::Bool(false)) {
                return None;
            }
            Some(Stream {
                url: text(f, "/url")?.into(),
                agent,
                itag: f["itag"].as_u64()?,
                mp4: mime.starts_with("audio/mp4"),
                bitrate: f["bitrate"].as_u64().unwrap_or(0),
                length: text(f, "/contentLength")?.parse().ok().filter(|n| *n > 0)?,
                seconds: text(f, "/approxDurationMs").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) / 1000.0,
            })
        };
        formats.into_iter().flatten().filter_map(read).collect()
    }

    fn extension(&self) -> &'static str {
        if self.mp4 { "m4a" } else { "webm" }
    }
}

/// One of the pictures' files of a video, without sound, in pieces of a few seconds.
#[derive(Clone, Debug)]
pub struct Moving {
    pub url: String,
    pub height: u64,
    pub length: u64,
    pub seconds: f64,
    /// Where the list of its pieces ends in the file.
    pub index: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    High = 0,
    Normal = 1,
    Saver = 2,
}

/// What a song plays from.
#[derive(Clone)]
pub enum Source {
    File(String),
    Memory(Arc<Buffer>),
}

pub struct YouTube {
    visitor: Mutex<Option<String>>,
    /// Since when the usual way to a file is refused.
    refused: Mutex<Option<Instant>>,
    /// How much YouTube is asked, and when not at all.
    manners: Mutex<Manners>,
    looked: Mutex<Looked>,
    streams: Once<String, Vec<Stream>>,
    quick: Once<String, Option<Stream>>,
    /// The pictures of the videos in `streams`.
    moving: Mutex<HashMap<String, Vec<Moving>>>,
    buffers: Once<String, Arc<Buffer>>,
    matching: Once<String, String>,
    matches: Mutex<HashMap<String, String>>,
    /// Uploads picked by hand, by song key.
    pub picked: Mutex<HashMap<String, String>>,
    loudness: Mutex<HashMap<String, f64>>,
    quality: AtomicUsize,
    speed: AtomicU64,
    keep: Mutex<Vec<String>>,
    /// When that was last said, and which songs are being downloaded to stay (and by how many).
    told: Mutex<Option<Instant>>,
    held: Mutex<HashMap<String, usize>>,
    warming: AtomicUsize,
    /// The last time songs were refused it was a sign-in that YouTube wanted.
    signs: AtomicBool,
}

pub static YT: LazyLock<YouTube> = LazyLock::new(|| YouTube {
    visitor: Mutex::new(kept_visitor()),
    refused: Mutex::new(None),
    manners: Mutex::new(Manners::default()),
    looked: Mutex::new(Looked::default()),
    streams: kept_links(),
    quick: Once::new(Duration::from_secs(3600)),
    moving: Mutex::new(HashMap::new()),
    buffers: Once::new(Duration::from_secs(24 * 3600)),
    matching: Once::new(Duration::from_secs(1)),
    matches: Mutex::new(store::load("matches-v4.json")),
    picked: Mutex::new(store::load("picked.json")),
    loudness: Mutex::new(store::load("loudness.json")),
    quality: AtomicUsize::new(Quality::Normal as usize),
    speed: AtomicU64::new(0),
    keep: Mutex::new(Vec::new()),
    told: Mutex::new(None),
    held: Mutex::new(HashMap::new()),
    warming: AtomicUsize::new(0),
    signs: AtomicBool::new(false),
});

const SKIPPED: &str = "skipped";

/// How long a file's address works, on the safe side.
const LINK: i64 = 4 * 3600;
const LINKS: &str = "links.json";
const VISITOR: &str = "visitor.json";

/// Where songs' files are, kept for the next start: whoever starts Yield again doesn't have to ask for the same songs again.
#[derive(serde::Serialize, serde::Deserialize)]
struct Link {
    id: String,
    at: i64,
    who: Client,
    audio: Vec<Stream>,
}

fn kept_links() -> Once<String, Vec<Stream>> {
    let once = Once::new(Duration::from_secs(LINK as u64));
    let now = store::now_secs();
    for l in store::load::<Vec<Link>>(LINKS).into_iter().filter(|l| (0..LINK - 600).contains(&(now - l.at))) {
        let audio = l.audio.into_iter().map(|s| Stream { agent: l.who.agent(), ..s }).collect();
        once.put_from(&l.id, audio, Duration::from_secs((now - l.at) as u64));
    }
    once
}

/// The visitor that worked the last time. (A new one with every start would look like a lot of people.)
fn kept_visitor() -> Option<String> {
    let (at, v): (i64, String) = store::load(VISITOR);
    (!v.is_empty() && (0..7 * 24 * 3600).contains(&(store::now_secs() - at))).then_some(v)
}

fn text<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    v.pointer(path).and_then(Value::as_str)
}

impl YouTube {
    pub fn set_quality(&self, q: Quality) {
        if self.quality.swap(q as usize, Ordering::Relaxed) != q as usize {
            self.streams.clear();
            self.quick.clear();
            self.buffers.clear();
        }
    }

    /// Whether as little as possible should be downloaded.
    pub fn saves(&self) -> bool {
        self.quality.load(Ordering::Relaxed) == Quality::Saver as usize
    }

    pub fn loudness_of(&self, id: &str) -> Option<f64> {
        self.loudness.lock().unwrap().get(id).copied()
    }

    /// YouTube measures every song: kept, for playing them all at the same loudness.
    fn learn_loudness(&self, id: &str, v: &Value) {
        let exact = v.pointer("/playerConfig/audioConfig/trackAbsoluteLoudnessLkfs").and_then(Value::as_f64);
        let over = v.pointer("/playerConfig/audioConfig/loudnessDb").and_then(Value::as_f64).map(|d| d - 14.0);
        if let Some(l) = exact.or(over) {
            let mut all = self.loudness.lock().unwrap();
            if all.insert(id.into(), l).is_none() {
                store::save("loudness.json", &*all);
            }
        }
    }

    /// A new visitor. Where they usually come from can refuse too: then there's YouTube's own service for them.
    fn new_visitor() -> Result<String> {
        let usual = if net::detoured() { Err(Error::Status(403)) } else { net::refuses("visitor").and_then(|_| net::refuses(SITE)).and_then(|_| Self::visitor_from_page()) };
        let Err(Error::Status(_) | Error::Other(_)) = usual else { return usual };
        let body = json!({"context": net::website("WEB")});
        let v = net::refuses("visitor").and_then(|_| net::youtube(SITE, "visitor_id", &body, &[("Origin", "https://www.youtube.com")]))?;
        text(&v, "/responseContext/visitorData").filter(|id| !id.is_empty()).map_or(usual, |id| Ok(id.into()))
    }

    fn visitor_from_page() -> Result<String> {
        let text = net::get_text("https://www.youtube.com/sw.js_data", &[("User-Agent", VISITOR_AGENT), ("Accept", "application/json")])?;
        let v: Value = serde_json::from_str(text.strip_prefix(")]}'").unwrap_or(&text)).map_err(|e| Error::Other(e.to_string()))?;
        match v.pointer("/0/2/0/0/13").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => Ok(id.into()),
            _ => net::other("YouTube's visitor data looks different"),
        }
    }

    /// The files with H.264 in them: every system can read that.
    fn read_moving(v: &Value) -> Vec<Moving> {
        let read = |f: &Value| {
            let mime = text(f, "/mimeType").filter(|m| m.starts_with("video/mp4") && m.contains("avc1"))?;
            debug_assert!(!mime.is_empty());
            Some(Moving {
                url: text(f, "/url")?.into(),
                height: f["height"].as_u64()?,
                length: text(f, "/contentLength")?.parse().ok()?,
                seconds: text(f, "/approxDurationMs").and_then(|s| s.parse::<f64>().ok())? / 1000.0,
                index: text(f, "/indexRange/end")?.parse().ok()?,
            })
        };
        v.pointer("/streamingData/adaptiveFormats").and_then(Value::as_array).into_iter().flatten().filter_map(read).collect()
    }

    /// The pictures of a video, at addresses that work.
    pub fn moving(&self, id: &str) -> Result<Vec<Moving>> {
        self.streams(id)?;
        if let Some(m) = self.moving.lock().unwrap().get(id) {
            return Ok(m.clone());
        }
        self.streams.forget(&id.to_string());
        self.streams(id)?;
        Ok(self.moving.lock().unwrap().get(id).cloned().unwrap_or_default())
    }

    /// Whether anything moves in a video: a cover that's shown all along takes next to nothing.
    pub fn moves(&self, id: &str) -> Result<bool> {
        let all = self.moving(id)?;
        let small = all.iter().filter(|m| m.height >= 240).min_by_key(|m| m.height);
        Ok(small.is_some_and(|m| m.seconds > 20.0 && m.length as f64 * 8.0 / m.seconds > m.height as f64 * 260.0))
    }

    /// The addresses of a video don't work any more.
    pub fn forget(&self, id: &str) {
        self.streams.forget(&id.to_string());
        self.moving.lock().unwrap().remove(id);
    }

    /// Some of a file, from one byte up to another.
    pub fn piece(&self, url: &str, from: u64, to: u64) -> Result<Vec<u8>> {
        net::allowed()?;
        let mut resp = AGENT.get(url).header("User-Agent", Client::Vision.agent()).header("Range", format!("bytes={from}-{to}")).call()?;
        let status = resp.status().as_u16();
        if status != 206 {
            return Err(Error::Status(status));
        }
        let want = (to - from + 1) as usize;
        let mut out = Vec::with_capacity(want);
        resp.body_mut().as_reader().take(want as u64).read_to_end(&mut out)?;
        if out.len() < want { Err(Error::Down("only some of it came".into())) } else { Ok(out) }
    }

    /// Whether a song would play: where its files are is asked anew, and the start of one is fetched. Says what it is.
    pub fn try_out(&self, id: &str) -> Result<String> {
        self.streams.forget(&id.to_string());
        let all = self.streams(id)?;
        let s = all.iter().find(|s| s.itag == 140).or(all.first()).ok_or(Error::Other("no audio for this video".into()))?;
        self.piece(&s.url, 0, 2047)?;
        Ok(format!("itag {}, {} kbps", s.itag, s.bitrate / 1000))
    }

    /// What's heard in a video, in its smallest file.
    pub fn sound_of(&self, id: &str) -> Result<Source> {
        let all = self.streams(id)?;
        // (Not the very smallest ones, which are made in a way of their own that can't be read here.)
        let s = all.iter().filter(|s| s.itag == 140 || matches!(s.itag, 249..=251) && *crate::opus::AVAILABLE).min_by_key(|s| s.length).ok_or(Error::Other("no audio for this video".into()))?;
        let song = Buffer::into_file(id, s.length, s.extension(), s.seconds, None);
        self.holding(id, || self.fetch(s, &song, s.length))?;
        Ok(Source::Memory(song))
    }

    /// Official videos that say they're of this song, the likeliest first.
    pub fn official_videos(&self, t: &Track) -> Result<Vec<Candidate>> {
        let title = clean_title(&t.title);
        let said = t.title.to_lowercase();
        let mut out: Vec<(Candidate, f64)> = vec![];
        for (n, c) in ytm::search_official(&format!("{} {title}", t.primary_artist()))?.into_iter().enumerate() {
            if !c.is_song(t, &title) {
                continue;
            }
            let has = |w: &str| c.title.to_lowercase().contains(w) && !said.contains(w);
            let mut score = -(n as f64) - 20.0 * UNWANTED.iter().filter(|w| has(w)).count() as f64;
            // (These show words or a picture, but better one of those than nothing.)
            score -= 8.0 * ["lyric", "audio", "visuali", "behind the scenes", "teaser", "trailer", "making of"].iter().filter(|w| has(w)).count() as f64;
            out.push((c, score));
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(out.into_iter().filter(|c| c.1 > -30.0).map(|c| c.0).collect())
    }

    /// The file for the chosen quality.
    fn pick(&self, all: &[Stream]) -> Option<Stream> {
        let opus = all.iter().filter(|s| !s.mp4 && matches!(s.itag, 249..=251));
        let opus = opus.filter(|_| *crate::opus::AVAILABLE);
        let wanted = match self.quality.load(Ordering::Relaxed) {
            0 => opus.max_by_key(|s| s.bitrate),
            2 => opus.min_by_key(|s| s.bitrate),
            _ => None,
        };
        wanted.or_else(|| all.iter().find(|s| s.itag == 140)).or_else(|| all.iter().filter(|s| s.mp4).max_by_key(|s| s.bitrate)).cloned()
    }

    /// The usual way to a file is refused at the moment.
    fn usual_refused(&self) -> bool {
        self.refused.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(15 * 60))
    }

    /// Every way to a file was refused, so nobody asks for a while.
    fn all_refused(&self) -> bool {
        self.rests().is_some()
    }

    /// How long nobody asks yet. None: songs come in, as far as anybody knows.
    pub fn rests(&self) -> Option<Duration> {
        self.manners.lock().unwrap().rests(Instant::now())
    }

    /// A song starts: that's worth a question, also while nobody asks. Worth a search only if somebody clicked on it
    /// (`wanted`), not if it came on by itself.
    pub fn knock(&self, t: &Track, wanted: bool) {
        if wanted {
            net::knock_search(crate::manners::SEARCH_CLICK);
        }
        let id = self.known(t);
        self.manners.lock().unwrap().knock(id.as_deref(), Instant::now());
    }

    /// How long the next song of a list waits until it's checked. None: YouTube refuses, so it's for another time.
    pub fn search_pace(&self) -> Option<Duration> {
        if net::crowded() || !net::room_to_search() {
            return Some(Duration::from_secs(60)); // (somebody listens, searches and opens pages meanwhile: that goes first)
        }
        self.manners.lock().unwrap().search_pace(Instant::now())
    }

    /// Whether a search nobody waits for (a photo, say) may go out now, which counts as one. If not, it's for another time.
    pub fn may_look_aside(&self) -> bool {
        net::room_to_search() && self.manners.lock().unwrap().search_pace(Instant::now()) == Some(Duration::ZERO) && {
            self.manners.lock().unwrap().searched(false, Instant::now());
            true
        }
    }

    /// How long a download waits before it asks for a song.
    pub fn pace(&self, t: &Track) -> Duration {
        if self.known(t).is_some_and(|id| crate::place::cached(&id).is_some() || self.streams.known(&id).is_some()) {
            return Duration::ZERO;
        }
        self.manners.lock().unwrap().pace(Instant::now())
    }

    /// An address that worked stopped working.
    fn turned_away(&self, s: &Stream, e: &Error) {
        if let Error::Status(_) = e {
            *self.visitor.lock().unwrap() = None;
            *self.refused.lock().unwrap() = (s.agent == Client::Vision.agent()).then(Instant::now);
        }
    }

    fn ways(&self) -> &'static [Way] {
        if self.all_refused() {
            lookup::SHORT
        } else {
            match (self.wants_opus(), self.usual_refused()) {
                (false, false) => lookup::USUAL,
                (false, true) => lookup::SECOND,
                (true, false) => lookup::OPUS,
                (true, true) => lookup::SECOND_OPUS,
            }
        }
    }

    fn wants_opus(&self) -> bool {
        self.quality.load(Ordering::Relaxed) != Quality::Normal as usize && *crate::opus::AVAILABLE
    }

    /// A video's audio files, at addresses that were just tried.
    fn look_up(&self, id: &str) -> Result<Vec<Stream>> {
        if let Err(left) = self.manners.lock().unwrap().may_ask(id, Instant::now()) {
            return Err(Error::Refused(format!("{}not asked again for another {} s", if self.signs.load(Ordering::Relaxed) { "it asks for a sign-in, " } else { "" }, left.as_secs().max(1))));
        }
        let (ways, mut refused) = (self.ways(), vec![]);
        let found = lookup::run(self, id, ways, |all| self.pick(all), &mut refused);
        let since = refused.join(", ");
        match &found {
            Ok(f) if !refused.is_empty() => store::log(&format!("youtube: {id}: {:?} got it after: {since}", f.who)),
            Err(e) if !refused.is_empty() => store::log(&format!("youtube: {id}: gave up after: {since}{}", if let Error::Refused(_) = e { String::new() } else { format!(" ({e})") })),
            _ => {}
        }
        let mut m = self.manners.lock().unwrap();
        let f = match found {
            Err(e @ Error::Refused(_)) => {
                self.signs.store(e.wants_sign_in(), Ordering::Relaxed);
                let before = m.rests(Instant::now());
                m.said_no(id, Instant::now());
                if let Some(rest) = m.rests(Instant::now()).filter(|r| before.is_none_or(|b| *r > b)) {
                    store::log(&format!("youtube: nobody asks for songs for {} s", rest.as_secs()));
                }
                return Err(e);
            }
            Err(e) => {
                m.said_nothing();
                return Err(e);
            }
            Ok(f) => f,
        };
        m.said_yes();
        drop(m);
        let mut r = self.refused.lock().unwrap();
        if f.who == Client::Vision {
            *r = None;
        } else if refused.iter().any(|s| s.starts_with("Vision")) {
            *r = Some(Instant::now());
        }
        drop(r);
        self.learn_loudness(id, &f.answer);
        let mut moving = self.moving.lock().unwrap();
        if moving.len() > 40 {
            moving.clear();
        }
        moving.insert(id.into(), Self::read_moving(&f.answer));
        drop(moving);
        self.keep_link(id, f.who, &f.audio);
        Ok(f.audio)
    }

    /// What works is kept for the next start: where the song is, and as whom YouTube was asked.
    fn keep_link(&self, id: &str, who: Client, audio: &[Stream]) {
        static GATE: Mutex<()> = Mutex::new(());
        let _gate = GATE.lock().unwrap();
        let now = store::now_secs();
        let mut all: Vec<Link> = store::load(LINKS);
        all.retain(|l| l.id != id && (0..LINK).contains(&(now - l.at)));
        all.push(Link { id: id.into(), at: now, who, audio: audio.to_vec() });
        let extra = all.len().saturating_sub(40);
        all.drain(..extra);
        store::save(LINKS, &all);
        if let Some(v) = self.visitor.lock().unwrap().clone() {
            if store::load::<(i64, String)>(VISITOR).1 != v {
                store::save(VISITOR, &(now, v));
            }
        }
    }

    fn look_up_quick(&self, id: &str) -> Result<Option<Stream>> {
        let body = json!({"videoId": id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": {
            "clientName": "IOS", "clientVersion": "20.10.4", "deviceMake": "Apple", "deviceModel": "iPhone16,2",
            "osName": "iPhone", "osVersion": "18.3.2.22D82", "hl": "en", "gl": "US"}}});
        let v = net::youtube(SITE, "player", &body, &[("User-Agent", QUICK_AGENT)])?;
        let status = text(&v, "/playabilityStatus/status").unwrap_or("EMPTY");
        if status != "OK" {
            store::log(&format!("youtube: {id}: no quick start: {status}"));
            return Ok(None);
        }
        self.learn_loudness(id, &v);
        Ok(self.pick(&Stream::all(&v, QUICK_AGENT)))
    }

    fn streams(&self, id: &str) -> Result<Vec<Stream>> {
        self.streams.get(&id.to_string(), || match self.look_up(id) {
            Err(Error::Down(_)) => {
                std::thread::sleep(Duration::from_secs(1));
                self.look_up(id)
            }
            other => other,
        })
    }

    /// Downloads into the song, from where it stands up to `end`, a few MB at a time (YouTube slows down single
    /// requests for whole files).
    fn fetch(&self, s: &Stream, song: &Buffer, end: u64) -> Result<()> {
        let mut chunk = vec![0u8; 16 * 1024];
        while song.available() < end {
            let from = song.available();
            let to = end.min(from + (4 << 20)) - 1;
            let since = Instant::now();
            net::allowed().and_then(|_| net::refuses("rest"))?;
            let mut resp = AGENT.get(&s.url).header("User-Agent", s.agent).header("Range", format!("bytes={from}-{to}")).call()?;
            let status = resp.status().as_u16();
            if status != 206 && !(from == 0 && status == 200) {
                return Err(Error::Status(status));
            }
            let mut body = resp.body_mut().as_reader();
            while song.available() <= to {
                let n = body.read(&mut chunk)?;
                if n == 0 {
                    break;
                }
                song.append(&chunk[..n]);
                if self.unwanted(song) {
                    return Err(Error::Other(SKIPPED.into()));
                }
                let speed = ((song.available() - from) as f64 / since.elapsed().as_secs_f64().max(0.02)).to_bits();
                song.speed.store(speed, Ordering::Relaxed);
                self.speed.store(speed, Ordering::Relaxed);
            }
            if song.available() == from {
                return Err(Error::Down("no data".into()));
            }
        }
        Ok(())
    }

    /// Starts a song's download; returns once enough is in to start playing.
    fn start(&'static self, id: &str) -> Result<Arc<Buffer>> {
        let key = id.to_string();
        std::thread::spawn({
            let id = key.clone();
            move || self.streams(&id)
        });
        // (While all is refused, or Opus is, there'd be no rest to what it starts with: better to know that first.)
        // Nor is it any quicker when the usual address is known already.
        let quick = if self.all_refused() || self.wants_opus() && self.usual_refused() || self.streams.known(&key).is_some() { None } else { self.quick.get(&key, || self.look_up_quick(id)).ok().flatten() };
        let (song, quick) = match quick {
            Some(q) => (Buffer::new(id, q.length, q.extension(), q.seconds), Some(q)),
            None => {
                let s = self.pick(&self.streams(id)?).ok_or(Error::Other("no audio for this video".into()))?;
                (Buffer::new(id, s.length, s.extension(), s.seconds), None)
            }
        };
        song.speed.store(self.speed.load(Ordering::Relaxed), Ordering::Relaxed);
        std::thread::spawn({
            let song = song.clone();
            move || {
                if let Some(q) = quick {
                    // The quick address refuses anything past the song's first minute.
                    let serves = if q.seconds > 0.0 { (q.length as f64 * 45.0 / q.seconds) as u64 } else { 256 * 1024 };
                    if let Err(e) = self.fetch(&q, &song, serves.min(1 << 20).min(q.length)) {
                        store::log(&format!("songs: {}: the quick part stopped: {e}", song.id));
                        self.quick.forget(&song.id);
                    }
                }
                self.finish(&song);
            }
        });
        let since = Instant::now();
        loop {
            if let Some(e) = song.failed() {
                return Err(e);
            }
            if song.can_start(since.elapsed()) {
                return Ok(song);
            }
            let s = song.state.lock().unwrap();
            drop(song.more.wait_timeout(s, Duration::from_millis(50)).unwrap());
        }
    }

    fn finish(&self, song: &Buffer) {
        let since = Instant::now();
        let mut tries = 0;
        while !song.complete() {
            let result = self.streams(&song.id).and_then(|all| {
                // The very same file at the usual address has the same size.
                let same = all.iter().find(|s| s.length == song.length && s.extension() == song.extension);
                let s = same.ok_or(Error::OtherFile)?;
                self.fetch(s, song, song.length).inspect_err(|e| self.turned_away(s, e))
            });
            let Err(e) = result else { break };
            if matches!(&e, Error::Other(s) if s == SKIPPED) {
                self.buffers.forget(&song.id);
                return song.fail(e);
            }
            // (What was refused is in the log already.)
            let why = if let Error::Refused(_) = e { "refused by YouTube".into() } else { e.to_string() };
            store::log(&format!("songs: {}: stopped at {} of {} KB: {why}", song.id, song.available() / 1024, song.length / 1024));
            if matches!(e, Error::OtherFile) {
                // Asked for again it starts with that one.
                self.quick.put(&song.id, None);
                self.buffers.forget(&song.id);
                return song.fail(e);
            }
            self.streams.forget(&song.id);
            let waits = matches!(e, Error::Down(_)) && since.elapsed() < Duration::from_secs(if net::gone() { 10 } else { 300 });
            if !waits {
                tries += 1;
            }
            // (While its start plays there's time for another try. Without one somebody's waiting.)
            let refused = matches!(e, Error::Refused(_));
            if tries >= 3 || refused && song.available() == 0 {
                self.buffers.forget(&song.id);
                return song.fail(e.refused_at("file"));
            }
            // (Asked before the rest is over, the answer is known.)
            let rest = self.rests().map_or(0, |r| r.as_secs() + 1);
            std::thread::sleep(Duration::from_secs(if waits { 3 } else if refused { rest.clamp(8 * tries, 60) } else { 1 }));
        }
        if crate::place::wants(song.length) {
            // (Its own copy: the file it came in with is gone once nobody reads it any more.)
            if let Some(f) = crate::place::keep(&song.id, song.extension, |to| song.copy_to(to)).and_then(|p| File::open(p).ok()) {
                song.settle(f);
            }
        }
        self.release();
    }

    /// It was skipped: neither playing nor next, and nobody downloads it. The rest of it would only be more to ask YouTube
    /// for. (A song that was asked for since anybody said what's next may still be told about.)
    fn unwanted(&self, song: &Buffer) -> bool {
        let told = self.told.lock().unwrap().is_some_and(|t| t > song.since + Duration::from_secs(1));
        told && !self.keep.lock().unwrap().contains(&song.id) && !self.held.lock().unwrap().contains_key(&song.id)
    }

    /// Nobody lets go of this song while it's copied to stay.
    pub fn holding<T>(&self, id: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let id = id.to_string();
        *self.held.lock().unwrap().entry(id.clone()).or_default() += 1;
        let done = work();
        {
            let mut all = self.held.lock().unwrap();
            if let Some(n) = all.get_mut(&id) {
                *n -= 1;
                if *n == 0 {
                    all.remove(&id);
                }
            }
        }
        self.release();
        done
    }

    /// Lets go of finished songs that are neither playing nor next.
    fn release(&self) {
        let (keep, held) = (self.keep.lock().unwrap().clone(), self.held.lock().unwrap().keys().cloned().collect::<Vec<_>>());
        self.buffers.slots.lock().unwrap().retain(|id, (slot, _)| match &*slot.0.lock().unwrap() {
            Some(Ok(b)) => keep.contains(id) || held.contains(id) || !b.complete(),
            _ => true,
        });
    }

    pub fn video_id(&self, t: &Track) -> Result<String> {
        let key = t.key();
        if let Some(v) = self.picked.lock().unwrap().get(&key) {
            return Ok(v.clone());
        }
        if let (Some(y), None) = (&t.youtube_id, &t.spotify_id) {
            return Ok(y.clone());
        }
        if let Some(v) = self.matches.lock().unwrap().get(&key) {
            return Ok(v.clone());
        }
        self.matching.get(&key, || {
            let found = self.find_video(t)?;
            let mut all = self.matches.lock().unwrap();
            all.insert(key.clone(), found.clone());
            store::save("matches-v4.json", &*all);
            Ok(found)
        })
    }

    /// The video a song plays, if that's known already.
    pub fn known(&self, t: &Track) -> Option<String> {
        let key = t.key();
        let picked = self.picked.lock().unwrap().get(&key).cloned();
        picked.or_else(|| t.youtube_id.clone().filter(|_| t.spotify_id.is_none())).or_else(|| self.matches.lock().unwrap().get(&key).cloned())
    }

    /// Another upload for a song, picked by hand.
    pub fn choose(&self, key: &str, video: &str) {
        let mut all = self.picked.lock().unwrap();
        all.insert(key.into(), video.into());
        store::save("picked.json", &*all);
    }

    pub fn all_picked(&self) -> HashMap<String, String> {
        self.picked.lock().unwrap().clone()
    }

    /// One that was picked on another device, or isn't any more.
    pub fn take_pick(&self, key: &str, video: Option<&str>) {
        let mut all = self.picked.lock().unwrap();
        match video.filter(|v| v.len() <= 20 && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))) {
            Some(v) => drop(all.insert(key.into(), v.into())),
            None => drop(all.remove(key)),
        }
        store::save("picked.json", &*all);
    }

    /// What another device of the same person knows already: which video a song is, which one was picked by hand, and how loud
    /// they are. What's known here stays.
    pub fn learn(&self, matches: HashMap<String, String>, picked: HashMap<String, String>, loudness: HashMap<String, f64>) {
        let sound = |v: &String| v.len() <= 20 && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        for (all, more, file) in [(&self.matches, matches, "matches-v4.json"), (&self.picked, picked, "picked.json")] {
            let mut all = all.lock().unwrap();
            more.into_iter().filter(|m| sound(&m.1)).for_each(|(k, v)| { all.entry(k).or_insert(v); });
            store::save(file, &*all);
        }
        let mut all = self.loudness.lock().unwrap();
        loudness.into_iter().filter(|l| l.1.is_finite()).for_each(|(k, v)| { all.entry(k).or_insert(v); });
        store::save("loudness.json", &*all);
    }

    /// What to play for a song: its own file, or the song on its way in, ready as soon as its start is there.
    pub fn audio(&'static self, t: &Track) -> Result<Source> {
        if let Some(p) = &t.local_path {
            return if std::path::Path::new(p).exists() { Ok(Source::File(p.clone())) } else { net::other("The file isn't there any more") };
        }
        if t.title.trim().is_empty() {
            return net::other("this song isn't available on Spotify any more");
        }
        // Your own lossless file of it goes before everything else.
        if let Some(f) = crate::local::better(t) {
            return Ok(Source::File(f));
        }
        if let Some(f) = crate::offline::find(&t.key()) {
            return Ok(Source::File(f));
        }
        let id = self.video_id(t)?;
        if let Some(f) = crate::place::cached(&id) {
            return Ok(Source::File(f));
        }
        let song = match self.buffers.get(&id, || self.start(&id)) {
            Err(Error::OtherFile) => self.buffers.get(&id, || self.start(&id))?,
            s => s?,
        };
        if song.failed().is_some() {
            self.buffers.forget(&id);
            return Ok(Source::Memory(self.buffers.get(&id, || self.start(&id))?));
        }
        Ok(Source::Memory(song))
    }

    /// The playing song and the next one: what isn't let go of.
    pub fn now_playing(&self, ids: Vec<String>) {
        *self.keep.lock().unwrap() = ids;
        *self.told.lock().unwrap() = Some(Instant::now());
        self.release();
    }

    /// The pointer is on this song (said in every frame): once it stays there, the song is made ready to start fast.
    pub fn looked_at(&'static self, t: &Song) {
        if self.looked.lock().unwrap().stays(&t.key(), Instant::now()) {
            self.warm(t.clone(), false);
        }
    }

    /// Gets a song ready to start fast, without downloading it. `next`: it's the next one, so it's needed in any case.
    pub fn warm(&'static self, t: Song, next: bool) {
        if t.local_path.is_some() || t.title.is_empty() || self.all_refused() || !next && self.warming.load(Ordering::Relaxed) >= 2 || crate::offline::has(&t.key()) || crate::local::better(&t).is_some() {
            return;
        }
        let known = self.known(&t);
        if known.as_ref().is_some_and(|id| self.streams.known(id).is_some() || crate::place::cached(id).is_some()) {
            return;
        }
        if !next && (net::crowded() || !self.manners.lock().unwrap().ahead(Instant::now())) {
            return;
        }
        self.warming.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            if let Ok(id) = self.video_id(&t) {
                let _ = self.streams(&id);
            }
            self.warming.fetch_sub(1, Ordering::Relaxed);
        });
    }

    // ---------------------------------------------------------------- which upload is the song

    fn find_video(&self, t: &Track) -> Result<String> {
        let title = clean_title(&t.title);
        let scored = self.candidates(t, &title).map_err(|e| e.refused_at("search"))?;
        // A result without the song's title is another song, and one by none of its artists is a different song with
        // the same name: playing nothing beats playing those.
        let best = scored.into_iter().filter(|(c, _)| c.is_song(t, &title)).max_by(|a, b| a.1.total_cmp(&b.1));
        best.map(|(c, _)| c.id).ok_or_else(|| Error::Other(format!("couldn't find \"{} - {title}\" on YouTube", t.artist)))
    }

    /// Everything a search finds for a song, the likeliest first.
    pub fn choices(&self, t: &Track) -> Result<Vec<Candidate>> {
        let title = clean_title(&t.title);
        let mut all = self.candidates(t, &title)?;
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(all.into_iter().map(|x| x.0).collect())
    }

    /// Looks a song up and says what's doubtful about what was found: (the one that plays, why, what else there is).
    pub fn review(&self, t: &Track) -> Result<(Option<String>, Option<String>, Vec<Candidate>)> {
        if self.picked.lock().unwrap().contains_key(&t.key()) {
            return Ok((None, None, vec![])); // settled already
        }
        let title = clean_title(&t.title);
        let mut all = self.candidates(t, &title)?;
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        let known = self.matches.lock().unwrap().get(&t.key()).cloned();
        let best = known.clone().or_else(|| all.iter().find(|(c, _)| c.is_song(t, &title)).map(|c| c.0.id.clone()));
        if let (Some(b), None) = (&best, known) {
            let mut m = self.matches.lock().unwrap();
            m.insert(t.key(), b.clone());
            store::save("matches-v4.json", &*m);
        }
        let mut all: Vec<Candidate> = all.into_iter().map(|c| c.0).collect();
        all.sort_by_key(|c| (Some(&c.id) != best.as_ref(), !c.title_fits(&title)));
        let doubt = match &best {
            None => Some(t_("Not found. These come closest").to_string()),
            Some(b) => all.iter().find(|c| c.id == *b).and_then(|c| c.doubt(t)),
        };
        Ok((best, doubt, all))
    }

    fn candidates(&self, t: &Track, title: &str) -> Result<Vec<(Candidate, f64)>> {
        // With each credited artist, then all together: the first can be something a search can't use ("¥$").
        let artists: Vec<&str> = t.artist.split(',').map(str::trim).filter(|a| !a.is_empty()).collect();
        let mut queries: Vec<String> = artists.iter().map(|a| format!("{a} {title}")).collect();
        if artists.len() > 1 {
            queries.push(format!("{} {title}", artists.join(" ")));
        }
        if queries.is_empty() {
            queries.push(title.into());
        }
        let mut out: Vec<(Candidate, f64)> = Vec::new();
        let mut trouble = None;
        let add = |found: Vec<Candidate>, out: &mut Vec<(Candidate, f64)>| {
            for (i, c) in found.into_iter().enumerate() {
                if !out.iter().any(|(o, _)| o.id == c.id) {
                    let score = c.score(i, t, title);
                    out.push((c, score));
                }
            }
        };
        for q in &queries {
            let found = ytm::search_songs(q);
            let no = matches!(found, Err(Error::Status(403 | 429)));
            self.manners.lock().unwrap().searched(no, Instant::now());
            match found {
                Ok(songs) => add(songs.iter().take(10).map(Candidate::from_song).collect(), &mut out),
                Err(e) => trouble = Some(e),
            }
            if no {
                break; // (the same in other words would be refused just as well)
            }
            if out.iter().any(|(c, _)| c.is_song(t, title)) {
                return Ok(out);
            }
        }
        // Unreleased songs often aren't on YouTube Music; YouTube itself may have an upload.
        match search_videos(&format!("{} - {title}", t.primary_artist())) {
            Ok(v) => add(v, &mut out),
            Err(e) => trouble = Some(e),
        }
        match trouble {
            Some(e) if out.is_empty() => Err(e),
            _ => Ok(out),
        }
    }
}

impl lookup::Asks for YouTube {
    fn visitor(&self) -> Result<String> {
        let mut known = self.visitor.lock().unwrap(); // songs looked up together share one
        if known.is_none() {
            *known = Some(Self::new_visitor()?);
        }
        Ok(known.clone().unwrap())
    }

    fn drop_visitor(&self, refused: &str) {
        let mut v = self.visitor.lock().unwrap();
        if v.as_deref() == Some(refused) {
            *v = None;
        }
    }

    fn ask(&self, who: Client, id: &str, visitor: Option<&str>) -> Result<Value> {
        net::refuses(&format!("{who:?}"))?;
        net::youtube(SITE, "player", &who.question(id, visitor), &[("User-Agent", who.agent())])
    }

    fn end_of(&self, s: &Stream) -> Result<u16> {
        net::allowed()?;
        if s.agent == Client::Vision.agent() && net::refuses("file").is_err() {
            return Ok(403);
        }
        let range = format!("bytes={}-{}", s.length - 2, s.length - 1);
        Ok(AGENT.get(&s.url).header("User-Agent", s.agent).header("Range", range).call()?.status().as_u16())
    }

    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn only_four(&self, on: bool) {
        AGENT.only_four(on);
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub artists: String,
    pub duration: f64,
    pub explicit: Option<bool>,
    pub music: bool,
    pub image: Option<String>,
}

const UNWANTED: &[&str] = &[
    "live", "cover", "karaoke", "remix", "sped up", "slowed", "nightcore", "8d", "instrumental", "reaction", "acoustic", "1 hour", "loop", "clean", "radio edit",
    "censored", "edited version",
];

impl Candidate {
    fn doubt(&self, t: &Track) -> Option<String> {
        let (said, original) = (self.title.to_lowercase(), t.title.to_lowercase());
        let whole = |w: &str| said.match_indices(w).any(|(i, _)| {
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            edge(said[..i].chars().next_back()) && edge(said[i + w.len()..].chars().next())
        });
        if let Some(w) = UNWANTED.iter().find(|w| whole(w) && !original.contains(**w)) {
            return Some(tf("It says “{0}”", &[w]));
        }
        let apart = self.duration - t.duration;
        if self.duration > 0.0 && t.duration > 0.0 && apart.abs() > 6.0 {
            let n = apart.abs().round() as i64;
            return Some(if apart > 0.0 { tf("{0} seconds longer than it should be", &[&n]) } else { tf("{0} seconds shorter than it should be", &[&n]) });
        }
        if t.is_explicit == Some(true) && self.music && self.explicit == Some(false) {
            return Some(t_("It's the clean version").into());
        }
        (!self.music).then(|| t_("Only a video was found, not the song itself").into())
    }

    fn from_song(t: &Song) -> Self {
        Candidate {
            id: t.youtube_id.clone().unwrap_or_default(),
            title: t.title.clone(),
            artists: t.artist.clone(),
            duration: t.duration,
            explicit: t.is_explicit,
            music: true,
            image: t.image_url.clone(),
        }
    }

    fn title_fits(&self, title: &str) -> bool {
        let want = squash(title);
        if want.is_empty() {
            return self.title.to_lowercase().contains(&title.to_lowercase());
        }
        if self.music { squash(&clean_title(&self.title)) == want } else { squash(&self.title).contains(&want) }
    }

    fn artist_fits(&self, t: &Track) -> bool {
        let plain = |s: &str| s.to_lowercase().split_whitespace().collect::<String>();
        let hay = plain(&format!("{} {}", self.artists, self.title));
        t.artist.split(',').map(plain).any(|a| !a.is_empty() && hay.contains(&a))
    }

    fn is_song(&self, t: &Track, title: &str) -> bool {
        self.title_fits(title) && self.artist_fits(t)
    }

    fn score(&self, rank: usize, t: &Track, title: &str) -> f64 {
        let (said, artists, original) = (self.title.to_lowercase(), self.artists.to_lowercase(), t.title.to_lowercase());
        let mut s = rank as f64 * -2.0;
        if self.title_fits(title) {
            s += 30.0;
        }
        s += if self.artist_fits(t) { 20.0 } else { -60.0 };
        if artists.ends_with("- topic") {
            s += 25.0;
        }
        if said.contains("official audio") {
            s += 5.0;
        }
        s -= 25.0 * UNWANTED.iter().filter(|w| said.contains(**w) && !original.contains(**w)).count() as f64;
        // Clean versions mute the swearing: only when Spotify's version is clean too.
        if let Some(e) = self.explicit {
            s += match (t.is_explicit, e) {
                (Some(true), true) => 40.0,
                (Some(true), false) => -40.0,
                (Some(false), true) => -10.0,
                (None, true) => 10.0,
                _ => 0.0,
            };
        }
        if self.duration > 0.0 && t.duration > 0.0 {
            let apart = (self.duration - t.duration).abs();
            s -= apart.min(180.0) * 0.5;
            if apart <= 3.0 {
                s += 15.0;
            }
        }
        s
    }
}

/// YouTube's own search (not YouTube Music's).
pub fn search_videos(query: &str) -> Result<Vec<Candidate>> {
    let body = json!({"query": query, "params": "EgIQAQ==", "context": net::website("WEB")});
    let v = net::youtube(SITE, "search", &body, &[("Origin", "https://www.youtube.com")])?;
    let read = |r: &Value| {
        let id = text(r, "/videoId")?;
        Some(Candidate {
            id: id.into(),
            title: ytm::text(&r["title"]),
            artists: ytm::text(&r["ownerText"]),
            duration: ytm::duration(&ytm::text(&r["lengthText"])).unwrap_or(0.0),
            explicit: None,
            music: false,
            image: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
        })
    };
    Ok(find_all(&v, "videoRenderer").into_iter().filter_map(read).take(12).collect())
}

/// One video, as a song.
pub fn video(id: &str) -> Result<Track> {
    let body = json!({"videoId": id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": {
        "clientName": "IOS", "clientVersion": "20.10.4", "deviceMake": "Apple", "deviceModel": "iPhone16,2",
        "osName": "iPhone", "osVersion": "18.3.2.22D82", "hl": "en", "gl": "US"}}});
    let v = net::youtube(SITE, "player", &body, &[("User-Agent", QUICK_AGENT)])?;
    let d = &v["videoDetails"];
    let Some(title) = text(d, "/title") else { return net::other("YouTube doesn't have that video") };
    let channel = text(d, "/author").unwrap_or("");
    let artist = channel.strip_suffix(" - Topic").unwrap_or(channel);
    Ok(Track {
        title: title.strip_prefix(&format!("{artist} - ")).unwrap_or(title).into(),
        artist: artist.into(),
        album: "YouTube".into(),
        duration: text(d, "/lengthSeconds").and_then(|s| s.parse().ok()).unwrap_or(0.0),
        image_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
        youtube_id: Some(id.into()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_moves_to_the_disk() {
        let all: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let whole = |b: &Buffer| {
            let mut f = crate::place::aside().unwrap();
            b.copy_to(&mut f).unwrap();
            let mut all = vec![0; f.metadata().unwrap().len() as usize];
            read_whole(&f, &mut all).unwrap();
            all
        };
        // With the cache on it goes to a file from the start, with it off it stays in memory.
        for on in [true, false] {
            let b = Buffer::into_file("x", all.len() as u64, "webm", 10.0, on.then(|| crate::place::aside().unwrap()));
            let mut r = b.reader(Default::default());
            all[..100_000].chunks(16_384).for_each(|c| b.append(c));
            let mut got = vec![0; 60_000];
            r.read_exact(&mut got).unwrap();
            assert!(whole(&b) == all[..100_000] && !b.complete());
            all[100_000..].chunks(16_384).for_each(|c| b.append(c));
            assert!(b.complete() && b.wait().is_ok());
            assert_eq!(b.state.lock().unwrap().data.capacity() == 0, on, "in memory only with the cache off");
            let mut kept = crate::place::aside().unwrap();
            b.copy_to(&mut kept).unwrap();
            b.settle(kept);
            assert!(b.complete() && b.state.lock().unwrap().data.capacity() == 0);
            r.read_to_end(&mut got).unwrap();
            assert!(got == all, "the same bytes, wherever they came from");
            r.seek(SeekFrom::Start(299_990)).unwrap();
            got.clear();
            r.read_to_end(&mut got).unwrap();
            assert_eq!(got, all[299_990..]);
            assert!(whole(&b) == all);
            b.append(b"late"); // (nothing happens)
            assert_eq!(b.available(), all.len() as u64);
        }
    }

    /// A disk that can't take any more: the song goes on in memory, and nobody who listens notices.
    #[test]
    fn a_full_disk_stops_no_song() {
        let all: Vec<u8> = (0..200_000u32).map(|i| (i * 11 % 253) as u8).collect();
        let place = std::env::temp_dir().join(format!("yield-full-{}", std::process::id()));
        std::fs::write(&place, &all[..80_000]).unwrap();
        // (A file that can only be read stands in for it.)
        let b = Buffer::into_file("x", all.len() as u64, "webm", 10.0, Some(File::open(&place).unwrap()));
        b.state.lock().unwrap().written = 80_000;
        let mut r = b.reader(Default::default());
        let mut got = vec![0; 50_000];
        r.read_exact(&mut got).unwrap();
        b.append(&all[80_000..]);
        assert!(b.complete() && b.state.lock().unwrap().file.is_none());
        r.read_to_end(&mut got).unwrap();
        assert!(got == all);
        let _ = std::fs::remove_file(&place);
    }
}
