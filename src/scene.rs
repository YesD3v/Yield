// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Where the music seems to come from: under water, the flat next door, an old radio. Each place is a handful of numbers
//! (what it lets through, how it wobbles, what it adds), and `much` says how far it goes there from the song as it is.

use crate::dsp::{Fx, Room};
use std::f32::consts::{PI, TAU};

/// What a place does to the sound. All of it is nothing at 0, but for the cuts.
#[derive(Clone, Copy)]
struct Place {
    /// What's above this is gone, and what's below that (in Hz; 0 leaves it).
    high: f32,
    low: f32,
    /// How far `high` wanders, in octaves, and how long it takes to come back.
    sway: (f32, f32),
    /// How far the speed wobbles, in ms, and how often a second. The same for a quicker, finer wobble.
    wow: (f32, f32),
    flutter: (f32, f32),
    /// 1: both sides are the same. Below 0: they're further apart.
    narrow: f32,
    /// The middle goes away, and with it most voices.
    hollow: f32,
    drive: f32,
    /// How coarse the sound gets: it only changes every so many samples (at 44.1 kHz), in so many steps.
    crush: (f32, f32),
    hiss: f32,
    crackle: f32,
    rain: f32,
    bubbles: f32,
    room: (u8, f32),
    /// Filtered sound is quieter: this makes up for it.
    gain: f32,
}

const OPEN: f32 = 20_000.0;
const PLAIN: Place = Place {
    high: OPEN, low: 0.0, sway: (0.0, 1.0), wow: (0.0, 1.0), flutter: (0.0, 1.0), narrow: 0.0, hollow: 0.0, drive: 0.0, crush: (1.0, 0.0),
    hiss: 0.0, crackle: 0.0, rain: 0.0, bubbles: 0.0, room: (0, 0.0), gain: 1.0,
};

/// What they're called in the settings, and here. The number in `Fx` is the place in this list, counted from 1.
pub const ALL: [(&str, &str); 10] = [
    ("water", "Underwater"), ("wall", "Next door"), ("mall", "Empty mall"), ("rain", "Rainy window"), ("concert", "Concert"),
    ("vinyl", "Record player"), ("tape", "Cassette"), ("radio", "Old radio"), ("lofi", "Lo-fi"), ("hollow", "Karaoke"),
];

const PLACES: [Place; 10] = [
    Place { high: 480.0, sway: (0.55, 5.2), wow: (2.6, 0.31), narrow: 0.4, bubbles: 1.0, room: (1, 0.3), gain: 1.5, ..PLAIN },
    Place { high: 210.0, narrow: 0.95, room: (0, 0.22), gain: 1.9, ..PLAIN },
    Place { high: 2600.0, low: 210.0, narrow: 0.75, room: (2, 0.85), gain: 1.15, ..PLAIN },
    Place { high: 1500.0, narrow: 0.35, rain: 1.0, room: (0, 0.12), gain: 1.2, ..PLAIN },
    Place { low: 30.0, narrow: -0.35, room: (2, 0.42), gain: 1.05, ..PLAIN },
    Place { high: 10_500.0, low: 35.0, wow: (0.9, 0.555), narrow: 0.2, drive: 0.06, crackle: 1.0, hiss: 0.18, ..PLAIN },
    Place { high: 8200.0, low: 55.0, wow: (1.1, 0.7), flutter: (0.09, 7.3), narrow: 0.15, drive: 0.2, hiss: 0.6, ..PLAIN },
    Place { high: 3100.0, low: 420.0, narrow: 1.0, drive: 0.32, hiss: 0.5, crackle: 0.35, flutter: (0.02, 9.0), gain: 1.8, ..PLAIN },
    Place { high: 5200.0, low: 60.0, wow: (0.7, 0.42), narrow: 0.3, drive: 0.1, crush: (3.0, 90.0), crackle: 0.3, gain: 1.05, ..PLAIN },
    Place { hollow: 1.0, gain: 1.15, ..PLAIN },
];

/// The number of one of them, 0 for none.
pub fn number(key: &str) -> u8 {
    ALL.iter().position(|a| a.0 == key).map_or(0, |i| i as u8 + 1)
}

/// A filter that can be moved while it runs without a click: what's below its pitch, and what's above.
#[derive(Clone, Copy, Default)]
pub struct Sieve {
    a: f32,
    b: f32,
}

