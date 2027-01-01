// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Crossfade: the next song starts while the last one is still going, quietly at first, and takes over. There are two
//! players for that, which take turns. And what the speakers and headphones have of their own: an equalizer each.

use crate::app::{App, Repeat, Settings, post};
use crate::audio::{self, Player};
use crate::model::Song;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The longest one, in seconds.
pub const MOST: f64 = 12.0;

/// What a pair of headphones or speakers sounds like.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DeviceSound {
    pub id: String,
    pub name: String,
    pub eq_enabled: bool,
    pub eq_gains: Vec<f64>,
    pub bass: f64,
}

/// Which moment of a song the next one starts at, and how many seconds they're together. `to` is where it's really over, if
/// that's known: many songs end with silence.
pub fn moment(length: f64, to: Option<f64>, secs: f64, speed: f64) -> Option<f64> {
    // (A song that's hardly longer than that would be gone before it was there.)
    if secs <= 0.0 || length < 30.0 {
        return None;
    }
    let end = to.filter(|t| *t > length * 0.8 && *t <= length + 0.5).unwrap_or(length);
    Some((end - secs.min(MOST).min(length / 6.0) * speed).max(0.0))
}

/// Which of them it is, and the others stay as they are.
fn entry<'a>(all: &'a mut Vec<DeviceSound>, id: &str) -> &'a mut DeviceSound {
    let n = all.iter().position(|d| d.id == id).unwrap_or_else(|| {
        all.push(DeviceSound { id: id.into(), ..Default::default() });
        all.len() - 1
    });
    &mut all[n]
}

impl Settings {
    /// This device sounds the way it's set now.
    fn keep_device(&mut self, id: &str, name: Option<String>) {
        let (on, gains, bass) = (self.eq_enabled, self.eq_gains.clone(), self.bass);
        let d = entry(&mut self.device_sounds, id);
        (d.eq_enabled, d.eq_gains, d.bass) = (on, gains, bass);
        if let Some(n) = name {
            d.name = n;
        }
        // (Headphones from long ago don't pile up.)
        if self.device_sounds.len() > 40 {
            self.device_sounds.remove(0);
        }
    }

    /// The way this device was set the last time. One that's new starts out like the one before.
    fn take_device(&mut self, id: &str) {
        if let Some(d) = self.device_sounds.iter().find(|d| d.id == id) {
            (self.eq_enabled, self.eq_gains, self.bass) = (d.eq_enabled, d.eq_gains.clone(), d.bass);
        }
    }
}

impl App {
    fn new_player(&self) -> Arc<Player> {
        Arc::new(Player::new(|e| post(move |app| app.on_audio(e))))
    }

    /// Nothing of the song before is heard any more.
    pub fn hush(&mut self) {
        if let Some(o) = self.before.as_ref().filter(|o| o.loaded()) {
            o.stop();
        }
    }

    /// The next song gets the other player, and the one before plays on for now.
    pub fn take_turns(&mut self, secs: f64) -> u64 {
        self.hush();
        let new = self.before.take().unwrap_or_else(|| self.new_player());
        let number = new.stop();
        new.fade_in(Some(secs));
        new.set_volume(self.set.volume);
        new.set_calm(self.calm);
        self.before = Some(std::mem::replace(&mut self.player, new));
        self.sound_to_player();
        number
    }

    pub fn set_calm(&mut self, on: bool) {
        self.calm = on;
        self.player.set_calm(on);
        if let Some(b) = &self.before {
            b.set_calm(on);
        }
    }

    /// Everything the player has to know from Settings.
    pub fn sound_to_player(&mut self) {
        self.player.set_play_on_replug(self.set.pause_on_unplug && self.set.play_on_replug);
        self.player.set_fx(self.set.fx());
        self.player.set_pause_on_unplug(self.set.pause_on_unplug);
        self.player.set_device(self.set.output_device.clone());
        self.plan_blend();
    }

    /// Works out when the next song starts. (Said again whenever something changes about it.)
    pub fn plan_blend(&mut self) {
        let to = self.current.as_ref().and_then(|s| self.shape(s)).map(|s| s.to as f64);
        self.player.set_near(moment(self.length, to, self.set.crossfade, self.set.speed).filter(|_| self.player.loaded()));
    }

