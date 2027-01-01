// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The equalizer, in Settings: ten bands with the music itself moving behind them, curves that are ready, and one's own.

use crate::app::{App, EqCurve};
use crate::dsp::{BANDS, REACH, bands_now, widen};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::settings::{Rows, just_this};
use crate::ui::{Edit, Ui, id};

const N: usize = BANDS.len();
const NAMES: [&str; N] = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

const PRESETS: [(&str, [f64; N]); 12] = [
    ("Flat", [0.0; N]),
    ("Bass boost", [10.0, 9.0, 7.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 7.0, 8.0]),
    ("Vocal", [-4.0, -3.0, -2.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0]),
    ("Hip-hop", [9.0, 8.0, 4.0, 2.0, -1.0, -1.0, 1.0, 1.0, 3.0, 4.0]),
    ("Rock", [6.0, 5.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 5.0, 5.0]),
    ("Pop", [-1.0, 0.0, 1.0, 3.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.0]),
    ("Electronic", [7.0, 6.0, 3.0, 0.0, -2.0, 0.0, 1.0, 3.0, 5.0, 6.0]),
    ("Acoustic", [3.0, 3.0, 2.0, 1.0, 1.0, 1.0, 2.0, 3.0, 3.0, 2.0]),
    ("Small speakers", [-9.0, -5.0, 4.0, 5.0, 3.0, 1.0, 1.0, 2.0, 3.0, 2.0]),
    ("Concert", [6.0, 5.0, 1.0, -2.0, -2.0, 0.0, 2.0, 4.0, 5.0, 4.0]),
    ("Late night", [-6.0, -4.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -3.0, -5.0]),
];

/// The bars behind the bands: how high each is, where its cap floats, and how fast that falls.
#[derive(Default)]
pub struct Bars {
    all: [(f32, f32, f32); N],
}

impl Bars {
    /// Once a frame. False when they've come to rest.
    fn listen(&mut self, app: &App, dt: f32, time: f64) -> bool {
        let mut now = app.player.heard().filter(|_| app.playing()).map(|(s, rate)| bands_now(&s, rate)).unwrap_or_default();
        if app.pretend {
            now = std::array::from_fn(|i| 0.42 + 0.3 * (time as f32 * 1.7 + i as f32 * 1.3).sin().abs() - 0.02 * i as f32);
        }
        let mut moves = app.pretend || app.playing();
        for ((level, cap, fall), to) in self.all.iter_mut().zip(now) {
            *level += (to - *level) * (1.0 - (-dt * if to > *level { 34.0 } else { 9.0 }).exp());
            if *level >= *cap {
                (*cap, *fall) = (*level, 0.0);
            } else {
                *fall += dt * 1.5;
                *cap = (*cap - *fall * dt).max(*level);
            }
            if *level < 0.002 && to == 0.0 {
                *level = 0.0;
            }
            moves |= *level > 0.0 || *cap > 0.002;
        }
        moves
    }
}

