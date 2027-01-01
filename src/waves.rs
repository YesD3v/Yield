// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Small marks that move with the music: the playing song's waveform in lists and the queue, and the one next to where
//! the lyrics come from. They listen to what's really heard, and lie still when nothing plays.

use crate::app::App;
use crate::gfx::*;
use crate::icons;
use crate::ui::Ui;

const BANDS: usize = 4;

#[derive(Default)]
pub struct Pulse {
    level: [f32; BANDS],
    loud: [f32; BANDS],
    /// How much it moves at all: none while paused.
    life: f32,
    phase: f32,
    frame: u64,
}

impl Pulse {
    /// How strong each part of the sound is now, from the lows up (0..1).
    fn band(&self, i: usize) -> f32 {
        (self.level[i] / self.loud[i].max(0.02)).clamp(0.0, 1.0).powf(1.3) * self.life
    }
}

/// Once a frame, before any of them is drawn.
pub fn listen(app: &mut App, ui: &mut Ui) {
    let frame = ui.frame();
    if app.pulse.frame == frame {
        return;
    }
    app.pulse.frame = frame;
    let dt = ui.dt;
    let mut raw32 = [0f32; 32];
    let mut live = app.player.heard().map(|(s, rate)| crate::dsp::spectrum(&s, rate, &mut raw32)).is_some() && app.playing();
    if app.is_far() && app.playing() {
        // (What it sounds like is only known over there. It moves gently, so it's seen that something's on.)
        let t = ui.now as f32;
        raw32.iter_mut().enumerate().for_each(|(i, r)| *r = (0.5 * (-(i as f32) / 14.0).exp() + 0.12) * (1.0 + 0.5 * (t * (1.9 + 0.23 * i as f32) + i as f32 * 1.7).sin()));
        live = true;
    }
    if app.pretend {
        raw32.iter_mut().enumerate().for_each(|(i, r)| *r = 0.8 * (-(i as f32) / 12.0).exp() + 0.3);
        live = true;
    }
    let groups = [0usize, 3, 8, 16, 32];
    let pulse = &mut app.pulse;
    for b in 0..BANDS {
        let (a, z) = (groups[b], groups[b + 1]);
        let raw = raw32[a..z].iter().sum::<f32>() / (z - a) as f32;
        let k = if raw > pulse.level[b] { 26.0 } else { 6.0 };
        pulse.level[b] += (raw - pulse.level[b]) * (1.0 - (-dt * k).exp());
        pulse.loud[b] = pulse.level[b].max(0.05).max(pulse.loud[b] * (-dt * 0.4).exp());
    }
    let to = if live { 1.0 } else { 0.0 };
    pulse.life += (to - pulse.life) * (1.0 - (-dt * if live { 6.0 } else { 3.0 }).exp());
    if pulse.life < 0.004 && !live {
        pulse.life = 0.0;
    }
    pulse.phase = (pulse.phase + dt * (2.4 + 3.0 * pulse.band(1)) * pulse.life.max(0.0)) % 1000.0;
    if live || pulse.life > 0.0 {
        ui.busy = true;
    }
}

/// For the website's pictures: where something that moves would be, and its colors. The page draws it there itself.
pub fn spot(what: &str, r: Rect, a: Color, b: Color) {
    let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
    println!("spot {what} {:.1} {:.1} {:.1} {:.1} {} {}", r.x, r.y, r.w, r.h, hex(a), hex(b));
}

/// The playing song in a list: a small waveform, a few bars, or the speaker, as Settings, Appearance says.
pub fn playing(app: &mut App, ui: &mut Ui, r: Rect, c: Color) {
    if app.bare {
        return spot("mark", r, c, c);
    }
    let style = app.set.playing_mark.clone();
    match style.as_str() {
        "speaker" => ui.g.icon(&icons::VOLUME, r, 13.0, c),
        "bars" => {
            listen(app, ui);
            bars(&app.pulse, ui, r, c, 15.0);
        }
        _ => {
            listen(app, ui);
            wave(&app.pulse, ui, r, c, 18.0, 12.0);
        }
    }
}

/// A line that waves with the sound, `w` wide and at most `h` high, in the middle of `r`. It tapers at both ends.
pub fn wave(pulse: &Pulse, ui: &mut Ui, r: Rect, c: Color, w: f32, h: f32) {
    let (cx, cy) = r.mid();
    let x0 = cx - w / 2.0;
    const N: usize = 26;
    let mut points = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let u = i as f32 / N as f32;
        let taper = (std::f32::consts::PI * u).sin().max(0.0).powf(0.8);
        let mut y = 0.0;
        for k in 0..BANDS {
            let speed = 1.0 + k as f32 * 0.55;
            let turns = 1.1 + k as f32 * 0.9;
            y += (0.18 + 0.82 * pulse.band(k)) * pulse.life.max(0.0) * (std::f32::consts::TAU * (u * turns) + pulse.phase * speed * 2.0).sin() / BANDS as f32 * 1.8;
        }
        points.push((x0 + u * w, cy + y.clamp(-1.0, 1.0) * h / 2.0 * taper));
    }
    ui.g.polyline(&points, 1.7, c, None);
}

/// A few rounded bars that grow and shrink with the sound, `h` high at most.
pub fn bars(pulse: &Pulse, ui: &mut Ui, r: Rect, c: Color, h: f32) {
    let (cx, cy) = r.mid();
    let (bw, gap) = (2.6, 2.0);
    let x0 = cx - (BANDS as f32 * bw + (BANDS - 1) as f32 * gap) / 2.0;
    for i in 0..BANDS {
        // A little of its own movement too, so they never stand in a row.
        let own = 0.5 + 0.5 * (pulse.phase * (1.3 + i as f32 * 0.7) + i as f32).sin();
        let v = (0.22 + 0.78 * (0.75 * pulse.band(i) + 0.25 * own * pulse.life)).clamp(0.22, 1.0);
        let bh = (h * v).max(bw);
        ui.g.fill(rect(x0 + i as f32 * (bw + gap), cy - bh / 2.0, bw, bh), bw / 2.0, c);
    }
}
