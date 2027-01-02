// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The video that belongs to a song, and which moment of it goes with which of the song. A music video has an intro, a cut,
//! or a scene in the middle that the song doesn't: so what's heard in both is compared, and that also says whether it's
//! the same recording at all.

use crate::decode::Decoder;
use crate::model::Song;
use crate::net::{self, Error, Result};
use crate::store;
use crate::yt::{Source, YT};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Empty if there's none.
    pub id: String,
    /// From this second of the song on, the video is this many seconds ahead of it.
    pub parts: Vec<(f64, f64)>,
    /// When it was looked for, in days.
    looked: i64,
}

const FILE: &str = "videos.json";
/// For how many days a song without a video is believed to have none, and how many songs are remembered.
const AGAIN: i64 = 14;
const MOST: usize = 3000;

static KNOWN: LazyLock<Mutex<HashMap<String, Clip>>> = LazyLock::new(|| Mutex::new(store::load(FILE)));

impl Clip {
    /// The part this moment of the song is in: how far ahead the video is, and when the next one starts.
    pub fn part(&self, at: f64) -> (f64, f64) {
        let n = self.parts.iter().rposition(|p| p.0 <= at).unwrap_or(0);
        (self.parts.get(n).map_or(0.0, |p| p.1), self.parts.get(n + 1).map_or(f64::INFINITY, |p| p.0))
    }
}

/// The song's video. Looked for once, and remembered.
pub fn find(t: &Song, closed: &Arc<AtomicBool>) -> Result<Option<Clip>> {
    // One at a time: the next song's may be looked for already when it comes on.
    static LOOKING: Mutex<()> = Mutex::new(());
    let today = store::now_secs() / 86_400;
    let key = t.key();
    let known = || KNOWN.lock().unwrap().get(&key).filter(|c| !c.id.is_empty() || today - c.looked < AGAIN).cloned();
    if let Some(c) = known() {
        return Ok(Some(c).filter(|c| !c.id.is_empty()));
    }
    let _one = LOOKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = known() {
        return Ok(Some(c).filter(|c| !c.id.is_empty()));
    }
    let found = look(t, closed)?;
    if closed.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut all = KNOWN.lock().unwrap();
    if all.len() >= MOST {
        let oldest = all.iter().min_by_key(|(_, c)| c.looked).map(|(k, _)| k.clone());
        oldest.map(|k| all.remove(&k));
    }
    all.insert(key.clone(), Clip { looked: today, ..found.clone().unwrap_or_default() });
    store::save(FILE, &*all);
    Ok(found)
}

