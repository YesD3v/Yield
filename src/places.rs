// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The places music can seem to come from (`scene` makes the sound), as a grid of small pictures. The one that's on moves
//! while something plays, and so does the one under the pointer.

use crate::app::App;
use crate::gfx::*;
use crate::lang::t;
use crate::scene::ALL;
use crate::ui::{Ui, id};
use std::f32::consts::{PI, TAU};

const ROW: f32 = 44.0;
const TALL: f32 = 84.0;
const GAP: f32 = 6.0;

/// Three or more next to each other have their name under the picture, two next to it.
fn stands(across: usize) -> bool {
    across > 2
}

pub fn high(_wide: f32, across: usize) -> f32 {
    let rows = ALL.len().div_ceil(across) as f32;
    let one = if stands(across) { TALL } else { ROW };
    rows * one + (rows - 1.0) * GAP
}

/// Returns the one that was picked: "" when the one that's on was clicked, which switches it off.
pub fn grid(app: &App, ui: &mut Ui, key: &str, r: Rect, across: usize, now: &str) -> Option<&'static str> {
    let p = ui.p;
    let (stand, live) = (stands(across), app.playing() || app.pretend);
    let (w, h) = ((r.w - GAP * (across - 1) as f32) / across as f32, if stand { TALL } else { ROW });
    let mut picked = None;
    for (n, (what, name)) in ALL.iter().enumerate() {
        let b = rect(r.x + (n % across) as f32 * (w + GAP), r.y + (n / across) as f32 * (h + GAP), w, h);
        let (k, on) = (id(("place", key, n)), *what == now);
        let lit = ui.glide(k ^ 3, if on { 1.0 } else { 0.0 }, 240.0);
        let hit = ui.button_with(k, b, "", 13.0, |ui, h| {
            ui.g.fill(b, 13.0, p.raised.fade(1.0 - lit));
            ui.g.fill(b, 13.0, p.accent.fade(lit));
            // It goes on where it stopped.
            let moves = h > 0.5 || on && live;
            let clock = ui.scrolls.entry(k ^ 5).or_default();
            if moves {
                clock.at = (clock.at + ui.dt.min(0.05)) % 3600.0;
                ui.busy = true;
            }
            let time = clock.at;
            let ink = p.accent.mix(p.on_accent, lit);
            let words = p.text.mix(p.on_accent, lit);
            if stand {
                picture(ui, n, (b.mid().0, b.y + 32.0), 1.3, time, ink);
                ui.g.text_mid(t(name), rect(b.x + 4.0, b.bottom() - 28.0, b.w - 8.0, 18.0), &Font::new(12.0, 600).center(), words);
            } else {
                picture(ui, n, (b.x + 25.0, b.mid().1), 1.0, time, ink);
                ui.g.text_mid(t(name), rect(b.x + 47.0, b.y, b.w - 53.0, b.h), &Font::new(12.5, 600), words);
            }
        });
        if hit {
            picked = Some(if on { "" } else { *what });
        }
    }
    picked
}