/// A smooth line through these points, `each` pieces between two of them.
fn smooth(knots: &[(f32, f32)], each: usize) -> Vec<(f32, f32)> {
    let last = knots.len() - 1;
    let mut points = vec![knots[0]];
    for i in 0..last {
        let (p0, p1, p2, p3) = (knots[i.max(1) - 1], knots[i], knots[i + 1], knots[(i + 2).min(last)]);
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        for n in 1..=each {
            let t = n as f32 / each as f32;
            let u = 1.0 - t;
            let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            points.push((at(p1.0, c1.0, c2.0, p2.0), at(p1.1, c1.1, c2.1, p2.1)));
        }
    }
    points
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    just_this(app, ui, r);
    let gains = widen(&app.set.eq_gains);
    if app.set.eq_gains.len() != N {
        app.set.eq_gains = gains.to_vec();
    }
    let same = |c: &[f64]| widen(c).iter().zip(&gains).all(|(a, b)| (a - b).abs() < 0.26);
    let ready = PRESETS.iter().find(|c| same(&c.1)).map(|c| t(c.0).to_string()).or_else(|| app.set.eq_own.iter().find(|c| same(&c.gains)).map(|c| c.name.clone()));
    r.card(ui);
    let on = app.set.eq_enabled;
    let about = if on { tf("{0}: drag a band up or down, double-click it to set it back to 0", &[&ready.clone().unwrap_or_else(|| t("Your own").into())]) } else { t("Off: songs sound as they were made").into() };
    let reset = if on { ui.small_width(t("Reset"), true) + 10.0 } else { 0.0 };
    let (right, mid) = r.row(ui, &icons::EQUALIZER, "Equalizer", &about, 40.0 + reset);
    let mut sound = false;
    if on && ui.small(id("eq reset"), t("Reset"), Some(&icons::UNDO), rect(right - 40.0 - reset, mid - 18.0, reset - 10.0, 36.0), false, false) {
        app.set.eq_gains = vec![0.0; N];
        sound = true;
    }
    if ui.toggle(id("eq on"), right - 40.0, mid - 12.0, on) {
        app.set.eq_enabled = !on;
        sound = true;
    }
    r.line(ui, 20.0);
    sound |= chart(app, ui, rect(r.x() + 20.0, r.y(), r.w() - 40.0, 306.0), &gains);
    r.go(306.0);
    let mut bass = app.set.bass;
    if r.slide(ui, &icons::SPEAKER, "Bass booster", "Lifts the lowest notes, and makes them heard on small speakers too", &mut bass, (0.0, 100.0, 5.0), |v| if v == 0.0 { t("Off").into() } else { format!("{v:.0}%") }) {
        app.set.bass = bass;
        sound = true;
    }
    let about = match app.output_called.as_ref().filter(|o| app.set.sound_by_device && app.output.as_ref() == Some(&o.0)) {
        Some(o) => tf("Now set: {0}", &[&o.1]),
        None => t("Equalizer and bass switch along with your headphones and speakers").into(),
    };
    let mut each = app.set.sound_by_device;
    if r.switch(ui, &icons::HEADPHONES, "Separate for each device", &about, &mut each) {
        app.set.sound_by_device = each;
        if each {
            app.look_at_output();
        }
        sound = true;
    }
    r.line(ui, 20.0);
    sound |= presets(app, ui, r, &gains);
    let own = app.set.eq_own.iter().position(|c| same(&c.gains));
    let naming = app.eq_name.is_some();
    r.fold(ui, "own curve", naming || ready.is_none() || own.is_some(), |r, ui| {
        r.line(ui, 20.0);
        let (x, y, w) = (r.x(), r.y() + 10.0, r.w());
        if let Some(mut e) = app.eq_name.take() {
            let (a, b) = (ui.small_width(t("Save"), true), ui.small_width(t("Cancel"), false));
            let (_, enter) = ui.input(id("curve name"), rect(x + 21.0, y, w - 60.0 - a - b, 36.0), &mut e, t("Name"), 13.0, None);
            let save = ui.small(id("curve save"), t("Save"), Some(&icons::CHECK), rect(x + w - 29.0 - a - b, y, a, 36.0), true, false);
            let cancel = ui.small(id("curve cancel"), t("Cancel"), None, rect(x + w - 21.0 - b, y, b, 36.0), false, false);
            if (save || enter) && !e.text.trim().is_empty() {
                app.set.eq_own.push(EqCurve { name: e.text.trim().into(), gains: app.set.eq_gains.clone() });
                app.save_settings();
            } else if !cancel {
                app.eq_name = Some(e);
            }
        } else {
            let words = t(if own.is_some() { "Delete this curve" } else { "Save this curve…" });
            let wide = ui.small_width(words, true);
            let b = rect(x + 21.0, y, wide, 36.0);
            if if own.is_some() { ui.small_sure(id("delete curve"), words, t("Delete it?"), Some(&icons::REMOVE), b, false) } else { ui.small(id("save curve"), words, Some(&icons::ADD), b, false, false) } {
                match own {
                    Some(i) => {
                        app.set.eq_own.remove(i);
                        app.save_settings();
                    }
                    None => app.eq_name = Some(Edit::default()),
                }
            }
        }
        r.go(54.0);
    });
    if sound {
        app.apply_sound();
    }
}

