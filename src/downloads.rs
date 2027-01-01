// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Downloading songs to play without the internet: one from its menu, or everything on a page. One queue for all of it,
//! with one notice that fills up as it goes; a click on it (or on the page's button) pauses it.

use crate::app::{App, Item, Notice, Tone, post, spawn};
use crate::icons;
use crate::lang::{t, tf};
use crate::model::Song;
use crate::net::{self, Error};
use crate::{lyrics, offline, store};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const AT_ONCE: usize = 3; // quick enough, and YouTube doesn't mind
const GIVE_UP_AFTER: usize = 5; // failures in a row: it's the connection, not the songs

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    None,
    Busy,
    Paused,
    All,
}

#[derive(Default)]
pub struct Downloads {
    queue: VecDeque<Song>,
    /// How far along each one is.
    active: HashMap<String, f32>,
    pending: HashSet<String>,
    /// Failed: tried again when it goes on after a pause.
    retry: Vec<Song>,
    /// On their way when they were cancelled.
    called_off: HashSet<String>,
    name: Option<String>,
    single: bool,
    total: usize,
    done: usize,
    failed: usize,
    in_a_row: usize,
    workers: usize,
    pub on: bool,
    pub paused: bool,
    stop: Arc<AtomicBool>,
    why: Option<Error>,
    number: u64,
}

impl Downloads {
    pub fn coming(&self, key: &str) -> bool {
        self.pending.contains(key) || self.paused && self.retry.iter().any(|t| t.key() == key)
    }

    /// Whether a page's songs are downloaded, or on their way.
    pub fn state(&self, songs: &[Song]) -> State {
        let (mut any, mut all) = (false, true);
        for s in songs.iter().filter(|s| can(s)) {
            let key = s.key();
            if self.on && self.coming(&key) {
                return if self.paused { State::Paused } else { State::Busy };
            }
            any = true;
            all &= offline::has(&key);
        }
        if any && all { State::All } else { State::None }
    }

    fn words(&self) -> String {
        let at = (self.done + self.failed + 1).min(self.total);
        match &self.name {
            Some(n) if self.single => tf("Downloading “{0}”", &[n]),
            Some(n) => tf("Downloading “{0}”: {1} of {2}", &[n, &at, &self.total]),
            None => tf("Downloading {0} of {1} songs", &[&at, &self.total]),
        }
    }

    /// Never quite full before it's done: the rest is saying so.
    fn part(&self) -> f32 {
        (((self.done + self.failed) as f32 + self.active.values().sum::<f32>()) / self.total.max(1) as f32).clamp(0.0, 0.99)
    }
}

fn can(s: &Song) -> bool {
    s.local_path.is_none() && !s.title.trim().is_empty()
}

impl App {
    /// Downloads songs to keep, skipping the ones that are. `name` is the list they're from.
    pub fn download(&mut self, songs: Vec<Song>, name: Option<String>) {
        let mut seen = HashSet::new();
        let want: Vec<Song> = songs.iter().filter(|s| can(s) && seen.insert(s.key()) && !offline::has(&s.key()) && !self.downloads.coming(&s.key())).cloned().collect();
        if want.is_empty() {
            let coming = songs.iter().any(|s| self.downloads.coming(&s.key()));
            if coming && self.downloads.paused {
                return self.resume_downloads();
            }
            return self.done(t(if coming { "Already downloading" } else if songs.iter().any(can) { "Already downloaded" } else { "Nothing here to download" }));
        }
        let number = self.next_number();
        let d = &mut self.downloads;
        if !d.on {
            let single = name.is_none() && want.len() == 1;
            *d = Downloads { on: true, single, name: if single { Some(want[0].title.clone()) } else { name }, number, ..Default::default() };
        } else if d.name != name || d.single {
            (d.name, d.single) = (None, false);
        }
        d.total += want.len();
        for s in want {
            d.pending.insert(s.key());
            d.queue.push_back(s);
        }
        self.resume_downloads();
    }

    /// Starts what's waiting, or goes on after a pause.
    pub fn resume_downloads(&mut self) {
        let d = &mut self.downloads;
        if !d.on {
            return;
        }
        if d.paused || d.stop.load(Ordering::Relaxed) {
            d.paused = false;
            d.stop = Default::default();
            d.in_a_row = 0;
            d.failed -= d.retry.len();
            for s in std::mem::take(&mut d.retry) {
                if d.pending.insert(s.key()) {
                    d.queue.push_back(s);
                }
            }
        }
        for _ in 0..AT_ONCE.saturating_sub(d.workers).min(d.queue.len()) {
            self.downloads.workers += 1;
            self.next_download();
        }
        if self.notice.as_ref().is_some_and(|n| n.tip == "Click to go on") {
            self.notice = None;
        }
        self.show_downloading();
    }

    pub fn pause_downloads(&mut self) {
        let d = &mut self.downloads;
        if !d.on || d.paused {
            return;
        }
        let words = if d.single { t("Download paused").to_string() } else { tf("Download paused, {0} of {1} songs done", &[&d.done, &d.total]) };
        self.hold_downloads();
        self.offer(&words, |a| a.resume_downloads());
        if let Some(n) = &mut self.notice {
            n.tip = "Click to go on";
        }
    }

