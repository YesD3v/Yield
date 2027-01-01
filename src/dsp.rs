// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What's done to the sound: speed and pitch, the same loudness for every song, the equalizer, a room, 8D and the
//! limiter. All of it works on stereo, and with nothing switched on the sound passes through untouched.

use crate::scene::{Scene, Sieve};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Fx {
    pub speed: f64,
    pub semitones: f64,
    /// The pitch goes along with the speed, like a record.
    pub pitch_follows: bool,
    pub reverb: f64,
    /// 0 a room, 1 a hall, 2 space.
    pub room: u8,
    pub orbit: bool,
    pub orbit_seconds: f64,
    pub eq_on: bool,
    pub eq: [f64; BANDS.len()],
    /// The bass booster, 0..1.
    pub bass: f64,
    /// Where the music seems to come from (see `scene`; 0 is nowhere), and how much of that there is.
    pub scene: u8,
    pub scene_much: f64,
    pub level: bool,
    pub level_target: f64,
}

impl Default for Fx {
    fn default() -> Self {
        Fx { speed: 1.0, semitones: 0.0, pitch_follows: false, reverb: 0.0, room: 1, orbit: false, orbit_seconds: 10.0, eq_on: false, eq: [0.0; BANDS.len()], bass: 0.0, scene: 0, scene_much: 0.0, level: false, level_target: -14.0 }
    }
}

impl Fx {
    pub fn pitch(&self) -> f64 {
        2f64.powf(self.semitones / 12.0) * if self.pitch_follows { self.speed } else { 1.0 }
    }
    pub fn eq_works(&self) -> bool {
        self.eq_on && self.eq.iter().any(|g| g.abs() > 0.01)
    }
    fn may_peak(&self, leveled: bool) -> bool {
        self.level && leveled || self.reverb > 0.0 || self.orbit || self.eq_works() || self.bass > 0.0 || self.scene > 0
    }
    /// Up to where it's bass that's turned up (in Hz), and how much louder than it was the loudest pitch gets, in dB: there, and above.
    fn most(&self) -> (f32, f64, f64) {
        let eq = if self.eq_works() { self.eq } else { [0.0; BANDS.len()] };
        let top = |from: i32, to: i32| (from..to).map(|i| eq_response(&eq, 22.0 * 2f64.powf(i as f64 / 3.0))).fold(0.0, f64::max);
        let (to, from) = if eq[2].max(eq[3]) > 3.0 { (BASS * 1.8, 13) } else { (BASS, 10) };
        (to, top(0, from).max(DEEP * self.bass), top(from, 30))
    }
}

/// The equalizer's bands, an octave apart, and how far each goes up and down.
pub const BANDS: [f64; 10] = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const REACH: f64 = 20.0;
/// What the bass booster lifts, and how far at most.
const BASS: f32 = 128.0;
const DEEP: f64 = 17.0;

/// Until 2026.12.28 there were five bands. A curve from then, as it's drawn with ten.
pub fn widen(gains: &[f64]) -> [f64; BANDS.len()] {
    const BEFORE: [f64; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];
    if gains.len() != BEFORE.len() {
        return std::array::from_fn(|i| gains.get(i).copied().unwrap_or(0.0).clamp(-REACH, REACH));
    }
    BANDS.map(|hz| {
        let i = BEFORE.iter().rposition(|b| *b <= hz).unwrap_or(0).min(BEFORE.len() - 2);
        let t = ((hz / BEFORE[i]).ln() / (BEFORE[i + 1] / BEFORE[i]).ln()).clamp(0.0, 1.0);
        (((gains[i] + (gains[i + 1] - gains[i]) * t) * 2.0).round() / 2.0).clamp(-REACH, REACH)
    })
}

// ---------------------------------------------------------------- speed and pitch

/// Stereo frames waiting in line.
#[derive(Default)]
struct Line {
    data: Vec<f32>,
    start: usize,
}

impl Line {
    fn frames(&self) -> usize {
        self.data.len() / 2 - self.start
    }
    fn at(&self, i: usize, c: usize) -> f32 {
        self.data[(self.start + i) * 2 + c]
    }
    fn drop_front(&mut self, n: usize) {
        self.start += n.min(self.frames());
        if self.start > 16384 {
            self.data.drain(..self.start * 2);
            self.start = 0;
        }
    }
    fn clear(&mut self) {
        self.data.clear();
        self.start = 0;
    }
}

/// The sound is cut into short overlapping pieces, laid out closer together or further apart (each one taken from
/// where it best continues the last, so there are no clicks), then resampled for the pitch.
pub struct Stretch {
    overlap: usize,
    seek: usize,
    sequence: usize,
    block: usize,
    input: Line,
    mid: Line,
    tail: Vec<f32>,
    has_tail: bool,
    ended: bool,
    active: bool,
    skip: f64,
    read_at: f64,
}

