// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What you skip, and what that says. A song skipped again and again isn't picked any more. An artist only counts less when
//! most of their songs are skipped: whoever hears one artist all day and skips a few songs still gets that artist.
//! It's worked out from the history on this PC, and stays there.

use crate::home::days_since;
use crate::model::*;
use crate::taste::title_key;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

/// After this many days a skip or a play counts half as much, so everything gets another chance some day: a song skipped
/// twice after a month, one skipped three times after three.
const LIFE: f64 = 120.0;
/// From here on a song isn't picked.
const ENOUGH: f64 = 1.7;

#[derive(Default)]
pub struct Habits {
    /// (Who and what, the way they're written, for the list in Settings.)
    songs: HashMap<String, (String, String)>,
    /// How much an artist is still picked: 1 is as usual, 0 not at all.
    artists: HashMap<String, (f64, String)>,
}

static NOW: LazyLock<Mutex<Arc<Habits>>> = LazyLock::new(Default::default);

pub fn now() -> Arc<Habits> {
    NOW.lock().unwrap().clone()
}

/// How much this was a skip, or a play: below zero and above it.
pub fn signal(l: &Listen) -> f64 {
    match l.fraction {
        f if f >= 0.8 => 1.0,
        f if f >= 0.4 => 0.5,
        _ if l.seconds < 30.0 => -1.0,
        _ => -0.35,
    }
}

/// Looks for a certain song: one after the other, a few seconds each. That says little about the ones on the way.
fn searching(heard: &[Listen]) -> HashSet<usize> {
    let mut out = HashSet::new();
    let mut from = 0;
    for n in 0..=heard.len() {
        if heard.get(n).is_some_and(|l| l.seconds <= 6.0 && l.fraction < 0.4) {
            continue;
        }
        if n - from >= 4 {
            out.extend(from..n);
        }
        from = n + 1;
    }
    out
}

/// `heard` has the newest first. `again`: what was allowed once more, and when; skips from before that are forgotten.
pub fn learn(heard: &[Listen], liked: &[Song], again: &BTreeMap<String, String>) -> Habits {
    #[derive(Default)]
    struct Count {
        skips: f64,
        plays: f64,
        name: (String, String),
    }
    let mut songs: HashMap<String, Count> = HashMap::new();
    let searching = searching(heard);
    for (n, l) in heard.iter().enumerate() {
        let (key, who) = (title_key(&l.title, &l.artist), main(&l.artist));
        let forgiven = |k: &str| again.get(k).is_some_and(|at| *at > l.at_utc);
        let s = signal(l) * 0.5f64.powf(days_since(&l.at_utc) / LIFE) * if searching.contains(&n) { 0.3 } else { 1.0 };
        let c = songs.entry(key.clone()).or_insert_with(|| Count { name: (l.title.clone(), l.artist.clone()), ..Default::default() });
        if s > 0.0 { c.plays += s } else if !forgiven(&key) && !forgiven(&who) { c.skips -= s }
    }
    let loved: HashSet<String> = liked.iter().map(|s| title_key(&s.title, &s.artist)).collect();
    let mut artists: HashMap<String, (f64, f64, u32, String)> = HashMap::new();
    for (key, c) in &songs {
        let a = artists.entry(main(&c.name.1)).or_insert_with(|| (0.0, 0.0, 0, crate::model::names(&c.name.1).into_iter().next().unwrap_or_default()));
        // (One song that's skipped ten times is still only one song.)
        a.0 += (c.skips - c.plays * 0.5).clamp(0.0, 1.0);
        a.1 += c.plays;
        a.2 += u32::from(c.skips > 0.5 && c.skips > c.plays && !loved.contains(key));
    }
    for s in liked {
        if let Some(a) = artists.get_mut(&main(&s.artist)) {
            a.1 += 3.0;
        }
    }
    let artists = artists.into_iter().filter(|(k, a)| a.2 >= 3 && !k.is_empty()).filter_map(|(k, (skips, plays, _, name))| {
        let share = skips / (skips + plays + 1.0);
        let left = (1.0 - (share - 0.45) / 0.35).clamp(0.0, 1.0);
        (left < 1.0).then_some((k, (left, name)))
    }).collect();
    let songs = songs.into_iter().filter(|(k, c)| c.skips - c.plays * 0.8 >= ENOUGH && !loved.contains(k)).map(|(k, c)| (k, c.name)).collect();
    Habits { songs, artists }
}

fn main(artist: &str) -> String {
    crate::model::names(artist).into_iter().next().unwrap_or_default().to_lowercase()
}

impl Habits {
    /// Whether Yield leaves it out of what it picks.
    pub fn out(&self, s: &Track) -> bool {
        if self.songs.is_empty() && self.artists.is_empty() {
            return false;
        }
        let key = title_key(&s.title, &s.artist);
        if self.songs.contains_key(&key) {
            return true;
        }
        // (An artist who counts half: half of their songs, and always the same ones.)
        let left = self.artist(&main(&s.artist));
        left < 1.0 && (crate::ui::id(&key) % 100) as f64 >= left * 100.0
    }

    pub fn artist(&self, name: &str) -> f64 {
        self.artists.get(&name.to_lowercase()).map_or(1.0, |a| a.0)
    }

