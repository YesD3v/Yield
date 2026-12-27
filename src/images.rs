// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Covers: fetched and made smaller on worker threads, kept on disk, and only as many on the graphics card as fit a
//! budget (the ones that weren't shown for the longest go first).

use crate::app::post;
use crate::gfx::{self, Gfx, Image, Pixels};
use crate::look::{self, Mood};
use crate::{covers, net, store};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;

const BUDGET: usize = 28 << 20;

enum Job {
    Cover(String, u32),
    Mood(String),
}

/// What's to do, how many are at it, and how many of those have nothing to do.
#[derive(Default)]
struct Work {
    jobs: VecDeque<Job>,
    hands: usize,
    free: usize,
}

static WORK: LazyLock<(Mutex<Work>, Condvar)> = LazyLock::new(Default::default);
const HANDS: usize = 5;

fn ask(job: Job) {
    let mut w = WORK.0.lock().unwrap();
    w.jobs.push_back(job);
    if w.free < w.jobs.len() && w.hands < HANDS && std::thread::Builder::new().name("covers".into()).spawn(hand).is_ok() {
        w.hands += 1;
    }
    WORK.1.notify_one();
}

/// Works until there has been nothing to do for a while.
fn hand() {
    loop {
        let mut w = WORK.0.lock().unwrap();
        // The newest first: it's what's on screen now.
        let job = loop {
            if let Some(j) = w.jobs.pop_back() {
                break j;
            }
            w.free += 1;
            let (back, late) = WORK.1.wait_timeout(w, Duration::from_secs(8)).unwrap();
            w = back;
            w.free -= 1;
            if late.timed_out() && w.jobs.is_empty() {
                w.hands -= 1;
                drop(w);
                return gfx::done_decoding();
            }
        };
        drop(w);
        work(job);
    }
}

fn work(job: Job) {
    match job {
        Job::Cover(url, size) => {
            let made = make(&url, size);
            post(move |app| app.images.arrived(url, size, made));
        }
        Job::Mood(url) => {
            let mood = bytes(&url).and_then(|b| gfx::decode(&b, 64)).map(look::mood);
            post(move |app| app.mood_arrived(url, mood));
        }
    }
}

/// Covers Yield draws itself have addresses of their own: "dots:210|https://…" (a mix: a picture as dots in that hue;
/// -1 is grey), "genre:Chill", and "list:id" or "chart:id" for YouTube's own playlists.
fn make(url: &str, size: u32) -> Option<Pixels> {
    if let Some((hue, from)) = url.strip_prefix("dots:").and_then(|r| r.split_once('|')) {
        let picture = bytes(from).and_then(|b| covers::Picture::from(&b));
        return Some(covers::mix(picture.as_ref(), hue.parse().unwrap_or(-1.0), size));
    }
    if let Some(name) = url.strip_prefix("genre:") {
        let mut p = name.splitn(3, '|');
        let (style, hue, name) = (p.next()?, p.next()?, p.next()?);
        return covers::genre(name, size * 8 / 5, style.starts_with('1'), style.ends_with('1'), hue.parse().ok());
    }
    if let Some(what) = url.strip_prefix("wave:") {
        return crate::presets::make(what, size);
    }
    if let Some((id, _)) = url.strip_prefix("list:").and_then(|r| r.split_once('|')) {
        return Some(covers::list(id, false, size));
    }
    if let Some((id, _)) = url.strip_prefix("chart:").and_then(|r| r.split_once('|')) {
        return Some(covers::list(id, true, size));
    }
    gfx::decode(&bytes(url)?, size)
}

/// One of those, whose colors don't say anything about the music.
pub fn is_drawn(url: &str) -> bool {
    ["dots:", "genre:", "list:", "chart:", "wave:"].iter().any(|p| url.starts_with(p))
}

fn place(url: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    store::LOCAL.join("covers").join(format!("{:016x}", h.finish()))
}

pub fn bytes(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("http") {
        return std::fs::read(url).ok().map(|b| crate::local::picture(url, b));
    }
    let file = place(url);
    if let Ok(b) = std::fs::read(&file) {
        return Some(b);
    }
    let b = net::get_bytes(url, &[]).ok().filter(|b| b.len() > 100)?;
    let _ = std::fs::create_dir_all(store::LOCAL.join("covers"));
    let _ = std::fs::write(&file, &b);
    Some(b)
}

/// Whether there's nothing on a picture: it's one color all over.
pub fn is_blank(url: &str) -> bool {
    let p = bytes(url).and_then(|b| gfx::decode(&b, 32));
    gfx::done_decoding();
    p.is_some_and(|p| blank(&p))
}

fn blank(p: &Pixels) -> bool {
    (0..3).all(|c| {
        let all = || p.data.iter().skip(c).step_by(4);
        all().max().zip(all().min()).is_some_and(|(a, b)| a - b < 10)
    })
}