impl Sieve {
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = a1 * (self.a + g * v3);
        let v2 = self.b + g * v1;
        (self.a, self.b) = (2.0 * v1 - self.a, 2.0 * v2 - self.b);
        (v2, x - k * v1 - v2)
    }
}

/// Rounds the peaks off like a tape does. Taken over the way from one sample to the next, so it doesn't make up pitches that
/// aren't in there (that's what sounds scratchy).
fn bend(x: f32, before: &mut f32) -> f32 {
    // (The logarithm of cosh, which grows no further than x.)
    let area = |x: f64| x.abs() + (-2.0 * x.abs()).exp().ln_1p();
    let (from, to) = (*before as f64, x as f64);
    *before = x;
    if (to - from).abs() < 1e-3 { ((from + to) * 0.5).tanh() as f32 } else { ((area(to) - area(from)) / (to - from)) as f32 }
}

/// A sound that dies away: a drop, a bubble, a bit of dust in the groove.
#[derive(Clone, Copy, Default)]
struct Blip {
    turn: f32,
    step: f32,
    bend: f32,
    loud: f32,
    fade: f32,
    side: f32,
}

pub struct Scene {
    rate: f32,
    kind: u8,
    much: f32,
    lows: [[Sieve; 2]; 2],
    highs: [[Sieve; 2]; 2],
    middle: [Sieve; 2],
    /// The last few hundredths of a second, for the wobble.
    line: Vec<[f32; 2]>,
    at: usize,
    turns: [f32; 3],
    held: ([f32; 2], f32),
    /// For the drive: the sample before, and how loud it is before and after it.
    bent: [f32; 2],
    power: [f32; 2],
    dust: [f32; 2],
    drizzle: [[f32; 2]; 2],
    gust: f32,
    blips: [Blip; 10],
    dice: u32,
    room: Option<Room>,
}

impl Scene {
    pub fn new(rate: f64) -> Scene {
        Scene {
            rate: rate as f32,
            kind: 0,
            much: 0.0,
            lows: Default::default(),
            highs: Default::default(),
            middle: Default::default(),
            line: vec![],
            at: 0,
            turns: [0.0; 3],
            held: Default::default(),
            bent: [0.0; 2],
            power: [0.0; 2],
            dust: [0.0; 2],
            drizzle: Default::default(),
            gust: 0.5,
            blips: Default::default(),
            dice: 0x2545_F491,
            room: None,
        }
    }