    /// What's left out, for Settings: what it's allowed again by, its name, and whose song it is.
    pub fn list(&self) -> Vec<(String, String, String)> {
        let artists = self.artists.iter().filter(|a| a.1.0 <= 0.3).map(|(k, a)| (k.clone(), a.1.clone(), String::new()));
        let mut all: Vec<_> = self.songs.iter().map(|(k, n)| (k.clone(), n.0.clone(), n.1.clone())).chain(artists).collect();
        all.sort_by(|a, b| a.2.is_empty().cmp(&b.2.is_empty()).reverse().then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        all
    }
}

impl crate::app::App {
    /// Something was listened to, or allowed again. What's now left out goes from what Yield put in the queue, too.
    pub fn learn_habits(&mut self) {
        let new = Arc::new(if self.set.taste.use_skips { learn(&self.listening, &self.liked, &self.set.taste.again) } else { Habits::default() });
        let old = std::mem::replace(&mut *NOW.lock().unwrap(), new.clone());
        if new.songs.keys().any(|k| !old.songs.contains_key(k)) || new.artists.iter().any(|(k, a)| a.0 < old.artist(k)) {
            self.drop_from_queue(&crate::taste::rules());
        }
    }

    pub fn another_chance(&mut self, key: &str) {
        let now = crate::store::now_iso();
        self.set.taste.again.retain(|_, at| days_since(at) < 2.0 * LIFE);
        self.set.taste.again.insert(key.into(), now);
        self.save_settings();
        self.learn_habits();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(days: i64) -> String {
        let t = crate::store::now_secs() - days * 86_400;
        let (y, m, d) = crate::store::civil(t.div_euclid(86_400));
        format!("{y:04}-{m:02}-{d:02}T12:00:00Z")
    }

    fn heard(who: &str, what: &str, secs: f64, days: i64) -> Listen {
        Listen { title: what.into(), artist: who.into(), seconds: secs, fraction: secs / 200.0, at_utc: at(days), ..Default::default() }
    }

    fn song(who: &str, what: &str) -> Track {
        Track { title: what.into(), artist: who.into(), ..Default::default() }
    }

    fn of(all: &[Listen]) -> Habits {
        learn(all, &[], &BTreeMap::new())
    }

    #[test]
    fn a_song_skipped_twice_is_out_and_once_isnt() {
        let h = of(&[heard("A", "One", 9.0, 0), heard("B", "Two", 12.0, 0), heard("A", "Other", 200.0, 1), heard("A", "One", 11.0, 2)]);
        assert!(h.out(&song("A", "One")) && h.out(&song("A, C", "One (Live)")) && !h.out(&song("B", "Two")) && !h.out(&song("A", "Other")));
        // Heard to its end as often: it's only skipped sometimes.
        assert!(!of(&[heard("A", "One", 9.0, 0), heard("A", "One", 200.0, 1), heard("A", "One", 200.0, 1), heard("A", "One", 9.0, 2)]).out(&song("A", "One")));
        // Long ago: it gets another chance.
        assert!(!of(&[heard("A", "One", 9.0, 60), heard("A", "One", 9.0, 61)]).out(&song("A", "One")));
        // Liked songs stay, however often they're skipped.
        let skipped = [heard("A", "One", 9.0, 0), heard("A", "One", 9.0, 0), heard("A", "One", 9.0, 0)];
        assert!(!learn(&skipped, &[Arc::new(song("A", "One"))], &BTreeMap::new()).out(&song("A", "One")));
    }

    #[test]
    fn a_few_skips_dont_take_away_the_artist_somebody_hears_all_day() {
        let mut all: Vec<Listen> = (0..60).map(|n| heard("Ye", &format!("Song {}", n % 20), 200.0, n / 6)).collect();
        for n in 0..8 {
            all.insert(n * 5, heard("Ye", &format!("Skip {}", n % 4), 8.0, 0));
        }
        let h = of(&all);
        assert_eq!(h.artist("Ye"), 1.0);
        assert!(h.out(&song("Ye", "Skip 1")) && !h.out(&song("Ye", "A new one")) && !h.out(&song("Ye", "Song 3")));
    }

    #[test]
    fn an_artist_whose_songs_are_all_skipped_goes() {
        let skips = |n: usize| (0..n).flat_map(|n| [heard("No", &format!("Song {n}"), 15.0, 1), heard("Yes", "Good", 200.0, 1)]).collect::<Vec<_>>();
        assert_eq!(of(&skips(2)).artist("no"), 1.0);
        let (three, five) = (of(&skips(3)).artist("no"), of(&skips(5)).artist("no"));
        assert!(three > 0.0 && three < 0.3 && five == 0.0, "{three} {five}");
        let h = of(&skips(5));
        assert!(h.out(&song("No", "Never heard")) && h.artist("yes") == 1.0);
        assert_eq!(h.list().iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["No"]);
        // Allowed again: what was skipped before that is forgotten.
        let again = BTreeMap::from([("no".to_string(), at(0))]);
        assert_eq!(learn(&skips(5), &[], &again).artist("no"), 1.0);
    }

    #[test]
    fn looking_for_a_song_isnt_disliking_the_others() {
        let all: Vec<Listen> = (0..2).flat_map(|_| (0..7).map(|n| heard("A", &format!("Song {n}"), 2.0, 0)).chain([heard("A", "That one", 200.0, 0)])).collect();
        let h = of(&all);
        assert!((0..7).all(|n| !h.out(&song("A", &format!("Song {n}")))));
    }
}