    fn hold_downloads(&mut self) {
        let d = &mut self.downloads;
        d.paused = true;
        d.stop.store(true, Ordering::Relaxed); // what's on its way goes back in the queue
        let ours = d.number;
        self.drop_notice(ours);
    }

    /// Calls off the downloads of these songs. The ones that are done stay.
    pub fn cancel_downloads(&mut self, songs: &[Song]) {
        let keys: HashSet<String> = songs.iter().map(|s| s.key()).collect();
        let d = &mut self.downloads;
        let before = d.queue.len() + d.retry.len();
        let failed = d.retry.len();
        d.queue.retain(|s| !keys.contains(&s.key()));
        d.retry.retain(|s| !keys.contains(&s.key()));
        d.failed -= failed - d.retry.len();
        d.total -= before - d.queue.len() - d.retry.len();
        d.pending.retain(|k| !keys.contains(k));
        let coming: Vec<String> = d.active.keys().filter(|k| keys.contains(*k)).cloned().collect();
        d.called_off.extend(coming.iter().cloned());
        if !d.pending.is_empty() {
            d.name = None; // what's left isn't the whole list
        }
        let (paused, over) = (d.paused, d.workers == 0 && d.queue.is_empty() && d.retry.is_empty());
        if !coming.is_empty() && !paused {
            // Lets go of everything on its way; what wasn't called off goes straight on.
            d.stop.store(true, Ordering::Relaxed);
        }
        let ours = d.number;
        self.drop_notice(ours);
        if over {
            self.downloads = Downloads::default();
        }
        self.done(t("Download cancelled"));
    }

    /// The lyrics of songs that were downloaded without them.
    pub fn download_lyrics(&mut self) {
        let want: Vec<Song> = offline::songs().into_iter().filter(|s| s.duration > 1.0 && lyrics::kept(s).is_none()).collect();
        if want.is_empty() || self.cut_off() {
            return;
        }
        let all = want.len();
        let number = self.working(&tf("Downloading lyrics: {0} of {1}", &[&1, &all]));
        spawn(move || {
            let mut got = 0;
            for (n, s) in want.iter().enumerate() {
                if net::gone() {
                    break;
                }
                post(move |app| if let Some(x) = app.notice.as_mut().filter(|x| x.number == number) {
                    (x.text, x.part) = (tf("Downloading lyrics: {0} of {1}", &[&(n + 1), &all]), Some(n as f32 / all as f32));
                });
                got += usize::from(lyrics::fetch_to_keep(s));
            }
            got
        }, move |app, got| {
            app.drop_notice(number);
            app.done(&tf("Lyrics downloaded for {0} of {1} songs", &[&got, &all]));
        });
    }

    fn next_download(&mut self) {
        let d = &mut self.downloads;
        let next = if d.paused { None } else { d.queue.pop_front() };
        let Some(s) = next else {
            d.workers -= 1;
            return self.downloads_over();
        };
        d.active.insert(s.key(), 0.0);
        let (stop, song, words) = (d.stop.clone(), s.clone(), self.set.download_lyrics);
        spawn(move || {
            let said = std::cell::Cell::new(Instant::now());
            let part = |p: f32| if said.get().elapsed() > Duration::from_millis(250) {
                said.set(Instant::now());
                let key = song.key();
                post(move |app| {
                    if let Some(x) = app.downloads.active.get_mut(&key) {
                        *x = p;
                    }
                    app.show_downloading();
                });
            };
            // After a lot of songs it goes on slowly, and while YouTube refuses not at all: asking faster is what makes it refuse.
            let calm = || {
                while !stop.load(Ordering::Relaxed) && !net::gone() && !crate::yt::YT.pace(&song).is_zero() {
                    std::thread::sleep(Duration::from_millis(250));
                }
            };
            calm();
            let mut got = offline::download(&song, &stop, &part);
            if let Err(e) = &got {
                if !stop.load(Ordering::Relaxed) && !net::is_offline() {
                    store::log(&format!("download: {}: {e}, trying again", song.title));
                    (0..40).take_while(|_| !stop.load(Ordering::Relaxed)).for_each(|_| std::thread::sleep(Duration::from_millis(100)));
                    calm();
                    got = offline::download(&song, &stop, &part);
                }
            }
            // A song that plays without the internet has its lyrics then too.
            if got.is_ok() && words {
                lyrics::fetch_to_keep(&song);
            }
            (got, stop.load(Ordering::Relaxed))
        }, move |app, (got, stopped)| app.download_came(s, got, stopped));
    }