/// The bands: what's heard rises behind each of them, and a curve runs through their handles. Returns whether one was moved.
fn chart(app: &mut App, ui: &mut Ui, r: Rect, gains: &[f64; N]) -> bool {
    let (p, on) = (ui.p, app.set.eq_enabled);
    let mut bars = std::mem::take(&mut app.eq_bars);
    ui.busy |= bars.listen(app, ui.dt, ui.now);
    let a = rect(r.x + 34.0, r.y + 34.0, r.w - 54.0, r.h - 78.0);
    let step = a.w / N as f32;
    let x_of = |i: usize| a.x + (i as f32 + 0.5) * step;
    let y_of = |db: f32| a.mid().1 - db / REACH as f32 * a.h / 2.0;
    // On and off it lights up and goes out.
    let life = ui.glide(id("eq life"), if on { 1.0 } else { 0.0 }, 320.0);
    let c = p.faint.mix(p.accent, life);
    for (db, words) in [(REACH, "+20"), (REACH / 2.0, "+10"), (0.0, "0"), (-REACH / 2.0, "-10"), (-REACH, "-20")] {
        let y = y_of(db as f32).round();
        ui.g.fill(rect(a.x, y, a.w, 1.0), 0.0, p.divider.fade(if db == 0.0 { 1.7 } else { 0.55 }));
        ui.g.text_mid(words, rect(r.x - 4.0, y - 8.0, 32.0, 16.0), &Font::new(10.5, 600).right(), p.faint);
    }
    let wide = (step * 0.62).min(40.0);
    let mut hit = false;
    let mut shown = [0f32; N];
    let mut over = [0f32; N];
    for i in 0..N {
        let (x, k) = (x_of(i), id(("band", i)));
        let got = ui.press(k, rect(x - step / 2.0, a.y - 14.0, step, a.h + 28.0));
        let to = if got.double {
            Some(0.0)
        } else if got.down {
            Some((((a.mid().1 - ui.mouse.1) / (a.h / 2.0)) as f64 * REACH).clamp(-REACH, REACH).round())
        } else {
            None
        };
        if let Some(db) = to.filter(|db| gains[i] != *db) {
            app.set.eq_gains[i] = db;
            app.set.eq_enabled = true;
            hit = true;
        }
        // Dragged it's where the pointer is; a curve that's picked is glided to.
        shown[i] = ui.glide(k ^ 1, app.set.eq_gains[i] as f32, if got.down { 40.0 } else { 340.0 });
        over[i] = ui.glide(k, if got.hover || got.down { 1.0 } else { 0.0 }, 160.0);
        // The music in this band, from the ground up, with a cap that's left behind.
        let slot = rect(x - wide / 2.0, a.y, wide, a.h);
        ui.g.fill(slot, wide * 0.28, p.text.alpha(0.028 + 0.03 * over[i]));
        let (level, cap, _) = bars.all[i];
        let h = (level * a.h).max(0.0);
        if h > 1.0 {
            let b = rect(slot.x, a.bottom() - h, wide, h);
            ui.g.fill_fade(b, (wide * 0.28).min(h / 2.0), (0.0, b.y), (0.0, a.bottom()), &[(0.0, c.fade(0.5 + 0.18 * over[i])), (1.0, c.fade(0.09))]);
        }
        if cap > 0.01 {
            ui.g.fill(rect(slot.x + wide * 0.12, a.bottom() - cap * a.h - 3.0, wide * 0.76, 2.4), 1.2, c.fade(0.85));
        }
    }
    let knots: Vec<(f32, f32)> = (0..N).map(|i| (x_of(i), y_of(shown[i]))).collect();
    let points = smooth(&knots, 16);
    ui.g.polyline(&points, 2.6, c, Some((y_of(0.0), c.fade(0.2))));
    for i in 0..N {
        let (x, y) = knots[i];
        // The handle glows with what goes on behind it.
        let lively = bars.all[i].0 * life;
        if lively > 0.02 {
            let far = 13.0 + 17.0 * lively;
            ui.g.glow(x, y, far, far, rect(x - far, y - far, far * 2.0, far * 2.0), c.alpha(0.5 * lively));
        }
        let big = over[i];
        ui.g.circle(x, y, 9.0 + 2.0 * big, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF141416) });
        ui.g.circle(x, y, 6.2 + 1.8 * big + 1.2 * lively, c);
        ui.g.text(NAMES[i], rect(x - 30.0, a.bottom() + 13.0, 60.0, 16.0), &Font::new(12.0, 600).center(), p.subtle.mix(p.text, big));
        let db = shown[i].round();
        let said = big.max(if db != 0.0 { 0.75 } else { 0.0 });
        if said > 0.01 {
            // (At the top there's no room above it.)
            let up = if y - 30.0 < a.y - 22.0 { 14.0 } else { -31.0 };
            let words = if db == 0.0 { "0".to_string() } else { format!("{db:+.0}") };
            let b = rect(x - 17.0, y + up, 34.0, 18.0);
            ui.g.fill(b, 7.0, p.accent.fade(big));
            ui.g.text_mid(&words, b, &Font::new(11.5, 700).center(), p.subtle.mix(p.on_accent, big).fade(said));
        }
    }
    app.eq_bars = bars;
    hit
}