fn look(t: &Song, closed: &Arc<AtomicBool>) -> Result<Option<Clip>> {
    // What plays may be a video itself.
    if t.local_path.is_none() {
        let id = YT.video_id(t)?;
        if YT.moves(&id)? {
            return Ok(Some(Clip { id, parts: vec![(0.0, 0.0)], looked: 0 }));
        }
    }
    // (A video is only looked for while there's room for a search nobody waits for.)
    if !net::room_to_search() {
        return Err(Error::Refused("no search for a video right now".into()));
    }
    let mut song = None;
    for c in YT.official_videos(t)?.into_iter().take(3) {
        if closed.load(Ordering::Relaxed) {
            break;
        }
        if !YT.moves(&c.id).unwrap_or(false) {
            continue; // a picture that stands still
        }
        if song.is_none() {
            song = Some(prints(&YT.audio(t)?, closed));
        }
        let video = prints(&YT.sound_of(&c.id)?, closed);
        let (parts, alike) = line_up(song.as_ref().unwrap(), &video);
        store::log(&format!("video: {} for {}: {:.2} alike, {:?} ({} and {} s)", c.id, t.title, alike, parts, song.as_ref().unwrap().len() / FINE, video.len() / FINE));
        if alike >= ALIKE {
            return Ok(Some(Clip { id: c.id, parts, looked: 0 }));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------- what's heard

const BANDS: usize = 5;
/// How many prints there are of a second, and of how many each rough one is.
const FINE: usize = 50;
const ROUGH: usize = 5;
/// How alike two have to be to be the same recording (the same one is 0.6 and more, another one hardly 0.2).
pub const ALIKE: f32 = 0.36;

type Print = [f32; BANDS];

/// How the loudness of a few ranges moves, fifty times a second.
pub fn prints(source: &Source, closed: &Arc<AtomicBool>) -> Vec<Print> {
    let Ok(mut d) = Decoder::open(source, closed.clone()) else { return vec![] };
    let step = d.rate as usize / FINE;
    let soft = [120.0f32, 350.0, 900.0, 2200.0, 5500.0].map(|hz| 1.0 - (-std::f32::consts::TAU * hz / d.rate as f32).exp());
    let mut low = [[0f32; 2]; BANDS];
    let mut out: Vec<Print> = Vec::with_capacity(15_000);
    let mut buf = vec![0f32; step * 2];
    while let Ok(n) = d.read(&mut buf) {
        if n < buf.len() || out.len() > FINE * 1500 || closed.load(Ordering::Relaxed) {
            break;
        }
        let mut sum = [0f32; BANDS];
        for f in buf.chunks_exact(2) {
            let x = f[0] + f[1];
            let mut under = 0.0;
            for (b, l) in low.iter_mut().enumerate() {
                l[0] += (x - l[0]) * soft[b];
                l[1] += (l[0] - l[1]) * soft[b];
                let v = l[1] - under;
                under = l[1];
                sum[b] += v * v;
            }
        }
        out.push(sum.map(|s| (s / step as f32 + 1e-7).ln()));
    }
    // Only how it moves counts, not how loud it is: another master, or a quieter upload, is still the same.
    let half = FINE / 2;
    let mut total = vec![[0f64; BANDS]; out.len() + 1];
    for (i, p) in out.iter().enumerate() {
        total[i + 1] = std::array::from_fn(|b| total[i][b] + p[b] as f64);
    }
    (0..out.len()).map(|i| {
        let (a, z) = (i.saturating_sub(half), (i + half + 1).min(out.len()));
        std::array::from_fn(|b| (out[i][b] - ((total[z][b] - total[a][b]) / (z - a) as f64) as f32).clamp(-3.0, 3.0))
    }).collect()
}

fn rough(p: &[Print]) -> Vec<Print> {
    p.chunks_exact(ROUGH).map(|c| std::array::from_fn(|b| c.iter().map(|p| p[b]).sum::<f32>() / ROUGH as f32)).collect()
}

fn dot(a: &[Print], b: &[Print]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (0..BANDS).map(|i| a[i] * b[i]).sum::<f32>()).sum()
}

/// Which moment of `video` goes with which of `song`, as the parts of a `Clip`; and how alike the two are, up to 1.
pub fn line_up(song: &[Print], video: &[Print]) -> (Vec<(f64, f64)>, f32) {
    // Every few seconds of the song are held against all of the video.
    const LONG: usize = 60; // in rough prints: 6 s
    const STEP: usize = 30;
    let (a, b) = (rough(song), rough(video));
    if a.len() < LONG * 2 || b.len() < LONG * 2 {
        return (vec![], 0.0);
    }
    let windows = (a.len() - LONG) / STEP + 1;
    let places = b.len() - LONG + 1;
    let mut energy = vec![0f32; b.len() + 1];
    for (i, p) in b.iter().enumerate() {
        energy[i + 1] = energy[i] + dot(&[*p], &[*p]);
    }
    // The path through them that's the most alike. It may jump, if that's worth it for more than a moment: one chorus is
    // like the next, and that alone is no reason to.
    const JUMP: f32 = 2.2;
    let shift = a.len(); // so how far ahead it is counts from 0
    let all = a.len() + b.len();
    let (mut best, mut from) = (vec![0f32; all], Vec::with_capacity(windows));
    let mut scores = Vec::with_capacity(windows);
    for w in 0..windows {
        let at = w * STEP;
        let mine = &a[at..at + LONG];
        let loud = dot(mine, mine);
        let score: Vec<f32> = (0..places).map(|p| dot(mine, &b[p..p + LONG]) / (loud * (energy[p + LONG] - energy[p])).sqrt().max(0.5)).collect();
        let top = best.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)).map_or((0, 0.0), |(i, v)| (i, *v));
        let mut now = vec![0f32; all];
        let mut came = vec![0u32; all];
        for lag in 0..all {
            let near = (lag.saturating_sub(1)..=(lag + 1).min(all - 1)).max_by(|x, y| (best[*x] - if *x == lag { 0.0 } else { 0.05 }).total_cmp(&(best[*y] - if *y == lag { 0.0 } else { 0.05 }))).unwrap();
            let (prev, v) = if best[near] >= top.1 - JUMP { (near, best[near]) } else { (top.0, top.1 - JUMP) };
            let place = (at + lag).checked_sub(shift).filter(|p| *p < places);
            now[lag] = v + place.map_or(0.0, |p| score[p]);
            came[lag] = prev as u32;
        }
        best = now;
        from.push(came);
        scores.push(score);
    }
    let mut lag = best.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)).map_or(0, |b| b.0);
    let mut path = vec![0usize; windows];
    for w in (0..windows).rev() {
        path[w] = lag;
        lag = from[w][lag] as usize;
    }
    let seen: Vec<f32> = (0..windows).filter_map(|w| (w * STEP + path[w]).checked_sub(shift).filter(|p| *p < places).map(|p| scores[w][p])).collect();
    if seen.len() * 3 < windows {
        return (vec![], 0.0); // hardly anything of the song is in it
    }
    // (The middle one, so a scene that talks over the song doesn't count against it.)
    let alike = { let mut s = seen.clone(); s.sort_by(f32::total_cmp); s[s.len() / 2] };

    // One part for each stretch that's as far ahead.
    let mut runs: Vec<(usize, usize, usize)> = vec![]; // first window, the one after its last, lag
    for w in 0..windows {
        match runs.last_mut() {
            Some(r) if r.2.abs_diff(path[w]) <= 1 => r.1 = w + 1,
            _ => runs.push((w, w + 1, path[w])),
        }
    }
    let mut parts: Vec<(f64, f64)> = vec![];
    for (n, r) in runs.iter().enumerate() {
        // Where one goes over into the next: where that's the most alike on both sides.
        let start = if n == 0 { 0 } else {
            let before = runs[n - 1];
            let (lo, hi) = ((before.1 - 1) * STEP, (r.0 * STEP + LONG).min(a.len()));
            let one = |t: usize, lag: usize| (t + lag).checked_sub(shift).filter(|p| *p < b.len()).map_or(0.0, |p| dot(&a[t..t + 1], &b[p..p + 1]));
            let mut sum: f32 = (lo..hi).map(|t| one(t, r.2)).sum();
            let mut top = (sum, lo);
            for t in lo..hi {
                sum += one(t, before.2) - one(t, r.2);
                if sum > top.0 {
                    top = (sum, t + 1);
                }
            }
            top.1
        };
        // How far ahead it is, to a fiftieth of a second.
        let end = (r.1 * STEP + LONG).min(a.len());
        let (s, e) = (start * ROUGH, end * ROUGH);
        let middle = (r.2 as i64 - shift as i64) * ROUGH as i64;
        let fine = (middle - 12..=middle + 12).max_by(|x, y| {
            let sum = |ahead: i64| {
                let from = (s as i64).max(-ahead).max(0) as usize;
                let to = (e as i64).min(video.len() as i64 - ahead).max(0) as usize;
                if to > from { dot(&song[from..to], &video[(from as i64 + ahead) as usize..(to as i64 + ahead) as usize]) } else { f32::MIN }
            };
            sum(*x).total_cmp(&sum(*y))
        }).unwrap_or(middle);
        parts.push((if n == 0 { 0.0 } else { start as f64 * ROUGH as f64 / FINE as f64 }, fine as f64 / FINE as f64));
    }
    (parts, alike)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something that sounds like music: beats that aren't all the same, and never the same ones twice.
    fn music(seconds: usize, mut seed: u64) -> Vec<Print> {
        let mut dice = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 40) as f32 / 16_777_216.0 - 0.5 };
        let mut now = [0f32; BANDS];
        (0..seconds * FINE).map(|i| {
            for v in &mut now {
                *v *= 0.86;
                if i % 12 == 0 { *v += dice() * 4.0 }
            }
            now
        }).collect()
    }

    fn noisy(p: &[Print], much: f32) -> Vec<Print> {
        p.iter().zip(music(p.len() / FINE + 1, 99)).map(|(a, b)| std::array::from_fn(|i| a[i] + b[i] * much)).collect()
    }

    #[test]
    fn an_intro_and_a_scene_in_the_middle() {
        let song = music(180, 1);
        // 12.34 s of something else, 80 s of the song, a scene of 21 s, and the rest.
        let mut video = music(20, 2)[..617].to_vec();
        video.extend(&song[..80 * FINE]);
        video.extend(music(21, 3));
        video.extend(&song[80 * FINE..]);
        let (parts, alike) = line_up(&song, &noisy(&video, 0.4));
        assert!(alike > 0.7, "{alike}");
        assert!(parts.len() == 2 && (parts[0].1 - 12.34).abs() < 0.03 && (parts[1].1 - 33.34).abs() < 0.03 && (parts[1].0 - 80.0).abs() < 0.5, "{parts:?}");
        // One that starts later than the song does.
        let (parts, alike) = line_up(&song, &song[15 * FINE..]);
        assert!(alike > 0.9 && parts == [(0.0, -15.0)], "{parts:?}");
        // Another recording isn't it.
        assert!(line_up(&song, &music(200, 7)).1 < ALIKE);
        assert_eq!(line_up(&song[..100], &song).1, 0.0);
    }

    #[test]
    fn the_part_that_counts() {
        let c = Clip { parts: vec![(0.0, 12.0), (80.0, 33.0)], ..Default::default() };
        assert_eq!((c.part(0.0), c.part(79.9), c.part(80.0)), ((12.0, 80.0), (12.0, 80.0), (33.0, f64::INFINITY)));
        assert_eq!(Clip::default().part(5.0), (0.0, f64::INFINITY));
    }
}
