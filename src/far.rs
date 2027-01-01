// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Yield as a remote: another device of yours is picked with the button in the player bar, and from then on all of Yield shows what's on there
//! and its buttons do it there. Everything that draws asks `now_song` and the like, never `current`, and the keys of the player send their
//! order away first. What's only about the sound of this PC (the equalizer, the sleep timer, Discord) stays here.

use crate::app::{App, Item, Repeat, WindowAction, spawn};
use crate::carry;
use crate::icons;
use crate::lang::{t, tf};
use crate::links;
use crate::model::Song;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// What's on somewhere else. `at`: where the song was when that was said (`since`).
#[derive(Clone)]
pub struct Far {
    song: Option<Song>,
    liked: bool,
    playing: bool,
    length: f64,
    volume: f64,
    shuffle: u8,
    repeat: u8,
    queue: Vec<(Song, bool, usize)>,
    at: f64,
    speed: f64,
    since: Instant,
}

impl Far {
    pub fn read(v: &Value) -> Far {
        let num = |k: &str| v[k].as_f64().unwrap_or(0.0);
        let song = |v: &Value| carry::song(&{
            let mut s = v.clone();
            if s.is_object() {
                s["LocalPath"] = Value::Null;
            }
            s
        });
        Far {
            song: song(&v["song"]), liked: v["liked"] == true, playing: v["playing"] == true, length: num("length").max(0.0), volume: num("volume").clamp(0.0, 1.0), shuffle: num("shuffle") as u8, repeat: num("repeat") as u8,
            queue: v["queue"].as_array().map(|q| q.iter().take(400).filter_map(|x| Some((song(&x["song"])?, x["queued"] == true, x["at"].as_u64()? as usize))).collect()).unwrap_or_default(),
            at: num("at"), speed: v["speed"].as_f64().unwrap_or(1.0), since: Instant::now(),
        }
    }

    pub fn moved(&mut self, v: &Value) {
        (self.at, self.playing, self.since) = (v["at"].as_f64().unwrap_or(0.0), v["playing"] == true, Instant::now());
    }

    pub fn title(&self) -> Option<&str> {
        self.song.as_ref().map(|s| s.title.as_str())
    }

    pub fn take_out(&mut self, queued: bool, at: usize) {
        self.queue.retain(|q| (q.1, q.2) != (queued, at));
    }

    pub fn shift(&mut self, from: usize, to: usize) {
        if from < self.queue.len() && to < self.queue.len() {
            let q = self.queue.remove(from);
            self.queue.insert(to, q);
        }
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    pub fn turn(&mut self) {
        self.playing = !self.playing;
    }

    pub fn turn_liked(&mut self) {
        self.liked = !self.liked;
    }

    pub fn turn_shuffle(&mut self) {
        self.shuffle = u8::from(self.shuffle == 0);
    }

    pub fn turn_repeat(&mut self) {
        self.repeat = (self.repeat + 1) % 3;
    }

    pub fn go(&mut self, to: f64) {
        self.at = to.max(0.0);
    }

    fn position(&self) -> f64 {
        let at = self.at + if self.playing { self.since.elapsed().as_secs_f64() * self.speed } else { 0.0 };
        if self.length > 0.0 { at.clamp(0.0, self.length) } else { at.max(0.0) }
    }
}

/// A song the way another device can use it: without the file that's only here, and with its cover.
pub fn taken(s: &Song) -> Value {
    let mut v = json!(s);
    if let Some(c) = links::cover(s).filter(|c| c.starts_with("http")) {
        v["ImageUrl"] = c.into();
    }
    v["LocalPath"] = Value::Null;
    v
}

/// (Of a very long list the songs around the one that was clicked.)
const MOST: usize = 3000;

impl App {
    /// Another device is controlled. (Not while a preview is drawn: that has a song of its own.)
    pub fn is_far(&self) -> bool {
        self.sync.driving.is_some() && self.staged.is_none()
    }

    fn far(&self) -> Option<&Far> {
        self.sync.there.get(self.sync.driving.as_ref()?)
    }

    /// What that device is called, and its system.
    pub fn far_device(&self) -> Option<(String, String)> {
        self.sync_who(self.sync.driving.as_deref()?)
    }

    /// The song that's on: here, or on the device that's controlled.
    pub fn now_song(&self) -> Option<Song> {
        if self.is_far() { self.far()?.song.clone() } else { self.current.clone() }
    }

    pub fn now_length(&self) -> f64 {
        if self.is_far() { self.far().map_or(0.0, |f| f.length) } else { self.length }
    }

    /// It's being fetched, or the device that's controlled is gone for a moment.
    pub fn now_loading(&self) -> bool {
        if self.is_far() { self.far().is_some() && !self.sync_reaches() } else { self.resolving && !self.hold }
    }