    fn download_came(&mut self, s: Song, got: net::Result<()>, stopped: bool) {
        let key = s.key();
        let d = &mut self.downloads;
        d.active.remove(&key);
        match got {
            Ok(()) => {
                d.called_off.remove(&key);
                d.pending.remove(&key);
                d.done += 1;
                d.in_a_row = 0;
            }
            // Cancelled: forgotten. Paused: first in line when it goes on.
            Err(_) if stopped => if d.called_off.remove(&key) { d.total -= 1 } else { d.queue.push_front(s) },
            Err(e) => {
                store::log(&format!("download: {}: {e}", s.title));
                d.pending.remove(&key);
                d.failed += 1;
                d.in_a_row += 1;
                d.why = Some(e.clone());
                d.retry.push(s);
                // Offline, refused or out of space: the rest would only fail the same way. It waits for you.
                if d.in_a_row >= GIVE_UP_AFTER && !d.paused {
                    let words = tf("Download paused at {0} of {1} songs", &[&d.done, &d.total]);
                    self.hold_downloads();
                    self.fail_by(&words, &e);
                }
            }
        }
        let d = &mut self.downloads;
        if d.stop.load(Ordering::Relaxed) && !d.paused {
            // Something was called off: the others go on.
            d.workers -= 1;
            if !d.queue.is_empty() { self.resume_downloads() } else { self.downloads_over() }
        } else {
            self.next_download();
        }
        if *self.view() == crate::app::View::Downloads {
            self.load_view(false);
        }
        self.show_downloading();
    }

    fn downloads_over(&mut self) {
        let d = &self.downloads;
        if d.workers > 0 || !d.queue.is_empty() || d.paused && !d.retry.is_empty() || !d.on {
            return;
        }
        let d = std::mem::take(&mut self.downloads);
        crate::memory::tidy();
        self.drop_notice(d.number);
        if d.done + d.failed == 0 {
            return; // everything was called off
        }
        let many = if d.done == 1 { t("1 song").to_string() } else { tf("{0} songs", &[&d.done]) };
        let what = d.name.as_ref().map(|n| format!("“{n}”"));
        if d.failed == 0 {
            self.done(&tf("Downloaded {0}", &[&what.unwrap_or(many)]));
        } else {
            let words = if d.total == 1 { tf("Couldn't download {0}", &[&what.unwrap_or(t("the song").into())]) } else { tf("{0} of {1} songs couldn't be downloaded", &[&d.failed, &d.total]) };
            match d.why.filter(|_| d.failed == 1) {
                Some(e) => self.fail_by(&words, &e),
                None => self.fail(&words, "see above"),
            }
        }
    }

    /// Keeps the notice up to date. Anything else that's said goes first, and it comes back after.
    pub fn show_downloading(&mut self) {
        let d = &self.downloads;
        if !d.on || d.paused || d.number == 0 || d.total == 0 {
            return;
        }
        match &mut self.notice {
            Some(n) if n.number == d.number => (n.text, n.part) = (d.words(), Some(d.part())),
            Some(_) => {}
            None => self.notice = Some(Notice { text: d.words(), tone: Tone::Busy, part: Some(d.part()), until: None, click: Some(Box::new(|a: &mut App| a.pause_downloads())), tip: "Click to pause", number: d.number }),
        }
    }

    pub fn remove_downloads(&mut self, songs: &[Song]) {
        let had: Vec<&Song> = songs.iter().filter(|s| offline::has(&s.key())).collect();
        for s in &had {
            offline::remove(&s.key());
            lyrics::drop_kept(s);
        }
        match had.len() {
            0 => return,
            1 => self.done(&tf("Removed the download of “{0}”", &[&had[0].title])),
            n => self.done(&tf("Removed {0} downloads", &[&n])),
        }
        self.storage_at = None;
        self.load_view(false);
    }

    /// The menu's part about downloads, for songs of which some may be downloaded or on their way.
    pub fn download_items(&self, songs: &[Song], name: Option<String>) -> Vec<Item> {
        let d = &self.downloads;
        let coming: Vec<Song> = songs.iter().filter(|s| d.coming(&s.key())).cloned().collect();
        let kept: Vec<Song> = songs.iter().filter(|s| offline::has(&s.key())).cloned().collect();
        let left = songs.iter().filter(|s| can(s)).count() > coming.len() + kept.len();
        let mut out = vec![];
        if !coming.is_empty() {
            out.push(if d.paused { Item::Do(&icons::DOWNLOAD, t("Resume download").into(), Box::new(|a: &mut App| a.resume_downloads())) } else { Item::Do(&icons::PAUSE, t("Pause download").into(), Box::new(|a: &mut App| a.pause_downloads())) });
            out.push(Item::Do(&icons::CLOSE, t("Cancel download").into(), Box::new(move |a: &mut App| a.cancel_downloads(&coming))));
        } else if left {
            let songs = songs.to_vec();
            out.push(Item::Do(&icons::DOWNLOAD, t("Download").into(), Box::new(move |a: &mut App| a.download(songs, name))));
        }
        match kept.len() {
            0 => {}
            1 if songs.len() == 1 => out.push(Item::Do(&icons::REMOVE, t("Remove download").into(), Box::new(move |a: &mut App| a.remove_downloads(&kept)))),
            n => {
                let words = if n == 1 { t("Remove 1 download").to_string() } else { tf("Remove {0} downloads", &[&n]) };
out.push(Item::Sure(&icons::REMOVE, words, "Sure? Click again to remove", Box::new(move |a: &mut App| a.remove_downloads(&kept))));
            }
        }
        out
    }
}