    /// -1..1
    fn chance(&mut self) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice as i32 as f32 / i32::MAX as f32
    }

    fn blip(&mut self, hz: f32, bend: f32, loud: f32, ms: f32) {
        let (side, rate) = (self.chance() * 0.7, self.rate);
        if let Some(b) = self.blips.iter_mut().find(|b| b.loud < 1e-4) {
            *b = Blip { turn: 0.0, step: TAU * hz / rate, bend: 1.0 + bend / rate, loud, fade: (-1000.0 / (ms * rate)).exp(), side };
        }
    }

    pub fn run(&mut self, buf: &mut [f32], fx: &Fx) {
        if self.kind != fx.scene && self.much <= 0.0 {
            // (From one place to another it goes by the song as it is.)
            *self = Scene { turns: self.turns, ..Scene::new(self.rate as f64) };
            self.kind = fx.scene;
        }
        let to = if self.kind == fx.scene && self.kind > 0 { fx.scene_much.clamp(0.0, 1.0) as f32 } else { 0.0 };
        if self.kind == 0 || self.much <= 0.0 && to <= 0.0 {
            return;
        }
        let place = PLACES[(self.kind as usize - 1).min(PLACES.len() - 1)];
        if self.line.is_empty() {
            self.line = vec![[0.0; 2]; ((self.rate * 0.02) as usize).next_power_of_two()];
        }
        for part in buf.chunks_mut(64) {
            let by = part.len() as f32 / 2.0 / (self.rate * 0.16);
            self.much = if to > self.much { (self.much + by).min(to) } else { (self.much - by).max(to) };
            self.piece(part, &place, self.much);
        }
        if place.room.1 > 0.0 {
            let rate = self.rate as f64;
            let room = self.room.get_or_insert_with(|| Room::new(place.room.0, rate));
            room.run(buf, place.room.1 * self.much, rate);
        }
    }

    fn piece(&mut self, buf: &mut [f32], p: &Place, m: f32) {
        let rate = self.rate;
        let tune = |hz: f32| (PI * hz.min(rate * 0.45) / rate).tan();
        let between = |from: f32, to: f32| from * (to / from).powf(m);
        let turn = |t: &mut f32, hz: f32, n: usize| *t = (*t + hz * n as f32 / rate).fract();
        let frames = buf.len() / 2;
        turn(&mut self.turns[2], 1.0 / p.sway.1, frames);
        let wander = (self.turns[2] * TAU).sin() * 0.7 + (self.turns[2] * TAU * 3.0 + 1.0).sin() * 0.3;
        let high = tune(between(OPEN, p.high) * 2f32.powf(p.sway.0 * m * wander));
        let low = tune(between(12.0, p.low.max(12.0)));
        let bass = tune(170.0);
        let (gain, narrow, hollow) = (1.0 + (p.gain - 1.0) * m, p.narrow * m, p.hollow * m);
        let push = 1.0 + 5.0 * p.drive * m;
        // The drive makes quiet parts louder: as much is taken off again, so it colors the sound and leaves its loudness alone.
        let slow = 1.0 - (-1.0 / (rate * 0.25)).exp();
        let warm = if self.power[1] > 1e-9 { (self.power[0] / self.power[1]).sqrt().min(1.0) } else { 1.0 / push };
        // What's added (dust, hiss, rain) goes by how loud the song is, or it would lie over a quiet one.
        let bed = m * (self.power[0].sqrt() * 5.0).clamp(0.12, 1.0);
        // (Only where it's wanted: a song with more samples a second would be held a bit everywhere else, too, and in two steps.)
        let (hold, steps) = if p.crush.1 > 0.0 { (1.0 + (p.crush.0 * rate / 44_100.0 - 1.0).max(0.0) * m, p.crush.1) } else { (1.0, 0.0) };
        let mask = self.line.len() - 1;
        if p.rain > 0.0 {
            self.gust = (self.gust + self.chance() * 0.012).clamp(0.3, 1.0);
        }
        for f in buf.chunks_exact_mut(2) {
            let mut s = [f[0], f[1]];
            // The speed wobbles: what's heard is from a moment ago, and that moment moves.
            self.line[self.at & mask] = s;
            if p.wow.0 + p.flutter.0 > 0.0 {
                turn(&mut self.turns[0], p.wow.1, 1);
                turn(&mut self.turns[1], p.flutter.1, 1);
                let late = (p.wow.0 * (1.0 + (self.turns[0] * TAU).sin()) + p.flutter.0 * (1.0 + (self.turns[1] * TAU).sin())) * m * rate / 1000.0;
                let (whole, t) = (late as usize, late.fract());
                let (a, b) = (self.line[(self.at + self.line.len() - whole) & mask], self.line[(self.at + self.line.len() - whole - 1) & mask]);
                s = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            }
            self.at = self.at.wrapping_add(1);
            let (mut mid, mut side) = ((s[0] + s[1]) * 0.5, (s[0] - s[1]) * 0.5);
            if hollow > 0.0 {
                // (The bass is in the middle too, and stays; so does the shimmer above most voices.)
                let under = self.middle[0].run(mid, bass, 1.41).0;
                let over = self.middle[1].run(mid, tune(7500.0), 1.41).1;
                mid += (under + over * 0.6 - mid) * hollow;
                side *= 1.0 + 0.5 * hollow;
            }
            side *= 1.0 - narrow;
            s = [mid + side, mid - side];
            if hold > 1.01 {
                // (What it can't hold would come back as a wrong pitch.)
                for (c, x) in s.iter_mut().enumerate() {
                    *x = self.highs[c][0].run(*x, high, 1.41).0;
                }
                self.held.1 += 1.0;
                if self.held.1 >= hold {
                    self.held.1 -= hold;
                    let fine = 2.0 + (1.0 - m) * 4000.0 + steps;
                    self.held.0 = s.map(|x| (x * fine).round() / fine);
                }
                s = self.held.0;
            }
            self.power[0] += (s[0] * s[0] + s[1] * s[1] - self.power[0]) * slow;
            if p.drive > 0.0 {
                for (x, before) in s.iter_mut().zip(&mut self.bent) {
                    *x = bend(*x * push, before);
                }
                self.power[1] += (s[0] * s[0] + s[1] * s[1] - self.power[1]) * slow;
                s = s.map(|x| x * warm);
            }
            for (c, x) in s.iter_mut().enumerate() {
                if p.low > 0.0 {
                    *x = self.lows[c][0].run(*x, low, 1.41).1;
                    if p.low > 100.0 {
                        *x = self.lows[c][1].run(*x, low, 1.41).1;
                    }
                }
                if p.high < OPEN {
                    for f in &mut self.highs[c][usize::from(hold > 1.01)..] {
                        *x = f.run(*x, high, 1.3).0;
                    }
                }
                *x *= gain;
            }
            if p.hiss > 0.0 {
                for (c, x) in s.iter_mut().enumerate() {
                    let n = self.chance();
                    self.dust[c] += (n - self.dust[c]) * 0.45;
                    *x += self.dust[c] * 0.011 * p.hiss * bed;
                }
            }
            if p.crackle > 0.0 && (self.chance() + 1.0) * 0.5 < 5.0 * p.crackle * m / rate {
                let loud = (0.012 + 0.05 * self.chance().abs().powi(3)) * bed;
                let hz = 900.0 + 2600.0 * self.chance().abs();
                self.blip(hz, 0.0, loud, 0.9);
            }
            if p.bubbles > 0.0 && (self.chance() + 1.0) * 0.5 < 1.6 * p.bubbles * m / rate {
                let hz = 260.0 + 420.0 * self.chance().abs();
                self.blip(hz, 9.0, 0.028 * bed, 34.0);
            }
            if p.rain > 0.0 {
                if (self.chance() + 1.0) * 0.5 < 26.0 * m / rate {
                    let (hz, loud) = (1400.0 + 3800.0 * self.chance().abs(), (0.006 + 0.03 * self.chance().abs().powi(4)) * bed);
                    self.blip(hz, -3.0, loud, 5.0);
                }
                for (c, x) in s.iter_mut().enumerate() {
                    let n = self.chance();
                    let d = &mut self.drizzle[c];
                    d[0] += (n - d[0]) * 0.55;
                    d[1] += (d[0] - d[1]) * 0.06;
                    *x += (d[0] - d[1]) * 0.03 * self.gust * bed;
                }
            }
            for b in &mut self.blips {
                if b.loud >= 1e-4 {
                    let x = b.turn.sin() * b.loud;
                    b.turn = (b.turn + b.step) % TAU;
                    b.step *= b.bend;
                    b.loud *= b.fade;
                    s[0] += x * (1.0 - b.side);
                    s[1] += x * (1.0 + b.side);
                }
            }
            f.copy_from_slice(&s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 44_100.0;

    /// (left, right) tones for a second.
    fn tone(hz: f32, right: f32) -> Vec<f32> {
        (0..RATE as usize).flat_map(|i| {
            let x = (TAU * hz * i as f32 / RATE).sin() * 0.4;
            [x, x * right]
        }).collect()
    }

    fn through(key: &str, much: f64, mut song: Vec<f32>) -> Vec<f32> {
        let mut s = Scene::new(RATE as f64);
        let fx = Fx { scene: number(key), scene_much: much, ..Default::default() };
        song.chunks_mut(882).for_each(|b| s.run(b, &fx));
        song
    }

    /// How loud the second half is.
    fn loud(s: &[f32]) -> f32 {
        let s = &s[s.len() / 2..];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn nothing_happens_without_one() {
        let song = tone(440.0, 1.0);
        assert_eq!(through("", 1.0, song.clone()), song);
        for (key, _) in ALL {
            assert_eq!(through(key, 0.0, song.clone()), song, "{key}");
        }
    }

    #[test]
    fn every_place_lets_through_what_it_should() {
        let part = |key: &str, hz: f32| loud(&through(key, 1.0, tone(hz, 1.0))) / loud(&tone(hz, 1.0));
        assert!(part("water", 80.0) > 0.8 && part("water", 5000.0) < 0.05, "{} {}", part("water", 80.0), part("water", 5000.0));
        assert!(part("wall", 70.0) > 0.8 && part("wall", 2000.0) < 0.02);
        assert!(part("radio", 60.0) < 0.1 && part("radio", 1200.0) > 0.6 && part("radio", 9000.0) < 0.1);
        assert!(part("vinyl", 1000.0) > 0.8 && part("tape", 1000.0) > 0.8 && part("concert", 1000.0) > 0.5);
        // Half way there is half way there.
        let half = loud(&through("wall", 0.5, tone(2000.0, 1.0)));
        assert!(half > loud(&through("wall", 1.0, tone(2000.0, 1.0))) * 3.0 && half < loud(&tone(2000.0, 1.0)));
    }

    #[test]
    fn karaoke_takes_the_middle_away() {
        let voice = loud(&through("hollow", 1.0, tone(900.0, 1.0))) / loud(&tone(900.0, 1.0));
        let guitar = loud(&through("hollow", 1.0, tone(900.0, 0.0))) / loud(&tone(900.0, 0.0));
        let bass = loud(&through("hollow", 1.0, tone(60.0, 1.0))) / loud(&tone(60.0, 1.0));
        assert!(voice < 0.2 && guitar > 0.6 && bass > 0.7, "{voice} {guitar} {bass}");
    }

    /// All the way up, with the samples a second that songs really have: a clean tone stays a tone, and is as loud as before.
    #[test]
    fn a_tone_stays_a_tone() {
        for rate in [44_100.0f32, 48_000.0, 96_000.0] {
            for (key, _) in ALL {
                for (loud, much) in [(0.08f32, 1.0), (0.5, 0.5), (0.5, 0.99), (0.5, 1.0)] {
                    // Low enough for the flat next door, high enough for the radio. (Both sides, but not the same: Karaoke takes that away.)
                    let hz = if key == "radio" || key == "mall" { 900.0 } else { 150.0 };
                    let n = rate as usize * 3;
                    let mut song: Vec<f32> = (0..n).flat_map(|i| { let x = (TAU * hz * i as f32 / rate).sin() * loud; [x, -x] }).collect();
                    if !matches!(key, "hollow" | "concert") {
                        song.chunks_exact_mut(2).for_each(|f| f[1] = f[0]);
                    }
                    let mut s = Scene::new(rate as f64);
                    let fx = Fx { scene: number(key), scene_much: much, ..Default::default() };
                    song.chunks_mut(960).for_each(|b| s.run(b, &fx));
                    let out: Vec<f64> = song[n..].chunks_exact(2).map(|f| f[0] as f64).collect();
                    // What's left when everything around the tone is taken out. (Tapes wobble, so it isn't at one pitch only.)
                    let all = out.iter().map(|x| x * x).sum::<f64>() / out.len() as f64;
                    let mut near = 0.0;
                    let piece = rate as usize / 10;
                    for part in out.chunks_exact(piece) {
                        let power = |hz: f64| {
                            let (mut re, mut im) = (0.0, 0.0);
                            for (i, x) in part.iter().enumerate() {
                                let (sin, cos) = (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin_cos();
                                (re, im) = (re + x * cos, im + x * sin);
                            }
                            2.0 * (re * re + im * im) / (piece * piece) as f64
                        };
                        near += (-1..=1).map(|k| power(hz as f64 + k as f64 * 10.0)).sum::<f64>();
                    }
                    let near = near / (out.len() / piece) as f64;
                    let (change, noise) = (10.0 * (all / (loud * loud / 2.0) as f64).log10(), 10.0 * ((all - near).max(1e-12) / all).log10());
                    assert!(noise < -17.0, "{key} at {rate}, {much}, {loud}: noise {noise:.1} dB");
                    assert!((-7.0..6.0).contains(&change), "{key} at {rate}, {much}, {loud}: {change:.1} dB louder");
                }
            }
        }
    }

    #[test]
    fn nothing_gets_out_of_hand() {
        for (key, _) in ALL {
            // Full scale noise and bass, one place after the other in the middle of it.
            let mut s = Scene::new(RATE as f64);
            let mut song: Vec<f32> = tone(55.0, 1.0).iter().zip(tone(3000.0, -1.0)).map(|(a, b)| (a + b) * 1.2).collect();
            for (n, b) in song.chunks_mut(960).enumerate() {
                let fx = Fx { scene: if n < 40 { number(key) } else { number("water") }, scene_much: 1.0, ..Default::default() };
                s.run(b, &fx);
            }
            let peak = song.iter().fold(0f32, |m, x| m.max(x.abs()));
            assert!(song.iter().all(|x| x.is_finite()) && peak < 4.0, "{key}: {peak}");
            // No clicks when one takes over: neighbours stay close for what's in there.
            let jump = song[40 * 960 - 960..].windows(3).map(|w| (w[2] - w[0]).abs()).fold(0f32, f32::max);
            assert!(jump < 1.6, "{key}: {jump}");
        }
    }
}