/// The middle color of the bottom right fifth.
fn corner(p: &Pixels) -> [f32; 3] {
    let (w, h) = (p.w as usize, p.h as usize);
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for y in (h * 4 / 5..h).step_by((h / 60).max(1)) {
        for x in (w * 4 / 5..w).step_by((w / 60).max(1)) {
            if let Some(c) = p.data.get((y * w + x) * 4..(y * w + x) * 4 + 3) {
                sum = [sum[0] + c[2] as u64, sum[1] + c[1] as u64, sum[2] + c[0] as u64];
                n += 1;
            }
        }
    }
    sum.map(|s| s as f32 / n.max(1) as f32 / 255.0)
}

struct Entry {
    image: Option<Image>,
    /// The color in its bottom right corner.
    corner: Option<[f32; 3]>,
    waiting: Option<Pixels>,
    used: u64,
    since: f64,
    asked: bool,
}

#[derive(Default)]
pub struct Images {
    all: HashMap<(String, u32), Entry>,
    frame: u64,
    device: usize,
    pub bytes: usize,
    pub pending: usize,
}

impl Images {
    /// The picture at this address, about `size` points big, and how far it has faded in. None while it's coming.
    pub fn get(&mut self, g: &Gfx, url: &str, size: f32, now: f64) -> Option<(Image, f32)> {
        if self.device != g.device_key() {
            // A graphics device of its own: the pictures made for the last one can't be shown on it.
            self.device = g.device_key();
            self.all.retain(|_, e| e.image.is_none());
            self.bytes = 0;
        }
        // A few sizes only, so one picture isn't kept five times.
        let want = (size * g.scale) as u32;
        let size = [64, 112, 224, 360, 600, 1200, 2600].into_iter().find(|s| *s >= want * 9 / 10).unwrap_or(2600);
        let frame = self.frame;
        let e = self.all.entry((url.to_string(), size)).or_insert(Entry { image: None, corner: None, waiting: None, used: frame, since: 0.0, asked: false });
        e.used = frame;
        if !e.asked {
            e.asked = true;
            self.pending += 1;
            ask(Job::Cover(url.into(), size));
        }
        if let Some(p) = e.waiting.take() {
            e.image = g.upload(&p);
            e.corner = Some(corner(&p));
            e.since = now;
            self.bytes += p.data.len();
        }
        let shown = ((now - e.since) / 0.22).clamp(0.0, 1.0) as f32;
        e.image.clone().map(|i| (i, shown))
    }

    /// What's in the bottom right corner of a picture that's here.
    pub fn corner(&self, url: &str) -> Option<[f32; 3]> {
        self.all.iter().filter(|(k, _)| k.0 == url).find_map(|(_, e)| e.corner)
    }

    fn arrived(&mut self, url: String, size: u32, p: Option<Pixels>) {
        self.pending = self.pending.saturating_sub(1);
        let (now, key) = (self.frame, (url, size));
        match self.all.get_mut(&key) {
            // What it was for is off the screen by now. It would wait in memory for somebody to come back; it's just as
            // well read again then.
            Some(e) if e.used + 30 < now => { self.all.remove(&key); }
            Some(e) => e.waiting = p,
            None => {}
        }
    }

    /// Once a frame: lets go of what wasn't seen for a while, when there's too much.
    pub fn tidy(&mut self) {
        self.frame += 1;
        if self.frame % 16 != 0 {
            return;
        }
        let now = self.frame;
        self.all.retain(|_, e| e.waiting.is_none() || e.used + 30 > now);
        if self.bytes < BUDGET {
            return;
        }
        let mut old: Vec<_> = self.all.iter().filter(|(_, e)| e.image.is_some() && e.used + 30 < self.frame).map(|(k, e)| (e.used, k.clone())).collect();
        old.sort();
        for (_, k) in old {
            if self.bytes < BUDGET * 3 / 4 {
                break;
            }
            if let Some(i) = self.all.remove(&k).and_then(|e| e.image) {
                self.bytes = self.bytes.saturating_sub((i.w * i.h * 4.0) as usize);
            }
        }
    }

    pub fn clear(&mut self) {
        self.all.clear();
        self.bytes = 0;
    }
}

pub fn ask_mood(url: &str) {
    ask(Job::Mood(url.into()));
}

pub type MoodOf = Option<Mood>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_color_is_a_blank_picture() {
        let of = |a: [u8; 4], b: [u8; 4]| Pixels { data: [a.repeat(40), b.repeat(24)].concat(), w: 8, h: 8 };
        assert!(blank(&of([0, 0, 0, 255], [0, 0, 0, 255])) && blank(&of([200, 30, 30, 255], [203, 28, 33, 255])));
        assert!(!blank(&of([0, 0, 0, 255], [0, 0, 60, 255])) && !blank(&of([20, 20, 20, 255], [240, 240, 240, 255])));
    }
}