    pub fn now_shuffle(&self) -> bool {
        if self.is_far() { self.far().is_some_and(|f| f.shuffle > 0) } else { self.shuffle }
    }

    pub fn now_smart(&self) -> bool {
        if self.is_far() { self.far().is_some_and(|f| f.shuffle == 2) } else { self.smart }
    }

    pub fn now_repeat(&self) -> Repeat {
        if self.is_far() { [Repeat::Off, Repeat::All, Repeat::One][self.far().map_or(0, |f| f.repeat).min(2) as usize] } else { self.repeat }
    }

    pub fn now_volume(&self) -> f64 {
        if self.is_far() { self.far().map_or(0.0, |f| f.volume) } else { self.set.volume }
    }

    pub fn far_playing(&self) -> bool {
        self.far().is_some_and(|f| f.playing)
    }

    pub fn far_position(&self) -> f64 {
        self.far().map_or(0.0, Far::position)
    }

    pub fn far_coming(&self, max: usize) -> Vec<(Song, bool, usize)> {
        self.far().map_or(vec![], |f| f.queue.iter().take(max).cloned().collect())
    }

    /// Whether it's the song that's on over there, and a liked one: it's that device's library that counts.
    pub fn far_likes(&self, key: &str) -> Option<bool> {
        self.far().filter(|f| self.is_far() && f.song.as_ref().is_some_and(|s| s.key() == key)).map(|f| f.liked)
    }

    // ------------------------------------------------------------ what's clicked happens there

    /// Sends an order to the device that's controlled, if there is one. Returns whether that was it.
    pub fn far_do(&mut self, what: &str, more: Value, guess: impl FnOnce(&mut Far)) -> bool {
        let Some(name) = self.sync.driving.clone().filter(|_| self.staged.is_none()) else { return false };
        // (Shown at once, until the other one says how it is.)
        if let Some(f) = self.sync.there.get_mut(&name) {
            (f.at, f.since) = (f.position(), Instant::now());
            guess(f);
        }
        let mut v = json!({ "do": what });
        if let (Some(v), Some(more)) = (v.as_object_mut(), more.as_object()) {
            v.extend(more.clone());
        }
        if !self.sync_say(&name, v) {
            let who = self.sync_who(&name).unwrap_or_default().0;
            self.tell(&tf("{0} can't be reached", &[&who]));
        }
        self.actions.push(WindowAction::State);
        true
    }

    /// Starts a list of songs over there; None lets shuffle pick the first.
    pub fn far_start(&mut self, all: &[Song], at: Option<usize>, shuffled: Option<bool>, picked: bool) -> bool {
        if !self.is_far() || all.is_empty() {
            return self.is_far();
        }
        let from = at.unwrap_or(0).saturating_sub(300).min(all.len().saturating_sub(MOST));
        let part = &all[from..(from + MOST).min(all.len())];
        let first = at.map(|a| (a - from).min(part.len() - 1));
        let liked = first.is_some_and(|n| self.liked_keys.contains(&part[n].key()));
        self.far_do("start", json!({ "songs": part.iter().map(taken).collect::<Vec<_>>(), "at": first, "shuffled": shuffled, "picked": picked }), |f| {
            if let Some(n) = first {
                (f.song, f.liked, f.playing, f.at, f.length) = (Some(part[n].clone()), liked, true, 0.0, part[n].duration);
                f.queue = part.iter().enumerate().skip(n + 1).take(60).map(|(i, s)| (s.clone(), false, i)).collect();
            }
        })
    }

    pub fn far_queue(&mut self, songs: &[Song], next: bool) -> bool {
        if !self.is_far() || songs.is_empty() {
            return self.is_far();
        }
        let who = self.far_device().unwrap_or_default().0;
        self.far_do("add", json!({ "songs": songs.iter().take(MOST).map(taken).collect::<Vec<_>>(), "next": next }), |f| {
            let place = if next { 0 } else { f.queue.iter().filter(|q| q.1).count() };
            f.queue.splice(place..place, songs.iter().take(60).enumerate().map(|(n, s)| (s.clone(), true, n)));
        });
        self.done(&tf("Added to the queue on {0}", &[&who]));
        true
    }

    /// (Told while it's dragged, but not with every dot of it: the last one is sent a moment later.)
    pub fn far_loud(&mut self, v: f64) {
        let due = self.sync.loud.is_none_or(|t| t.elapsed() > Duration::from_millis(120));
        if due {
            self.sync.loud = Some(Instant::now());
            self.far_do("volume", json!({ "to": v }), |f| f.volume = v);
            return;
        }
        let Some(name) = self.sync.driving.clone() else { return };
        if let Some(f) = self.sync.there.get_mut(&name) {
            f.volume = v;
        }
        spawn(|| std::thread::sleep(Duration::from_millis(150)), move |app, _| {
            if app.sync.driving.as_ref() == Some(&name) && app.sync.there.get(&name).is_some_and(|f| f.volume == v) {
                app.sync_say(&name, json!({ "do": "volume", "to": v }));
            }
        });
    }