impl Stretch {
    pub fn new(rate: u32) -> Self {
        let r = rate as usize;
        let overlap = r / 100;
        Stretch {
            overlap,
            seek: r * 16 / 1000,
            sequence: r * 60 / 1000,
            block: r / 20,
            input: Line::default(),
            mid: Line::default(),
            tail: vec![0.0; overlap * 2],
            has_tail: false,
            ended: false,
            active: false,
            skip: 0.0,
            read_at: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.input.clear();
        self.mid.clear();
        self.has_tail = false;
        self.ended = false;
        self.active = false;
        self.skip = 0.0;
        self.read_at = 0.0;
    }

    /// Frames of the song that were read but not handed on yet, so positions stay exact.
    pub fn held(&self, fx: &Fx) -> f64 {
        if !self.active { 0.0 } else { self.input.frames() as f64 + self.mid.frames() as f64 * fx.speed / fx.pitch() }
    }

    /// Fills `out` from `source` (which gives fewer samples than asked when it has no more for now).
    pub fn read(&mut self, out: &mut [f32], fx: &Fx, source: &mut dyn FnMut(&mut [f32]) -> usize) -> usize {
        let pitch = fx.pitch();
        let wanted = (fx.speed - 1.0).abs() > 0.001 || (pitch - 1.0).abs() > 0.001;
        if wanted {
            self.active = true;
        } else if !self.active || self.input.frames() == 0 && self.mid.frames() <= 1 {
            self.reset();
            return source(out);
        }
        self.ended = false;
        let mut done = 0;
        while done < out.len() {
            done += self.resample(&mut out[done..], pitch);
            if done >= out.len() {
                break;
            }
            if !wanted {
                if self.input.frames() > 0 {
                    self.drain();
                    continue;
                }
                self.reset();
                done += source(&mut out[done..]);
                break;
            }
            if !self.piece(fx.speed / pitch, source) {
                break;
            }
        }
        done
    }

    fn piece(&mut self, tempo: f64, source: &mut dyn FnMut(&mut [f32]) -> usize) -> bool {
        let hop = self.sequence - self.overlap;
        let need = self.seek + self.sequence + self.overlap;
        let aim = need.max((hop as f64 * tempo) as usize + 1);
        while self.input.frames() < aim && !self.ended {
            let want = (aim - self.input.frames()).max(self.block);
            let from = self.input.data.len();
            self.input.data.resize(from + want * 2, 0.0);
            let n = source(&mut self.input.data[from..]);
            self.input.data.truncate(from + n);
            self.ended = n < want * 2;
        }
        if self.input.frames() < need {
            return false; // the rest of the song isn't here yet, or it's the very end (a fraction of a second)
        }
        let at = if self.has_tail { self.best_start() } else { 0 };
        for i in 0..hop {
            for c in 0..2 {
                let now = self.input.at(at + i, c);
                let mix = (i as f32 + 0.5) / self.overlap as f32;
                self.mid.data.push(if self.has_tail && i < self.overlap { self.tail[i * 2 + c] * (1.0 - mix) + now * mix } else { now });
            }
        }
        for i in 0..self.overlap {
            for c in 0..2 {
                self.tail[i * 2 + c] = self.input.at(at + hop + i, c);
            }
        }
        self.has_tail = true;
        self.skip += hop as f64 * tempo;
        let whole = self.skip as usize;
        self.skip -= whole as f64;
        self.input.drop_front(whole);
        true
    }

    /// What's left goes out as it is.
    fn drain(&mut self) {
        for i in 0..self.input.frames() {
            for c in 0..2 {
                let now = self.input.at(i, c);
                let mix = (i as f32 + 0.5) / self.overlap as f32;
                self.mid.data.push(if self.has_tail && i < self.overlap { self.tail[i * 2 + c] * (1.0 - mix) + now * mix } else { now });
            }
        }
        self.input.clear();
        self.has_tail = false;
    }

    fn best_start(&self) -> usize {
        let search = |from: usize, to: usize, step: usize, skip: usize| {
            let (mut best, mut top) = (from, f64::NEG_INFINITY);
            let mut s = from;
            while s <= to {
                let (mut dot, mut power) = (0f64, 1e-6f64);
                let mut i = 0;
                while i < self.overlap {
                    let a = (self.tail[i * 2] + self.tail[i * 2 + 1]) as f64;
                    let b = (self.input.at(s + i, 0) + self.input.at(s + i, 1)) as f64;
                    dot += a * b;
                    power += b * b;
                    i += skip;
                }
                let score = dot / power.sqrt();
                if score > top {
                    (best, top) = (s, score);
                }
                s += step;
            }
            best
        };
        let near = search(0, self.seek, 8, 4);
        search(near.saturating_sub(8), (near + 8).min(self.seek), 1, 2)
    }

    fn resample(&mut self, out: &mut [f32], step: f64) -> usize {
        let have = self.mid.frames();
        if (step - 1.0).abs() < 0.0001 && self.read_at == 0.0 {
            let n = (out.len() / 2).min(have);
            let from = self.mid.start * 2;
            out[..n * 2].copy_from_slice(&self.mid.data[from..from + n * 2]);
            self.mid.drop_front(n);
            return n * 2;
        }
        let mut made = 0;
        while made * 2 < out.len() {
            let i = self.read_at as usize;
            if i + 2 >= have {
                break;
            }
            let t = (self.read_at - i as f64) as f32;
            for c in 0..2 {
                let (a, b) = (self.mid.at(i.saturating_sub(1), c), self.mid.at(i, c));
                let (d, e) = (self.mid.at(i + 1, c), self.mid.at(i + 2, c));
                out[made * 2 + c] = b + 0.5 * t * (d - a + t * (2.0 * a - 5.0 * b + 4.0 * d - e + t * (3.0 * (b - d) + e - a)));
            }
            made += 1;
            self.read_at += step;
        }
        // All but the sample before the next one: the curve needs it.
        let used = (self.read_at as usize).saturating_sub(1).min(have);
        self.mid.drop_front(used);
        self.read_at -= used as f64;
        made * 2
    }
}

// ---------------------------------------------------------------- the rest

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn new(band: usize, rate: f64, db: f64) -> Self {
        // The outer ones reach on to the end: there's nobody else for what's beyond them.
        match band {
            0 => Self::shelf(BANDS[0] * 1.35, rate, db, true),
            9 => Self::shelf(BANDS[9] / 1.35, rate, db, false),
            _ => {
                let w = 2.0 * PI * BANDS[band].min(rate * 0.45) / rate;
                let (g, alpha) = (10f64.powf(db / 40.0), w.sin() / 2.0 / 1.25);
                Self::of([1.0 + alpha * g, -2.0 * w.cos(), 1.0 - alpha * g], 1.0 + alpha / g, [-2.0 * w.cos(), 1.0 - alpha / g])
            }
        }
    }