/// Small pictures, 26 wide at `k` 1, around `at`; `time` in seconds moves them.
fn picture(ui: &mut Ui, which: usize, (cx, cy): (f32, f32), k: f32, time: f32, c: Color) {
    let at = |x: f32, y: f32| (cx + x * k, cy + y * k);
    let pen = 1.9 * k;
    let wave = |time: f32| (time * TAU).sin();
    let frame = |ui: &mut Ui, w: f32, h: f32, round: f32| ui.g.edge(rect(cx - w * k / 2.0, cy - h * k / 2.0, w * k, h * k), round * k, pen, c);
    match which {
        // Under water: the surface rolls, and bubbles rise to it.
        0 => {
            for (y, soft, turn) in [(-7.0, 1.0, 0.0), (-2.0, 0.5, 1.4)] {
                let line: Vec<_> = (0..=20).map(|i| at(-12.0 + i as f32 * 1.2, y + 1.9 * (i as f32 * 0.62 + time * 2.6 + turn).sin())).collect();
                ui.g.polyline(&line, pen, c.fade(soft), None);
            }
            for (x, off, r) in [(-6.0, 0.0, 1.5), (1.5, 0.45, 2.1), (7.0, 0.75, 1.2)] {
                let up = (time * 0.42 + off).fract();
                let (x, y) = at(x + 1.2 * (up * 9.0 + off * 7.0).sin(), 11.0 - 11.0 * up);
                ui.g.circle(x, y, r * k * (0.7 + 0.3 * up), c.fade((up * 5.0).min((1.0 - up) * 4.0).min(1.0)));
            }
        }
        // Next door: a wall, and what gets through it.
        1 => {
            ui.g.line(at(-1.0, -11.0), at(-1.0, 11.0), 3.4 * k, c);
            for n in 0..3 {
                let t = (time * 0.7 + n as f32 / 3.0).fract();
                let r = 3.0 + 8.0 * t;
                ui.g.arc(cx + 3.0 * k, cy, r * k, 48.0, 84.0, pen, c.fade(0.75 * (1.0 - t)));
            }
            let beat = 1.0 + 0.16 * wave(time * 1.9);
            ui.g.circle(cx - 8.5 * k, cy, 3.4 * k * beat, c);
        }
        // An empty mall: one hall after the other, further and further away.
        2 => {
            for n in 0..4 {
                let t = (n as f32 + (time * 0.55).fract()) / 4.0;
                let s = 25.0 * (1.0 - t).powf(1.5) + 2.0;
                ui.g.edge(rect(cx - s * k / 2.0, cy - s * k * 0.42, s * k, s * k * 0.84), 2.5 * k, pen * (1.0 - 0.45 * t), c.fade((1.0 - t * 0.75) * (t * 6.0).min(1.0)));
            }
        }
        // Rain on a window.
        3 => {
            frame(ui, 23.0, 23.0, 5.0);
            for (x, off, long) in [(-6.5, 0.1, 4.0), (-2.0, 0.6, 5.5), (2.6, 0.32, 3.6), (6.8, 0.85, 5.0)] {
                let t = (time * 1.15 + off).fract();
                let y = -9.0 + 17.0 * t;
                ui.g.line(at(x, (y - long).max(-9.0)), at(x, y.min(8.5)), 1.5 * k, c.fade((t * 6.0).min((1.0 - t) * 6.0).min(1.0)));
            }
        }
        // A concert: beams over a crowd.
        4 => {
            for (x, off) in [(-8.0, 0.0), (0.0, 2.1), (8.0, 4.2)] {
                let turn = 0.42 * (time * 1.5 + off).sin();
                let far = 17.0;
                ui.g.line(at(x, -11.0), at(x + far * turn.sin(), -11.0 + far * turn.cos()), 3.0 * k, c.fade(0.45));
                ui.g.circle(cx + x * k, cy - 11.0 * k, 2.0 * k, c);
            }
            for (n, x) in [-9.6, -3.2, 3.2, 9.6].into_iter().enumerate() {
                let jump = 1.6 * (time * 6.0 + n as f32 * 1.9).sin().abs();
                ui.g.circle(cx + x * k, cy + (10.5 - jump) * k, 2.9 * k, c);
            }
        }
        // A record: it turns, and the arm rides on it.
        5 => {
            let (x, y) = at(-1.5, 0.0);
            ui.g.arc(x, y, 10.5 * k, 0.0, 360.0, pen, c);
            ui.g.circle(x, y, 2.6 * k, c);
            for side in [0.0, 180.0] {
                ui.g.arc(x, y, 6.6 * k, time * 200.0 + side, 62.0, 1.4 * k, c.fade(0.65));
            }
            let sink = 0.35 * wave(time * 0.555);
            ui.g.polyline(&[at(12.0, -10.5), at(11.0, 1.0), at(5.6 + sink, 6.2)], pen, c, None);
        }
        // A cassette with its two reels.
        6 => {
            frame(ui, 26.0, 18.0, 4.0);
            for (x, r) in [(-5.6, 3.6), (5.6, 3.6)] {
                let (x, y) = at(x, -0.6);
                ui.g.arc(x, y, r * k, 0.0, 360.0, 1.4 * k, c);
                for n in 0..3 {
                    let a = time * 2.4 + n as f32 * TAU / 3.0;
                    ui.g.line((x, y), (x + a.cos() * r * k, y + a.sin() * r * k), 1.3 * k, c);
                }
            }
            ui.g.line(at(-6.0, 6.0), at(6.0, 6.0), 1.6 * k, c);
        }
        // An old radio, looking for its station.
        7 => {
            ui.g.edge(rect(cx - 12.5 * k, cy - 6.0 * k, 25.0 * k, 17.0 * k), 4.0 * k, pen, c);
            ui.g.line(at(-6.0, -6.0), at(6.5, -12.0), pen, c);
            ui.g.circle(cx - 6.0 * k, cy + 2.6 * k, 3.4 * k, c);
            ui.g.line(at(0.5, 5.8), at(9.5, 5.8), 1.3 * k, c.fade(0.6));
            let x = 5.0 + 3.6 * (time * 0.9).sin() + 0.5 * (time * 11.0).sin();
            ui.g.line(at(x, -1.6), at(x, 5.8), 1.6 * k, c);
        }
        // Lo-fi: a wave in a few coarse steps.
        8 => {
            for n in 0..7 {
                let v = (n as f32 * 0.9 + time * 2.4).sin();
                let steps = (v * 2.0).round() / 2.0;
                let h = 6.0 + 8.0 * (steps + 1.0);
                ui.g.fill(rect(cx + (-12.4 + n as f32 * 3.6) * k, cy - h * k / 2.0, 2.6 * k, h * k), 0.0, c.fade(if n % 2 == 0 { 1.0 } else { 0.72 }));
            }
        }
        // A microphone somebody holds, for singing along.
        _ => {
            let (sin, cos) = (PI * 0.22 + 0.13 * wave(time * 0.8)).sin_cos();
            let along = |d: f32, side: f32| at(d * sin + side * cos, -d * cos + side * sin);
            let (x, y) = along(6.0, 0.0);
            ui.g.circle(x, y, 5.0 * k, c);
            ui.g.line(along(-0.5, 0.0), along(-10.5, 0.0), 4.2 * k, c);
            for n in 0..2 {
                let t = (time * 0.9 + n as f32 * 0.5).fract();
                ui.g.arc(x, y, (7.0 + 4.5 * t) * k, 8.0, 74.0, 1.5 * k, c.fade(0.8 * (1.0 - t) * (t * 5.0).min(1.0)));
            }
        }
    }
}