    /// The song has come to where the next one may start.
    pub fn near_the_end(&mut self) {
        if self.set.crossfade <= 0.0 || self.repeat == Repeat::One || self.resolving || !self.player.playing() || !self.has_next() || self.sample.id.is_some() {
            return;
        }
        let to = self.current.as_ref().and_then(|s| self.shape(s)).map_or(self.length, |s| (s.to as f64).min(self.length));
        let left = (to - self.player.position()) / self.set.speed.max(0.1);
        // (Somebody jumped to the last moments of it: then it just ends.)
        if left < 0.8 {
            return;
        }
        self.listened_whole();
        self.blending = Some(left.min(self.set.crossfade).min(MOST));
        self.skip(false);
        self.blending = None;
    }

    /// Where a song starts when it's blended in: not with its silence.
    pub fn starts_at(&self, s: &Song) -> f64 {
        self.shape(s).map_or(0.0, |s| (s.from as f64 - 0.05).clamp(0.0, 12.0))
    }

    /// It plays on something else now.
    pub fn plays_on(&mut self, id: String) {
        let before = self.output.replace(id.clone());
        if before.as_ref() == Some(&id) || !self.set.sound_by_device {
            return;
        }
        // (A song with a sound of its own keeps that, and the device gets what's usual.)
        let mut set = self.usual_settings();
        if let Some(b) = before.filter(|b| !set.device_sounds.iter().any(|d| d.id == *b)) {
            set.keep_device(&b, None);
        }
        set.take_device(&id);
        let known = set.device_sounds.iter().any(|d| d.id == id);
        self.set.device_sounds = set.device_sounds.clone();
        if known {
            self.take_usual_sound(&set);
            self.player.set_fx(self.set.fx());
        }
        self.save_settings();
        self.name_device(id);
    }

    /// Asks the system what it's called. (That can take a moment.)
    fn name_device(&self, id: String) {
        std::thread::spawn(move || {
            let name = audio::outputs().into_iter().find(|o| o.0 == id).map(|o| o.1);
            post(move |app| {
                if let Some(n) = name {
                    if let Some(d) = app.set.device_sounds.iter_mut().find(|d| d.id == id) {
                        d.name = n.clone();
                    }
                    app.output_called = Some((id, n));
                }
            });
        });
    }

    /// The equalizer or the bass was changed: it's this device's from now on.
    pub fn keep_for_device(&mut self) {
        if !self.set.sound_by_device {
            return;
        }
        // (What's only for this song isn't the device's.)
        let Some(id) = self.output.clone().filter(|_| !self.own_sound()) else { return };
        let name = self.output_called.as_ref().filter(|o| o.0 == id).map(|o| o.1.clone());
        let asks = name.is_none();
        self.set.keep_device(&id, name);
        if asks {
            self.name_device(id);
        }
    }

    /// Other speakers or headphones were picked.
    pub fn other_output(&mut self) {
        if self.set.sound_by_device {
            self.look_at_output();
        }
        self.apply_sound();
    }

    /// Finds out what it plays on before anything has played.
    pub fn look_at_output(&mut self) {
        let Some(id) = self.set.output_device.clone().or_else(crate::speakers::default_id) else { return };
        self.plays_on(id.clone());
        if self.output_called.as_ref().is_none_or(|o| o.0 != id) {
            self.name_device(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_song_starts_in_time() {
        assert_eq!(moment(200.0, None, 0.0, 1.0), None);
        assert_eq!(moment(200.0, None, 6.0, 1.0), Some(194.0));
        // It ends with five seconds of nothing.
        assert_eq!(moment(200.0, Some(195.0), 6.0, 1.0), Some(189.0));
        // (A quiet last third isn't the end of it.)
        assert_eq!(moment(200.0, Some(120.0), 6.0, 1.0), Some(194.0));
        assert_eq!(moment(200.0, None, 6.0, 2.0), Some(188.0));
        assert_eq!(moment(36.0, None, 12.0, 1.0), Some(30.0));
        assert_eq!(moment(12.0, None, 6.0, 1.0), None);
    }

    #[test]
    fn every_device_keeps_its_own_sound() {
        let mut s = Settings { eq_enabled: true, eq_gains: vec![3.0; 10], bass: 40.0, ..Default::default() };
        s.keep_device("headphones", Some("My headphones".into()));
        s.take_device("speakers"); // (new: it goes on as it was)
        assert_eq!((s.bass, s.eq_gains.clone()), (40.0, vec![3.0; 10]));
        (s.bass, s.eq_enabled) = (0.0, false);
        s.keep_device("speakers", None);
        s.take_device("headphones");
        assert_eq!((s.bass, s.eq_enabled, s.device_sounds.len()), (40.0, true, 2));
        s.take_device("speakers");
        assert_eq!((s.bass, s.eq_enabled), (0.0, false));
        assert_eq!(s.device_sounds[0].name, "My headphones");
    }
}