/// The curves that are ready and one's own, each with its shape.
fn presets(app: &mut App, ui: &mut Ui, r: &mut Rows, gains: &[f64; N]) -> bool {
    let p = ui.p;
    let same = |c: &[f64; N]| c.iter().zip(gains).all(|(a, b)| (a - b).abs() < 0.26);
    let curves: Vec<(String, [f64; N])> = PRESETS.iter().map(|c| (t(c.0).to_string(), c.1)).chain(app.set.eq_own.iter().map(|c| (c.name.clone(), widen(&c.gains)))).collect();
    let (left, top) = (r.x() + 21.0, r.y() + 14.0);
    let (mut x, mut y, mut hit) = (left, top, false);
    ui.slide(id("presets"), (x, y), p.raised, false);
    for (n, (name, curve)) in curves.iter().enumerate() {
        let w = ui.g.measure(name, &Font::new(12.5, 600), 0.0).0.min(180.0) + 60.0;
        if x + w > r.x() + r.w() - 14.0 {
            (x, y) = (left, y + 40.0);
        }
        let b = rect(x, y, w, 34.0);
        let k = id(("preset", n));
        let got = ui.press(k, b);
        let is = same(curve);
        let lit = ui.glide(k, if is { 1.0 } else { 0.0 }, 220.0);
        let h = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 220.0);
        ui.g.fill(b, 12.0, p.raised.fade(1.0 - lit));
        ui.mark(k, b, 12.0, p.accent_hover, is);
        ui.light(k, b, 12.0, got.hover && !is);
        // Its shape in small: under the pointer it rises to its full height.
        let ink = p.subtle.mix(p.text, h).mix(p.on_accent, lit);
        let tall = 0.55 + 0.3 * h.max(lit);
        let knots: Vec<(f32, f32)> = curve.iter().enumerate().map(|(i, db)| (b.x + 12.0 + i as f32 * 2.7, b.mid().1 - *db as f32 * tall)).collect();
        ui.g.polyline(&smooth(&knots, 3), 1.7, ink, None);
        ui.g.text_mid(name, rect(b.x + 44.0, b.y, b.w - 52.0, b.h), &Font::new(12.5, 600), p.text.mix(p.on_accent, lit));
        if got.clicked {
            app.set.eq_gains = curve.to_vec();
            app.set.eq_enabled = true;
            hit = true;
        }
        x += w + 6.0;
    }
    ui.slide_end();
    r.go(y - top + 14.0 + 44.0);
    hit
}
