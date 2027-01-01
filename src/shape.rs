// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! How loud a song is from its start to its end: for a progress bar that is the song, and to know where it's really over
//! when one song blends into the next. It's worked out once, from the song that's here anyway, and kept in a small file.

use crate::app::App;
use crate::decode::Decoder;
use crate::gfx::*;
use crate::model::Song;
use crate::store;
use crate::ui::{Cursor, Scroll, Ui, ease_out, id};
use crate::yt::Source;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Into how many pieces a song is cut.
const PIECES: usize = 200;
/// How many songs' files are kept.
const MOST: usize = 4000;

pub struct Shape {
    /// How loud each piece is, 0 to 1: the loudest of them is 1.
    pub loud: Vec<f32>,
    /// The seconds where something is heard for the first and for the last time.
    pub from: f32,
    pub to: f32,
}

/// The ones of the songs that play and come next.
#[derive(Default)]
pub struct Shapes {
    /// (None: it's being worked out, or can't be.)
    all: HashMap<String, Option<Arc<Shape>>>,
}

fn file(key: &str) -> PathBuf {
    store::LOCAL.join("shapes").join(crate::hash::sha256(key.as_bytes())[..10].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

impl Shape {
    fn read(key: &str) -> Option<Shape> {
        let b = std::fs::read(file(key)).ok().filter(|b| b.len() == PIECES + 8)?;
        let n = |at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        Some(Shape { from: n(0), to: n(4), loud: b[8..].iter().map(|v| *v as f32 / 255.0).collect() })
    }

    fn keep(&self, key: &str) {
        let f = file(key);
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let mut b = [self.from.to_le_bytes(), self.to.to_le_bytes()].concat();
        b.extend(self.loud.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        let _ = std::fs::write(&f, b);
    }

    /// Out of how strong each short moment of a song is (`long` of them make a second).
    fn of(moments: &[f32], long: f32) -> Option<Shape> {
        if moments.len() < 50 {
            return None;
        }
        let mut sorted = moments.to_vec();
        sorted.sort_by(f32::total_cmp);
        let top = sorted[sorted.len() * 97 / 100].max(1e-4);
        // (A fortieth of the loud parts can hardly be heard after them.)
        let heard = |v: &f32| *v > top * 0.025;
        let from = moments.iter().position(heard).unwrap_or(0) as f32 / long;
        let to = (moments.iter().rposition(heard).unwrap_or(moments.len() - 1) + 1) as f32 / long;
        let each = moments.len() as f32 / PIECES as f32;
        let loud = (0..PIECES).map(|n| {
            let (a, b) = ((n as f32 * each) as usize, (((n + 1) as f32 * each) as usize).min(moments.len()));
            let part = &moments[a.min(b.saturating_sub(1))..b.max(a + 1).min(moments.len())];
            // Between how strong it is on the whole and its strongest moment, so drums show.
            let (mean, most) = (part.iter().sum::<f32>() / part.len().max(1) as f32, part.iter().fold(0f32, |m, v| m.max(*v)));
            // (What's half as strong is half as loud to nobody: it's spread out, or every song would be a block.)
            (((mean * 0.65 + most * 0.35) / top).clamp(0.0, 1.0)).powf(1.35)
        }).collect::<Vec<f32>>();
        let most = loud.iter().fold(0.01f32, |m, v| m.max(*v));
        Some(Shape { loud: loud.into_iter().map(|v| v / most).collect(), from, to })
    }

    /// Goes through the whole song. Waits for what isn't here yet.
    fn work(source: &Source) -> Option<Shape> {
        let mut d = Decoder::open(source, Arc::new(AtomicBool::new(false))).ok()?;
        let every = d.rate as usize / 20; // (fifty thousandths of a second)
        let mut block = vec![0f32; every * 2];
        let mut moments = vec![];
        loop {
            let n = d.read(&mut block).ok()?;
            if n > 0 {
                moments.push((block[..n].iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt());
            }
            if n < block.len() {
                break;
            }
            // (Nobody waits for it: the rest of the PC goes first.)
            if moments.len() % 100 == 0 {
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
        }
        Shape::of(&moments, 20.0)
    }
}

fn tidy() {
    let Ok(all) = std::fs::read_dir(store::LOCAL.join("shapes")) else { return };
    let mut all: Vec<_> = all.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    if all.len() > MOST {
        all.sort();
        all[..all.len() - MOST * 9 / 10].iter().for_each(|f| drop(std::fs::remove_file(&f.1)));
    }
}

impl App {
    /// Whether anything needs to know how loud songs are.
    fn wants_shapes(&self) -> bool {
        self.set.bar_wave || self.set.crossfade > 0.0
    }

    /// What's known about the song from another time is there right away, before it plays.
    pub fn know_shape(&mut self) {
        let Some(key) = self.current.as_ref().map(|s| s.key()).filter(|_| self.wants_shapes()) else { return };
        if !self.shapes.all.contains_key(&key) {
            if let Some(s) = Shape::read(&key) {
                self.shapes.all.insert(key, Some(Arc::new(s)));
            }
        }
    }

    /// The song that plays, once it's here or this was turned on.
    pub fn learn_shapes(&mut self) {
        self.know_shape();
        if let Some(s) = self.current.clone().filter(|_| self.player.loaded()) {
            self.learn_shape(&s, &[]);
        }
    }

    pub fn shape(&self, s: &Song) -> Option<Arc<Shape>> {
        self.shapes.all.get(&s.key()).cloned().flatten()
    }

    /// The playing song is here: how loud it is gets looked up, or worked out. `others` are kept as well.
    pub fn learn_shape(&mut self, s: &Song, others: &[Song]) {
        let key = s.key();
        self.shapes.all.retain(|k, _| *k == key || others.iter().any(|o| o.key() == *k));
        if !self.wants_shapes() || self.shapes.all.contains_key(&key) {
            return;
        }
        self.shapes.all.insert(key.clone(), None);
        let s = s.clone();
        let _ = std::thread::Builder::new().name("shape".into()).spawn(move || {
            let found = Shape::read(&key).or_else(|| {
                crate::memory::step_back();
                let new = Shape::work(&crate::yt::YT.audio(&s).ok()?)?;
                new.keep(&key);
                tidy();
                Some(new)
            });
            if let Some(f) = found {
                crate::app::post(move |app| {
                    if let Some(x) = app.shapes.all.get_mut(&key) {
                        *x = Some(Arc::new(f));
                    }
                    app.plan_blend();
                });
            }
        });
    }

    /// For pictures: a song that's made up, with a quiet start, a drop and a break.
    pub fn pretend_shape(&mut self) {
        let Some(s) = &self.current else { return };
        self.shapes.all.insert(s.key(), Some(Arc::new(made_up(self.length as f32))));
    }
}

fn made_up(to: f32) -> Shape {
    let loud = (0..PIECES).map(|n| {
        let t = n as f32 / PIECES as f32;
        let part = if t < 0.09 { 0.22 + t * 3.0 } else if t < 0.3 { 0.5 } else if t < 0.47 { 0.9 } else if t < 0.58 { 0.38 } else if t < 0.64 { 0.2 } else if t < 0.92 { 0.95 } else { 0.95 - (t - 0.92) * 10.0 };
        let beat = ((n * 7919) % 13) as f32 / 13.0;
        (part * (0.62 + 0.38 * beat)).clamp(0.03, 1.0)
    }).collect();
    Shape { loud, from: 0.0, to }
}

/// How the line looks with a song that doesn't exist. `part` is how far it is.
pub fn still(ui: &mut Ui, r: Rect, part: f32) {
    thread_local!(static ONE: Shape = made_up(1.0));
    ONE.with(|s| bars(ui, r, Some(s), part, 9.0, None));
}

/// The song as thin bars next to each other. They grow out of a dotted line from left to right (`since` in seconds).
/// `near`: where the pointer is, and how much of it counts.
fn bars(ui: &mut Ui, r: Rect, shape: Option<&Shape>, part: f32, since: f32, near: Option<(f32, f32)>) {
    let p = ui.p;
    let (wide, gap) = (2.5f32, 2.0f32);
    let count = ((r.w + gap) / (wide + gap)).floor().max(1.0) as usize;
    let step = (r.w + gap) / count as f32;
    let (mid, head) = (r.mid().1, r.x + r.w * part);
    for n in 0..count {
        let x = r.x + n as f32 * step;
        let t = (n as f32 + 0.5) / count as f32;
        let loud = shape.map_or(0.0, |s| {
            let a = (n * PIECES / count).min(PIECES - 1);
            let b = ((n + 1) * PIECES / count).clamp(a + 1, PIECES);
            s.loud[a..b].iter().fold(0f32, |m, v| m.max(*v))
        });
        let come = ease_out(((since - t * 0.38) / 0.42).clamp(0.0, 1.0));
        // (The ones near the pointer stand up a little.)
        let up = near.map_or(0.0, |(at, much)| (-((at - x) / 22.0).powi(2)).exp() * much);
        let tall = (wide + (r.h - wide) * loud * come + 4.0 * up).min(r.h + 4.0);
        let b = rect(x, mid - tall / 2.0, wide, tall);
        ui.g.fill(b, wide / 2.0, p.rail);
        let done = ((head - x) / wide).clamp(0.0, 1.0);
        if done > 0.0 {
            ui.g.fill(b, wide / 2.0, p.accent.fade(done));
        }
    }
}

/// The progress bar as the song itself: loud parts are high, quiet ones low. Returns the moment shown.
pub fn line(app: &mut App, ui: &mut Ui, r: Rect, key: &str) -> f64 {
    let p = ui.p;
    let i = id((key, "seek"));
    let length = app.now_length().max(0.001);
    let got = ui.press(i, rect(r.x - 4.0, r.y, r.w + 8.0, r.h));
    let was = ui.scrolls.get(&i).copied();
    let mut held = None;
    if got.down {
        let v = ((ui.mouse.0 - r.x) / r.w).clamp(0.0, 1.0);
        held = Some(v);
        ui.scrolls.insert(i, Scroll { at: v, ..Default::default() });
        ui.cursor = Cursor::Sideways;
    } else if let Some(s) = was {
        ui.scrolls.remove(&i);
        held = Some(s.at);
        app.seek(s.at as f64 * length);
    }
    let at = held.map_or(app.position(), |v| v as f64 * length);
    let part = (at / length).clamp(0.0, 1.0) as f32;
    let h = ui.glide(i, if got.hover || got.down { 1.0 } else { 0.0 }, 180.0);

    let song = app.now_song();
    let shape = song.as_ref().and_then(|s| app.shape(s));
    // It grows out of the line from left to right, once it's known.
    let (since, _) = ui.since(id((key, "shape")), song.as_ref().filter(|_| shape.is_some()).map_or(0, |s| id(s.key())));
    let near = (ui.mouse.0, h);
    bars(ui, r, shape.as_deref(), part, since as f32, Some(near));
    if shape.is_some() && since < 0.82 {
        ui.busy = true;
    }
    if h > 0.01 {
        // Where it is, while it's looked at: a thin line through all of it.
        let head = r.x + r.w * part;
        ui.g.fill(rect(head - 1.0, r.y - 2.0, 2.0, r.h + 4.0), 1.0, p.knob.fade(h));
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_is_high_and_silence_is_left_out() {
        // Two seconds of nothing, a quiet minute, a loud one, a quiet end and four seconds of nothing.
        let part = |v: f32, secs: usize| std::iter::repeat_n(v, secs * 20);
        let all: Vec<f32> = part(0.0, 2).chain(part(0.08, 60)).chain(part(0.3, 60)).chain(part(0.05, 20)).chain(part(0.0, 4)).collect();
        let s = Shape::of(&all, 20.0).unwrap();
        assert_eq!((s.from, s.to, s.loud.len()), (2.0, 142.0, PIECES));
        let at = |secs: f32| s.loud[(secs / 146.0 * PIECES as f32) as usize];
        assert!(at(1.0) < 0.01 && at(30.0) > 0.08 && at(30.0) < 0.3 && at(90.0) > 0.95 && at(130.0) < at(30.0), "{} {} {}", at(1.0), at(30.0), at(130.0));
        assert!(Shape::of(&all[..30], 20.0).is_none());
    }

    #[test]
    fn it_comes_back_from_its_file() {
        let s = Shape { loud: (0..PIECES).map(|n| n as f32 / PIECES as f32).collect(), from: 0.5, to: 200.25 };
        s.keep("a test");
        let b = Shape::read("a test").unwrap();
        assert_eq!((b.from, b.to), (0.5, 200.25));
        assert!(b.loud.iter().zip(&s.loud).all(|(a, b)| (a - b).abs() < 0.003));
        assert!(Shape::read("another one").is_none());
    }
}
