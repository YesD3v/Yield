// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What's done to the sound: speed and pitch, the same loudness for every song, the equalizer, a room, 8D and the
//! limiter. All of it works on stereo, and with nothing switched on the sound passes through untouched.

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
    pub eq: [f64; 5],
    pub level: bool,
    pub level_target: f64,
}

impl Default for Fx {
    fn default() -> Self {
        Fx { speed: 1.0, semitones: 0.0, pitch_follows: false, reverb: 0.0, room: 1, orbit: false, orbit_seconds: 10.0, eq_on: false, eq: [0.0; 5], level: false, level_target: -14.0 }
    }
}

impl Fx {
    pub fn pitch(&self) -> f64 {
        2f64.powf(self.semitones / 12.0) * if self.pitch_follows { self.speed } else { 1.0 }
    }
    fn eq_works(&self) -> bool {
        self.eq_on && self.eq.iter().any(|g| g.abs() > 0.01)
    }
    fn may_peak(&self) -> bool {
        self.level || self.reverb > 0.0 || self.orbit || self.eq_works()
    }
}

pub const BANDS: [f64; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];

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
        let w = 2.0 * PI * BANDS[band].min(rate * 0.45) / rate;
        let (sin, cos) = w.sin_cos();
        let g = 10f64.powf(db / 40.0);
        let (b, a0, a) = if band == 0 || band == 4 {
            let alpha = sin / 2.0 * ((g + 1.0 / g) * (1.0 / 0.8 - 1.0) + 2.0).sqrt();
            let root = 2.0 * g.sqrt() * alpha;
            let s = if band == 0 { 1.0 } else { -1.0 };
            (
                [g * ((g + 1.0) - s * (g - 1.0) * cos + root), s * 2.0 * g * ((g - 1.0) - s * (g + 1.0) * cos), g * ((g + 1.0) - s * (g - 1.0) * cos - root)],
                (g + 1.0) + s * (g - 1.0) * cos + root,
                [s * -2.0 * ((g - 1.0) + s * (g + 1.0) * cos), (g + 1.0) + s * (g - 1.0) * cos - root],
            )
        } else {
            let alpha = sin / 2.0;
            ([1.0 + alpha * g, -2.0 * cos, 1.0 - alpha * g], 1.0 + alpha / g, [-2.0 * cos, 1.0 - alpha / g])
        };
        Biquad { b: b.map(|v| v / a0), a: a.map(|v| v / a0), ..Default::default() }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// How loud the equalizer makes a pitch, in dB (for drawing its curve).
pub fn eq_response(gains: &[f64; 5], hz: f64) -> f64 {
    let rate = 48000.0;
    let w = 2.0 * PI * hz / rate;
    (0..5).map(|i| {
        let q = Biquad::new(i, rate, gains[i]);
        let part = |c0: f64, c1: f64, c2: f64| {
            let re = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
            let im = c1 * w.sin() + c2 * (2.0 * w).sin();
            re * re + im * im
        };
        10.0 * (part(q.b[0], q.b[1], q.b[2]) / part(1.0, q.a[0], q.a[1])).log10()
    }).sum()
}

struct Room {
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
    fn new(kind: u8, rate: f64) -> Self {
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

    fn run(&mut self, buf: &mut [f32], to: f32, rate: f64) {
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

    fn run(&mut self, buf: &mut [f32], on: bool, rate: f64) {
        let release = 1.0 - (-1.0 / (rate * 0.12)).exp() as f32;
        for f in buf.chunks_exact_mut(2) {
            let peak = f[0].abs().max(f[1].abs());
            let want = if on && peak > 0.985 { 0.985 / peak } else { 1.0 };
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
    eq: Option<([f64; 5], [[Biquad; 5]; 2], f32)>,
    room: Option<Room>,
    orbit: Orbit,
    limiter: Limiter,
}

impl Chain {
    pub fn new(rate: u32) -> Self {
        let orbit = Orbit { delay: [0.0; 256], at: 0, angle: 0.0, amount: 0.0, low: 0.0, dull: [0.0; 2] };
        Chain { rate: rate as f64, gain: None, eq: None, room: None, orbit, limiter: Limiter::new(rate as f64) }
    }

    pub fn run(&mut self, buf: &mut [f32], fx: &Fx, lufs: Option<f64>) {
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

        if fx.eq_works() {
            if self.eq.as_ref().is_none_or(|e| e.0 != fx.eq) {
                let bands: [Biquad; 5] = std::array::from_fn(|i| Biquad::new(i, self.rate, fx.eq[i]));
                let boost = fx.eq.iter().fold(0f64, |m, g| m.max(*g));
                self.eq = Some((fx.eq, [bands, bands], 10f64.powf(-boost * 0.5 / 20.0) as f32));
            }
            let (_, sides, headroom) = self.eq.as_mut().unwrap();
            for f in buf.chunks_exact_mut(2) {
                for c in 0..2 {
                    f[c] = sides[c].iter_mut().fold(f[c] as f64, |s, q| q.run(s)) as f32 * *headroom;
                }
            }
        } else {
            self.eq = None;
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
        self.limiter.run(buf, fx.may_peak(), self.rate);
    }
}

// ---------------------------------------------------------------- for the visualizer

/// The levels of what's heard right now, low to high (0..1), from the last 2048 samples.
pub fn spectrum(samples: &[f32], rate: f64, bands: &mut [f32]) {
    const N: usize = 2048;
    if samples.len() < N {
        return bands.fill(0.0);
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
    let n = bands.len() as f64;
    let (lo, hi) = (40.0f64, 16000f64.min(rate / 2.0));
    for (b, band) in bands.iter_mut().enumerate() {
        let edge = |b: f64| (lo * (hi / lo).powf(b / n) * N as f64 / rate) as usize;
        let from = edge(b as f64).max(1);
        let to = edge(b as f64 + 1.0).max(from + 1).min(N / 2);
        let peak = (from..to).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).fold(0f32, f32::max) / N as f32;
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
        let fx = Fx { reverb: 1.0, room: 2, orbit: true, eq_on: true, eq: [12.0, 6.0, 0.0, 6.0, 12.0], level: true, level_target: -8.0, ..Default::default() };
        let mut song: Vec<f32> = tone(80.0, 4.0).iter().zip(tone(3000.0, 4.0)).map(|(a, b)| (a + b) * 1.2).collect();
        let mut chain = Chain::new(44100);
        song.chunks_mut(960).for_each(|b| chain.run(b, &fx, Some(-16.0)));
        let peak = song.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 1.0 && peak > 0.3, "peak {peak}");
    }

    #[test]
    fn equalizer_curve_matches_its_bands() {
        let r = |hz| eq_response(&[6.0, 0.0, 0.0, 0.0, 0.0], hz);
        assert!((r(20.0) - 6.0).abs() < 1.2 && r(3000.0).abs() < 0.2, "{} {}", r(20.0), r(3000.0));
        let r = |hz| eq_response(&[0.0, 0.0, 0.0, 0.0, 6.0], hz);
        assert!((r(20000.0) - 6.0).abs() < 1.5 && r(200.0).abs() < 0.2, "{} {}", r(20000.0), r(200.0));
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