    /// From now on that device is controlled, or this PC plays for itself again.
    pub fn drive(&mut self, name: Option<String>) {
        if name == self.sync.driving {
            return;
        }
        if name.is_some() && self.sync.driving.is_none() && (self.playing() || self.now_loading()) {
            self.toggle_play(); // (two things playing at once, and keys for only one of them, would be odd)
        }
        self.sync.driving = name;
        match self.far_device() {
            Some((who, _)) => self.done(&tf("You're controlling {0}", &[&who])),
            None => self.tell(t("Back on this PC")),
        }
        self.far_turned();
    }

    /// Something else is on over there, or another device is controlled: the words, the cover and the window's title have to be the right ones.
    pub fn far_turned(&mut self) {
        match self.now_song() {
            Some(s) => {
                let length = self.now_length();
                if self.lyrics_for.as_ref().is_none_or(|l| l.0 != s.key() || (l.1 - length).abs() > 1.0) {
                    self.want_this_cover(&s);
                    self.load_lyrics(length);
                }
            }
            None => self.no_song(),
        }
        self.actions.push(WindowAction::Song);
    }

    /// It's gone. It may only be for a moment: until then Yield stays with it.
    pub fn far_gone(&mut self, name: &str) {
        if self.sync.driving.as_deref() != Some(name) {
            self.sync.there.remove(name);
            return;
        }
        let name = name.to_string();
        spawn(|| std::thread::sleep(Duration::from_secs(8)), move |app, _| {
            if app.sync.driving.as_ref() == Some(&name) && !app.sync_reaches() {
                let who = app.far_device().unwrap_or_default().0;
                app.far_stop(&name);
                app.tell(&tf("{0} can't be reached", &[&who]));
            }
        });
    }

    /// Nobody may control it any more, or it isn't attached.
    pub fn far_stop(&mut self, name: &str) {
        self.sync.there.remove(name);
        if self.sync.driving.as_deref() == Some(name) {
            self.sync.driving = None;
            self.far_turned();
        }
    }

    /// Who can be controlled, this PC first.
    pub fn far_menu(&mut self) -> Vec<Item> {
        let mut out = vec![];
        let driving = self.sync.driving.clone();
        out.push(Item::Do(if driving.is_none() { &icons::CHECK } else { &icons::COMPUTER }, t("This PC").into(), Box::new(|a| a.drive(None))));
        for (name, who, system, up) in self.sync_remotes() {
            let what = match self.sync.there.get(&name).and_then(|f| f.title()) {
                _ if !up => format!("{who}  ·  {}", t("Not in this network right now")),
                Some(title) => format!("{who}  ·  {title}"),
                None => who.clone(),
            };
            let icon = if driving.as_ref() == Some(&name) { &icons::CHECK } else { icon_of(&system) };
            out.push(Item::Do(icon, what, Box::new(move |a| if up { a.drive(Some(name)) } else { a.tell(&tf("{0} can't be reached", &[&who])) })));
        }
        out
    }
}

pub fn icon_of(system: &str) -> &'static icons::Icon {
    if matches!(system, "android" | "ios") { &icons::PHONE } else { &icons::COMPUTER }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_another_device_says_is_read() {
        let song = |t: &str| json!({ "Title": t, "Artist": "Somebody", "Duration": "00:03:20", "LocalPath": "C:/nowhere/x.mp3" });
        let mut f = Far::read(&json!({ "song": song("One"), "liked": true, "playing": true, "length": 200.0, "volume": 0.4, "shuffle": 2, "repeat": 1, "at": 30.0, "speed": 1.0, "queue": [{ "song": song("Two"), "queued": true, "at": 0 }, { "song": {}, "queued": false, "at": 1 }] }));
        assert_eq!((f.title(), f.liked, f.shuffle, f.repeat, f.queue.len()), (Some("One"), true, 2, 1, 1));
        assert!(f.song.as_ref().unwrap().local_path.is_none() && (30.0..31.0).contains(&f.position()));
        f.moved(&json!({ "at": 500.0, "playing": false }));
        assert_eq!(f.position(), 200.0);
        // Nothing's on, or it makes no sense.
        for v in [json!({}), json!({ "song": null, "queue": 7, "volume": "loud", "at": -5 })] {
            let f = Far::read(&v);
            assert!(f.song.is_none() && f.queue.is_empty() && f.position() == 0.0);
        }
    }
}