    /// Everything below this pitch (or above it) louder by so much.
    fn shelf(hz: f64, rate: f64, db: f64, low: bool) -> Self {
        let w = 2.0 * PI * hz.min(rate * 0.45) / rate;
        let (sin, cos) = w.sin_cos();
        let g = 10f64.powf(db / 40.0);
        let alpha = sin / 2.0 * ((g + 1.0 / g) * (1.0 / 0.8 - 1.0) + 2.0).sqrt();
        let root = 2.0 * g.sqrt() * alpha;
        let s = if low { 1.0 } else { -1.0 };
        Self::of(
            [g * ((g + 1.0) - s * (g - 1.0) * cos + root), s * 2.0 * g * ((g - 1.0) - s * (g + 1.0) * cos), g * ((g + 1.0) - s * (g - 1.0) * cos - root)],
            (g + 1.0) + s * (g - 1.0) * cos + root,
            [s * -2.0 * ((g - 1.0) + s * (g + 1.0) * cos), (g + 1.0) + s * (g - 1.0) * cos - root],
        )
    }

    fn of(b: [f64; 3], a0: f64, a: [f64; 2]) -> Self {
        Biquad { b: b.map(|v| v / a0), a: a.map(|v| v / a0), ..Default::default() }
    }

    /// How loud it makes a pitch, in dB.
    fn response(&self, hz: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * hz / rate;
        let part = |c0: f64, c1: f64, c2: f64| {
            let re = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
            let im = c1 * w.sin() + c2 * (2.0 * w).sin();
            re * re + im * im
        };
        10.0 * (part(self.b[0], self.b[1], self.b[2]) / part(1.0, self.a[0], self.a[1])).log10()
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// How loud the equalizer makes a pitch, in dB.
pub fn eq_response(gains: &[f64; BANDS.len()], hz: f64) -> f64 {
    let rate = 48000.0;
    (0..BANDS.len()).filter(|i| gains[*i] != 0.0).map(|i| Biquad::new(i, rate, gains[i]).response(hz, rate)).sum()
}

/// Bass that's turned up needs room, and at full volume there is none: a song is as loud as it can be already. So the bass
/// goes its own way. The rest gives way a little and keeps what it needs, and the bass fills all that's left, however far it's
/// turned up: rounded off there instead of pushing the voices down with every beat. What that adds to it, its overtones, is
/// also what small speakers and earbuds can play of it.
struct Bass {
    /// 0..1: how far this is in the way of the sound, so it comes and goes without a click.
    here: f32,
    cross: f32,
    split: [[Sieve; 3]; 2],
    round: [Sieve; 2],
    /// What keeps the rest below its part.
    rest: Limiter,
    late: Vec<[f32; 4]>,
    at: usize,
    loud: f32,
    gain: [f32; 2],
}

impl Bass {
    fn new(rate: f64) -> Bass {
        Bass { here: 0.0, cross: BASS, split: Default::default(), round: Default::default(), rest: Limiter::new(rate), late: vec![[0.0; 4]; (rate * 0.003) as usize], at: 0, loud: 0.0, gain: [1.0; 2] }
    }

    /// `up` and `down`: what the bass is multiplied by, and the rest. `cross`: where one ends and the other begins. `top`: how loud it may all get, `part` of it for the rest.
    fn run(&mut self, buf: &mut [f32], on: bool, (up, down): (f32, f32), cross: f32, top: f32, part: f32, rate: f64) {
        let tune = |hz: f32| (PI as f32 * hz / rate as f32).tan();
        let over = tune(520.0);
        let ease = |ms: f64| 1.0 - (-1000.0 / (ms * rate)).exp() as f32;
        let (glide, rise, fall, step) = (ease(50.0), ease(1.2), ease(90.0), 1.0 / (rate as f32 * 0.05));
        for piece in buf.chunks_mut(256) {
            self.cross += (cross - self.cross) * 0.1;
            let at = tune(self.cross);
            let mut rest = [0f32; 256];
            let mut low = [[0f32; 2]; 128];
            for (i, f) in piece.chunks_exact_mut(2).enumerate() {
                self.gain[0] += (up - self.gain[0]) * glide;
                self.gain[1] += (down - self.gain[1]) * glide;
                let mut now = [0f32; 4];
                for c in 0..2 {
                    let [a, b, d] = &mut self.split[c];
                    let (l, h) = a.run(f[c], at, 1.414);
                    now[c] = b.run(l, at, 1.414).0;
                    now[2 + c] = f[c];
                    rest[i * 2 + c] = d.run(h, at, 1.414).1 * self.gain[1];
                }
                // (As late as the rest, which is looked at ahead of time.)
                let next = (self.at + 1) % self.late.len();
                self.late[self.at] = now;
                let then = self.late[next];
                self.at = next;
                low[i] = [then[0], then[1]];
                (f[0], f[1]) = (then[2], then[3]);
            }
            let n = piece.len();
            self.rest.run(&mut rest[..n], true, top * part, rate);
            for (i, f) in piece.chunks_exact_mut(2).enumerate() {
                self.here = (self.here + if on { step } else { -step }).clamp(0.0, 1.0);
                let r = [rest[i * 2], rest[i * 2 + 1]];
                let peak = r[0].abs().max(r[1].abs());
                self.loud += (peak - self.loud) * if peak > self.loud { rise } else { fall };
                // (The loudest moments of the two seldom meet: when they do, the limiter is still there.)
                let room = (top * 1.05 - self.loud * 0.75).max(top * 0.5);
                for c in 0..2 {
                    let x = low[i][c] * self.gain[0];
                    let y = self.round[c].run(room * (x / room).tanh(), over, 1.3).0;
                    f[c] += (r[c] + y - f[c]) * self.here;
                }
            }
        }
    }
}

pub struct Room {
    kind: u8,
    loops: Vec<Vec<f32>>,
    smears: Vec<Vec<f32>>,
    wait: [Vec<f32>; 2],
    first: usize,
    length: [usize; 8],
    smear: [usize; 4],
    decay: [f32; 8],
    soft: f32,
    dull: [f32; 8],
    low: [f32; 2],
    at: usize,
    sway: f64,
    wet: f32,
}

const LOOP_MS: [f64; 8] = [37.3, 41.9, 46.7, 53.1, 59.9, 67.3, 74.1, 82.7];
const SMEAR_MS: [f64; 4] = [4.7, 7.9, 5.3, 8.9];

impl Room {
    pub fn new(kind: u8, rate: f64) -> Self {
        // size, seconds until the echoes are gone, how dull the walls are, and until the first echo
        let (size, seconds, dull, first) = match kind {
            0 => (0.55, 0.9, 0.42, 0.006),
            2 => (1.6, 6.0, 0.62, 0.032),
            _ => (1.0, 2.6, 0.52, 0.018),
        };
        let line = |n: f64| vec![0f32; (n as usize).next_power_of_two()];
        let length = LOOP_MS.map(|ms| (ms * size * rate / 1000.0) as usize | 1);
        Room {
            kind,
            loops: LOOP_MS.iter().map(|ms| line(ms * size * rate / 1000.0 + 64.0)).collect(),
            smears: SMEAR_MS.iter().map(|ms| line(ms * rate / 1000.0 + 8.0)).collect(),
            wait: [line(rate / 20.0), line(rate / 20.0)],
            first: (first * rate) as usize,
            decay: length.map(|n| 10f64.powf(-3.0 * n as f64 / rate / seconds) as f32),
            length,
            smear: SMEAR_MS.map(|ms| (ms * rate / 1000.0) as usize | 1),
            soft: (1.0 - dull) as f32,
            dull: [0.0; 8],
            low: [0.0; 2],
            at: 1 << 20,
            sway: 0.0,
            wet: 0.0,
        }
    }

    fn spread(&mut self, which: usize, x: f32) -> f32 {
        let line = &mut self.smears[which];
        let m = line.len() - 1;
        let y = line[(self.at - self.smear[which]) & m] - 0.62 * x;
        line[self.at & m] = x + 0.62 * y;
        y
    }

    pub fn run(&mut self, buf: &mut [f32], to: f32, rate: f64) {
        let ease = 1.0 - (-1.0 / (rate * 0.12)).exp() as f32;
        let cut = 1.0 - (-2.0 * PI * 130.0 / rate).exp() as f32; // the bass stays out of it, or it turns to mud
        let step = 2.0 * PI * 0.7 / rate;
        let mask = self.wait[0].len() - 1;
        for f in buf.chunks_exact_mut(2) {
            self.wet += (to - self.wet) * ease;
            for c in 0..2 {
                self.low[c] += (f[c] - self.low[c]) * cut;
                self.wait[c][self.at & mask] = f[c] - self.low[c];
            }
            let first = (self.at - self.first) & mask;
            let (l, r) = (self.wait[0][first], self.wait[1][first]);
            let a = self.spread(0, l);
            let a = self.spread(1, a);
            let b = self.spread(2, r);
            let b = self.spread(3, b);
            // Two of the loops sway by a hair, so the echoes never ring at one note.
            self.sway += step;
            let sway = (self.sway.sin() * 6.0 + 7.0) as f32;
            let mut out = [0f32; 8];
            for k in 0..8 {
                let line = &self.loops[k];
                let m = line.len() - 1;
                let heard = if k == 2 || k == 5 {
                    let back = self.length[k] as f32 + if k == 2 { sway } else { 14.0 - sway };
                    let (whole, t) = (back as usize, back.fract());
                    line[(self.at - whole) & m] * (1.0 - t) + line[(self.at - whole - 1) & m] * t
                } else {
                    line[(self.at - self.length[k]) & m]
                };
                self.dull[k] += (heard - self.dull[k]) * self.soft;
                out[k] = self.dull[k] * self.decay[k];
            }
            let sum = out.iter().sum::<f32>() * 0.25;
            for k in 0..8 {
                let m = self.loops[k].len() - 1;
                self.loops[k][self.at & m] = if k % 2 == 0 { a } else { b } * 0.5 + out[k] - sum;
            }
            let wet = [(out[0] - out[2] + out[4] - out[6]) * 0.9 + out[1] * 0.25, (out[1] - out[3] + out[5] - out[7]) * 0.9 + out[0] * 0.25];
            for c in 0..2 {
                f[c] = f[c] * (1.0 - self.wet * 0.35) + wet[c] * self.wet * 1.5;
            }
            self.at += 1;
        }
        self.sway %= 2.0 * PI;
    }
}

/// The music circles the listener's head. The bass stays in the middle, where it's felt rather than placed.
struct Orbit {
    delay: [f32; 256],
    at: usize,
    angle: f64,
    amount: f32,
    low: f32,
    dull: [f32; 2],
}

impl Orbit {
    fn run(&mut self, buf: &mut [f32], on: bool, seconds: f64, rate: f64) {
        let step = 2.0 * PI / (seconds.max(1.0) * rate);
        let glide = 1.0 / (rate as f32 * 0.6);
        let bass = 1.0 - (-2.0 * PI * 140.0 / rate).exp() as f32;
        for f in buf.chunks_exact_mut(2) {
            self.amount = (self.amount + if on { glide } else { -glide }).clamp(0.0, 1.0);
            let (mid, side) = ((f[0] + f[1]) * 0.5, (f[0] - f[1]) * 0.5);
            self.low += (mid - self.low) * bass;
            let moving = mid - self.low;
            self.delay[self.at] = moving;
            let (pan, front) = (self.angle.sin() as f32, self.angle.cos() as f32);
            self.angle = (self.angle + step) % (2.0 * PI);
            let late = 0.00062 * rate as f32 * pan.abs();
            let (w, t) = (late as usize, late.fract());
            let (a, b) = (self.delay[(self.at + 256 - w) & 255], self.delay[(self.at + 255 - w) & 255]);
            let far = a + (b - a) * t;
            let ears = if pan < 0.0 { [moving, far] } else { [far, moving] };
            let place = (pan as f64 * 0.86 + 1.0) * PI / 4.0;
            let gain = [place.cos() as f32 * 1.36, place.sin() as f32 * 1.36];
            let shade = 0.55 + 0.45 * (front + 0.6).clamp(0.0, 1.0); // behind the head, highs are shaded
            for c in 0..2 {
                self.dull[c] += (ears[c] - self.dull[c]) * shade;
                let out = self.low + self.dull[c] * gain[c] + if c == 0 { side } else { -side } * 0.35;
                f[c] += (out * 0.92 - f[c]) * self.amount;
            }
            self.at = (self.at + 1) & 255;
        }
    }
}

/// Keeps the loudest moments under full scale without being heard: it looks 3 ms ahead and lets go slowly.
struct Limiter {
    ahead: usize,
    line: Vec<f32>,
    steps: Vec<f32>,
    coming: std::collections::VecDeque<(u64, f32)>,
    at: usize,
    now: u64,
    held: f32,
    sum: f64,
}

impl Limiter {
    fn new(rate: f64) -> Self {
        let ahead = (rate * 0.003) as usize;
        Limiter { ahead, line: vec![0.0; ahead * 2], steps: vec![1.0; ahead], coming: Default::default(), at: 0, now: 0, held: 1.0, sum: ahead as f64 }
    }

    /// `top`: how loud it may get.
    fn run(&mut self, buf: &mut [f32], on: bool, top: f32, rate: f64) {
        let release = 1.0 - (-1.0 / (rate * 0.12)).exp() as f32;
        for f in buf.chunks_exact_mut(2) {
            let peak = f[0].abs().max(f[1].abs());
            let want = if on && peak > top { top / peak } else { 1.0 };
            while self.coming.back().is_some_and(|x| x.1 >= want) {
                self.coming.pop_back();
            }
            self.coming.push_back((self.now, want));
            if self.coming[0].0 + self.ahead as u64 <= self.now {
                self.coming.pop_front();
            }
            let low = self.coming.front().map_or(1.0, |x| x.1);
            self.held = if low < self.held { low } else { (self.held + (low - self.held) * release + 1e-7).min(1.0) };
            self.sum += (self.held - self.steps[self.at]) as f64;
            self.steps[self.at] = self.held;
            let gain = (self.sum / self.ahead as f64) as f32;
            let gain = if gain > 0.99999 { 1.0 } else { gain };
            let next = (self.at + 1) % self.ahead;
            for c in 0..2 {
                self.line[self.at * 2 + c] = f[c];
                f[c] = self.line[next * 2 + c] * gain;
            }
            self.at = next;
            self.now += 1;
        }
    }
}

/// Everything after speed and pitch, in order.
pub struct Chain {
    rate: f64,
    gain: Option<f32>,
    eq: Option<([f64; BANDS.len()], [[Biquad; BANDS.len()]; 2])>,
    bass: Option<Box<Bass>>,
    /// What the boosts get to work with: which ones, how much they make of it at most, and how much quieter it starts out.
    boost: (([f64; BANDS.len()], f64), (f32, f64, f64), f32),
    scene: Scene,
    room: Option<Room>,
    orbit: Orbit,
    limiter: Limiter,
}

impl Chain {
    pub fn new(rate: u32) -> Self {
        let orbit = Orbit { delay: [0.0; 256], at: 0, angle: 0.0, amount: 0.0, low: 0.0, dull: [0.0; 2] };
        Chain { rate: rate as f64, gain: None, eq: None, bass: None, boost: (([0.0; BANDS.len()], 0.0), (BASS, 0.0, 0.0), 1.0), scene: Scene::new(rate as f64), room: None, orbit, limiter: Limiter::new(rate as f64) }
    }

    /// `volume` is what the system turns it down to afterwards (0..1). It does that with sound that may be louder than full
    /// scale, so whoever doesn't listen at full volume has that much room for bass, without the rest having to give way.
    pub fn run(&mut self, buf: &mut [f32], fx: &Fx, lufs: Option<f64>, volume: f32) {
        let volume = volume.clamp(0.06, 1.0);
        // (Somewhere else comes first: it's the song that's played there, not what's made of it afterwards.)
        self.scene.run(buf, fx);
        // The same loudness: a song that isn't known yet starts as it is and glides to its place.
        let change = match lufs {
            Some(l) if fx.level => (fx.level_target - l).clamp(-24.0, 9.0),
            _ => 0.0,
        };
        let to = 10f64.powf(change / 20.0) as f32;
        let mut gain = self.gain.unwrap_or(to);
        if gain != to || to != 1.0 {
            let ease = 1.0 - (-1.0 / (self.rate * 0.5)).exp() as f32;
            for f in buf.chunks_exact_mut(2) {
                gain += (to - gain) * ease;
                f[0] *= gain;
                f[1] *= gain;
            }
            if (gain - to).abs() < 0.0005 {
                gain = to;
            }
        }
        self.gain = Some(gain);

        // Boosts need room above the song. For the bass there's a way of its own (`Bass`). What's turned up in the voices and
        // above and doesn't fit comes off the whole song first, most of it: then it's as much louder than the rest as it should be.
        let what = (if fx.eq_works() { fx.eq } else { [0.0; BANDS.len()] }, fx.bass);
        if self.boost.0 != what {
            (self.boost.0, self.boost.1) = (what, fx.most());
        }
        let room = -20.0 * (volume as f64).log10();
        let (cross, deep, high) = self.boost.1;
        let to = 10f64.powf(-(high * 0.9 - room).max(0.0) * 0.72 / 20.0) as f32;
        if to != 1.0 || self.boost.2 != 1.0 {
            let ease = 1.0 - (-1.0 / (self.rate * 0.05)).exp() as f32;
            for f in buf.chunks_exact_mut(2) {
                self.boost.2 += (to - self.boost.2) * ease;
                f[0] *= self.boost.2;
                f[1] *= self.boost.2;
            }
            if (self.boost.2 - to).abs() < 0.0002 {
                self.boost.2 = to;
            }
        }
        if fx.eq_works() {
            if self.eq.as_ref().is_none_or(|e| e.0 != fx.eq) {
                let mut bands: [Biquad; BANDS.len()] = std::array::from_fn(|i| Biquad::new(i, self.rate, fx.eq[i]));
                let mut sides = [bands; 2];
                // (While a band is dragged the sound goes on where it was.)
                if let Some((_, old)) = &self.eq {
                    for (side, old) in sides.iter_mut().zip(old) {
                        side.iter_mut().zip(old).for_each(|(n, o)| (n.x, n.y) = (o.x, o.y));
                    }
                }
                bands = sides[0];
                self.eq = Some((fx.eq, [bands, sides[1]]));
            }
            let (gains, sides) = self.eq.as_mut().unwrap();
            for (c, side) in sides.iter_mut().enumerate() {
                for (q, _) in side.iter_mut().zip(gains.iter()).filter(|g| *g.1 != 0.0) {
                    buf.iter_mut().skip(c).step_by(2).for_each(|x| *x = q.run(*x as f64) as f32);
                }
            }
        } else {
            self.eq = None;
        }
        let top = 0.985 / volume;
        if deep > 0.5 || self.bass.is_some() {
            let bass = self.bass.get_or_insert_with(|| Box::new(Bass::new(self.rate)));
            // How much the rest gives way: less the more the volume leaves anyway.
            let much = (deep / 10.0).min(1.0);
            let down = 3.5 * much * (1.0 - room / 6.0).clamp(0.0, 1.0);
            let by = |db: f64| 10f64.powf(db / 20.0) as f32;
            bass.run(buf, deep > 0.5, (by(DEEP * fx.bass), by(-down)), cross, top, 1.0 - 0.42 * much as f32, self.rate);
            if deep <= 0.5 && bass.here <= 0.0 {
                self.bass = None;
            }
        }

        if fx.reverb > 0.0 || self.room.is_some() {
            if self.room.as_ref().is_none_or(|r| r.kind != fx.room) {
                let wet = self.room.as_ref().map_or(0.0, |r| r.wet);
                self.room = Some(Room { wet, ..Room::new(fx.room, self.rate) });
            }
            let room = self.room.as_mut().unwrap();
            room.run(buf, fx.reverb as f32, self.rate);
            if fx.reverb <= 0.0 && room.wet < 0.0005 {
                self.room = None;
            }
        }
        if fx.orbit || self.orbit.amount > 0.0 {
            self.orbit.run(buf, fx.orbit, fx.orbit_seconds, self.rate);
        }
        // (Should anything ever go wrong with all these numbers, it's one hiccup, not silence until the next start.)
        if buf.iter().any(|x| !x.is_finite()) {
            buf.fill(0.0);
            *self = Chain::new(self.rate as u32);
            return;
        }
        // (A song that's left as it is, and nothing else on: then nothing is louder than it was, and nothing is held down.)
        self.limiter.run(buf, fx.may_peak(lufs.is_some()), top, self.rate);
    }
}

// ---------------------------------------------------------------- for the visualizer

/// How strong every pitch is in the last 2048 samples: one number for each 1/2048 of the rate, up to half of it.
fn strengths(samples: &[f32]) -> Option<Vec<f32>> {
    const N: usize = 2048;
    if samples.len() < N {
        return None;
    }
    let (mut re, mut im) = (vec![0f32; N], vec![0f32; N]);
    for i in 0..N {
        let window = 0.5 - 0.5 * (2.0 * PI * i as f64 / (N - 1) as f64).cos() as f32;
        re[(i as u32).reverse_bits() as usize >> (32 - 11)] = samples[i] * window;
    }
    let mut size = 2;
    while size <= N {
        let half = size / 2;
        for k in 0..half {
            let (sin, cos) = (-2.0 * PI * k as f64 / size as f64).sin_cos();
            let (sin, cos) = (sin as f32, cos as f32);
            let mut i = k;
            while i < N {
                let j = i + half;
                let (r, m) = (re[j] * cos - im[j] * sin, re[j] * sin + im[j] * cos);
                (re[j], im[j]) = (re[i] - r, im[i] - m);
                re[i] += r;
                im[i] += m;
                i += size;
            }
        }
        size *= 2;
    }
    re.truncate(N / 2);
    re.iter_mut().zip(im).for_each(|(r, m)| *r = (*r * *r + m * m).sqrt());
    Some(re)
}

/// How loud each of the equalizer's bands is right now (0..1).
pub fn bands_now(samples: &[f32], rate: f64) -> [f32; BANDS.len()] {
    let Some(all) = strengths(samples) else { return [0.0; BANDS.len()] };
    BANDS.map(|hz| {
        let at = |hz: f64| hz * 2048.0 / rate;
        let (from, to) = ((at(hz / 2f64.sqrt()) as usize).max(1), (at(hz * 2f64.sqrt()).ceil() as usize).min(all.len()));
        let peak = all.get(from..to.max(from + 1).min(all.len())).unwrap_or(&[]).iter().fold(0f32, |m, x| m.max(*x)) / 2048.0;
        // (Highs carry less energy: they're lifted, so all of them have something to do.)
        let db = 20.0 * (peak as f64 * 4.0 + 1e-9).log10() + 3.2 * (hz / BANDS[0]).log2();
        ((db + 58.0) / 60.0).clamp(0.0, 1.0) as f32
    })
}

/// The levels of what's heard right now, low to high (0..1), from the last 2048 samples.
pub fn spectrum(samples: &[f32], rate: f64, bands: &mut [f32]) {
    const N: usize = 2048;
    let Some(all) = strengths(samples) else { return bands.fill(0.0) };
    let n = bands.len() as f64;
    let (lo, hi) = (40.0f64, 16000f64.min(rate / 2.0));
    for (b, band) in bands.iter_mut().enumerate() {
        let edge = |b: f64| (lo * (hi / lo).powf(b / n) * N as f64 / rate) as usize;
        let from = edge(b as f64).max(1);
        let to = edge(b as f64 + 1.0).max(from + 1).min(N / 2);
        let peak = all[from..to].iter().fold(0f32, |m, x| m.max(*x)) / N as f32;
        // Highs carry less energy: tilted, so it isn't all bass.
        let db = 20.0 * (peak as f64 * 4.0 + 1e-9).log10() + 12.0 * b as f64 / n;
        *band = ((db + 62.0) / 54.0).clamp(0.0, 1.0) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, seconds: f64) -> Vec<f32> {
        (0..(44100.0 * seconds) as usize).flat_map(|i| [(2.0 * PI * hz * i as f64 / 44100.0).sin() as f32 * 0.5; 2]).collect()
    }

    fn stretched(fx: &Fx, song: &[f32]) -> Vec<f32> {
        let (mut s, mut at, mut out) = (Stretch::new(44100), 0, Vec::new());
        let mut buf = vec![0f32; 4096];
        loop {
            let n = s.read(&mut buf, fx, &mut |o| {
                let n = o.len().min(song.len() - at);
                o[..n].copy_from_slice(&song[at..at + n]);
                at += n;
                n
            });
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() && at >= song.len() {
                return out;
            }
        }
    }

    fn pitch_of(s: &[f32]) -> f64 {
        let mono: Vec<f32> = s.chunks_exact(2).map(|f| f[0]).collect();
        let mid = &mono[mono.len() / 4..mono.len() * 3 / 4];
        mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / (mid.len() as f64 / 44100.0)
    }

    #[test]
    fn untouched_when_off() {
        let song = tone(440.0, 1.0);
        assert_eq!(stretched(&Fx::default(), &song), song);
    }

    #[test]
    fn speed_keeps_the_pitch_and_pitch_keeps_the_length() {
        let song = tone(440.0, 6.0);
        let fast = stretched(&Fx { speed: 1.5, ..Default::default() }, &song);
        assert!((fast.len() as f64 / song.len() as f64 - 1.0 / 1.5).abs() < 0.03, "length {}", fast.len() as f64 / song.len() as f64);
        assert!((pitch_of(&fast) - 440.0).abs() < 6.0, "pitch {}", pitch_of(&fast));
        let high = stretched(&Fx { semitones: 12.0, ..Default::default() }, &song);
        assert!((high.len() as f64 / song.len() as f64 - 1.0).abs() < 0.03, "length {}", high.len() as f64 / song.len() as f64);
        assert!((pitch_of(&high) - 880.0).abs() < 12.0, "pitch {}", pitch_of(&high));
    }

    #[test]
    fn nothing_clips_with_everything_on() {
        let fx = Fx { reverb: 1.0, room: 2, orbit: true, eq_on: true, eq: [20.0, 12.0, 6.0, 0.0, 0.0, 0.0, 6.0, 6.0, 12.0, 20.0], bass: 1.0, scene: 5, scene_much: 1.0, level: true, level_target: -8.0, ..Default::default() };
        let mut song: Vec<f32> = tone(80.0, 4.0).iter().zip(tone(3000.0, 4.0)).map(|(a, b)| (a + b) * 1.2).collect();
        let mut chain = Chain::new(44100);
        song.chunks_mut(960).for_each(|b| chain.run(b, &fx, Some(-16.0), 1.0));
        let peak = song.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 1.0 && peak > 0.3, "peak {peak}");
        // Turned down to a quarter by the system, it may be four times that before.
        let mut song: Vec<f32> = tone(80.0, 4.0).iter().zip(tone(3000.0, 4.0)).map(|(a, b)| (a + b) * 1.2).collect();
        let mut chain = Chain::new(44100);
        song.chunks_mut(960).for_each(|b| chain.run(b, &fx, Some(-16.0), 0.25));
        let peak = song.iter().fold(0f32, |m, s| m.max(s.abs())) * 0.25;
        assert!(peak <= 1.0 && peak > 0.3, "peak {peak}");
    }

    #[test]
    fn something_odd_is_over_at_once() {
        let fx = Fx { bass: 1.0, scene: 7, scene_much: 1.0, reverb: 0.5, eq_on: true, eq: [12.0; 10], ..Default::default() };
        let mut chain = Chain::new(48000);
        let mut odd = tone(80.0, 0.1);
        (odd[100], odd[2001]) = (f32::NAN, f32::INFINITY);
        odd.chunks_mut(960).for_each(|b| chain.run(b, &fx, None, 1.0));
        let mut song = tone(80.0, 1.0);
        song.chunks_mut(960).for_each(|b| chain.run(b, &fx, None, 1.0));
        assert!(odd.iter().chain(&song).all(|x| x.is_finite()) && song.iter().fold(0f32, |m, s| m.max(s.abs())) > 0.3);
    }

    /// How loud a pitch is in the second half, against full scale.
    fn part(song: &[f32], hz: f64) -> f64 {
        let s: Vec<f64> = song[song.len() / 2..].chunks_exact(2).map(|f| f[0] as f64).collect();
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in s.iter().enumerate() {
            let (sin, cos) = (2.0 * PI * hz * i as f64 / 44100.0).sin_cos();
            (re, im) = (re + x * cos, im + x * sin);
        }
        20.0 * ((re * re + im * im).sqrt() * 2.0 / s.len() as f64 + 1e-12).log10()
    }

    /// Somebody turns up the bass of a song that's as loud as songs are: it has to be there, against the voices and also as such.
    #[test]
    fn more_bass_is_more_bass() {
        let song = || -> Vec<f32> { tone(62.0, 3.0).iter().zip(tone(1000.0, 3.0)).map(|(a, b)| a * 0.9 + b * 0.9).collect() };
        let after = |fx: &Fx, volume: f32| {
            let (mut s, mut chain) = (song(), Chain::new(44100));
            s.chunks_mut(960).for_each(|b| chain.run(b, fx, None, volume));
            (part(&s, 62.0), part(&s, 1000.0))
        };
        let plain = after(&Fx::default(), 1.0);
        let up = Fx { eq_on: true, eq: [12.0, 12.0, 9.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], ..Default::default() };
        let boost = Fx { bass: 1.0, ..Default::default() };
        for fx in [&up, &boost] {
            // At full volume, where there's no room at all; and at half of it, as most people listen.
            let (full, half) = (after(fx, 1.0), after(fx, 0.25));
            let more = |a: (f64, f64)| (a.0 - plain.0, (a.0 - a.1) - (plain.0 - plain.1));
            let ((bass, against), (bass2, against2)) = (more(full), more(half));
            assert!(against > 9.0 && against2 > 9.0, "against the voices: {against:.1} {against2:.1}");
            assert!(bass > 2.0 && bass2 > 9.0, "as such: {bass:.1} {bass2:.1}");
            assert!((half.1 - plain.1).abs() < 2.5, "the voices stay where they were: {:.1}", half.1 - plain.1);
        }
    }

    /// What the effects do to real songs: X_SONGS is a folder with some, X_OUT where 20 seconds of each go, as raw samples.
    #[test]
    #[ignore]
    fn real_songs() {
        let (Ok(from), Ok(to)) = (std::env::var("X_SONGS"), std::env::var("X_OUT")) else { return };
        let volume: f32 = std::env::var("X_VOLUME").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let songs: Vec<_> = std::fs::read_dir(from).unwrap().flatten().map(|f| f.path()).take(8).collect();
        std::thread::scope(|all| for (n, f) in songs.iter().enumerate() {
            let to = &to;
            all.spawn(move || {
                let mut d = crate::decode::Decoder::open(&crate::yt::Source::File(f.to_string_lossy().into()), Default::default()).unwrap();
                let rate = d.rate;
                let mut song = vec![0f32; rate as usize * 2 * 75];
                let mut at = 0;
                while at < song.len() {
                    match d.read(&mut song[at..]) { Ok(0) | Err(_) => break, Ok(k) => at += k }
                }
                let song = &song[rate as usize * 2 * 50..at.max(rate as usize * 2 * 51)];
                let save = |name: &str, s: &[f32]| std::fs::write(format!("{to}/{n}-{name}-{rate}.f32"), s[rate as usize * 2 * 3..].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
                save("plain", song);
                let run = |name: &str, fx: Fx| {
                    let (mut s, mut chain) = (song.to_vec(), Chain::new(rate));
                    s.chunks_mut(960).for_each(|b| chain.run(b, &fx, None, volume));
                    save(name, &s);
                };
                for (key, _) in crate::scene::ALL {
                    run(key, Fx { scene: crate::scene::number(key), scene_much: 1.0, ..Default::default() });
                }
                for bass in [0.5, 1.0] {
                    run(&format!("bass{bass}"), Fx { bass, ..Default::default() });
                }
                run("eq20", Fx { eq_on: true, eq: [20.0, 20.0, 12.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], ..Default::default() });
            });
        });
    }

    #[test]
    fn curves_from_before_keep_their_shape() {
        assert_eq!(widen(&[0.0; 5]), [0.0; 10]);
        assert_eq!(widen(&[6.0; 5]), [6.0; 10]);
        let w = widen(&[6.0, 0.0, 0.0, 0.0, -4.0]);
        assert!(w[0] == 6.0 && w[1] > 5.0 && (1.0..5.0).contains(&w[2]) && w[4] == 0.0 && w[9] == -4.0, "{w:?}");
        let ten: Vec<f64> = (0..10).map(|i| i as f64 * 9.0 - 40.0).collect();
        assert_eq!((widen(&ten)[0], widen(&ten)[5], widen(&ten)[9]), (-20.0, 5.0, 20.0));
        assert_eq!(widen(&[]), [0.0; 10]);
    }

    #[test]
    fn equalizer_curve_matches_its_bands() {
        let one = |i: usize| std::array::from_fn(|n| if n == i { 6.0 } else { 0.0 });
        for i in 1..9 {
            assert!((eq_response(&one(i), BANDS[i]) - 6.0).abs() < 0.1 && eq_response(&one(i), BANDS[i] * 4.0).abs() < 1.0, "{i}");
        }
        let r = |hz| eq_response(&one(0), hz);
        assert!((r(20.0) - 6.0).abs() < 1.2 && r(3000.0).abs() < 0.2, "{} {}", r(20.0), r(3000.0));
        let r = |hz| eq_response(&one(9), hz);
        assert!((r(20000.0) - 6.0).abs() < 1.5 && r(200.0).abs() < 0.2, "{} {}", r(20000.0), r(200.0));
    }

    #[test]
    fn bars_rise_where_the_tone_is() {
        for (i, hz) in BANDS.iter().enumerate() {
            let mono: Vec<f32> = tone(*hz, 0.1).chunks_exact(2).map(|f| f[0]).collect();
            let all = bands_now(&mono, 44100.0);
            let top = (0..10).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap();
            assert!(top.abs_diff(i) <= usize::from(i < 2) && all[i] > 0.6, "{hz}: {all:?}");
        }
        assert_eq!(bands_now(&[0.0; 2048], 44100.0), [0.0; 10]);
    }

    #[test]
    fn spectrum_peaks_where_the_tone_is() {
        let mono: Vec<f32> = tone(1000.0, 0.1).chunks_exact(2).map(|f| f[0]).collect();
        let mut bands = [0f32; 32];
        spectrum(&mono, 44100.0, &mut bands);
        let top = bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let at = 40.0 * (400f64).powf((top as f64 + 0.5) / 32.0);
        assert!((700.0..1400.0).contains(&at), "{at}");
    }
}
