// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The cover turns in space, behind everything: one that's larger than the window, and two soft ones in front of it that go
//! ways of their own. All it takes is the tiny picture that's there for a background that stands still, and one more like it.

use crate::gfx::{Pixels, Rect};
use std::f64::consts::TAU;

/// How something flat is seen that hangs in space: where each point of it (0 to 1, from its top left) is in the window.
/// Three rows of three; the last one is how far away it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seen(pub [f32; 9]);

impl Seen {
    /// It hangs still, right there.
    pub fn flat(r: Rect) -> Seen {
        Seen([r.w, 0.0, r.x, 0.0, r.h, r.y, 0.0, 0.0, 1.0])
    }

    /// A square with this side: how far its middle is from the window's, and behind the glass, and how it's turned (up and
    /// down, sideways, and like a wheel). The eye is `far` away from the glass.
    fn turned(size: (f32, f32), far: f32, side: f32, (x, y, z): (f32, f32, f32), (pitch, yaw, roll): (f32, f32, f32)) -> Seen {
        let ((sp, cp), (sy, cy), (sr, cr)) = (pitch.sin_cos(), yaw.sin_cos(), roll.sin_cos());
        let across = [cy * cr, -cy * sr];
        let down = [cp * sr + sp * sy * cr, cp * cr - sp * sy * sr];
        let deep = [sp * sr - cp * sy * cr, sp * cr + cp * sy * sr].map(|v| v * side / far);
        let middle = 1.0 + z / far - (deep[0] + deep[1]) / 2.0;
        let row = |r: [f32; 2], at: f32, half: f32| [side * r[0] + half * deep[0], side * r[1] + half * deep[1], at - side * (r[0] + r[1]) / 2.0 + half * middle];
        let (a, b) = (row(across, x, size.0 / 2.0), row(down, y, size.1 / 2.0));
        Seen([a[0], a[1], a[2], b[0], b[1], b[2], deep[0], deep[1], middle])
    }

    pub fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let m = &self.0;
        let far = m[6] * x + m[7] * y + m[8];
        ((m[0] * x + m[1] * y + m[2]) / far, (m[3] * x + m[4] * y + m[5]) / far)
    }

    /// The other way round: which point of it is seen there in the window.
    pub fn back(&self) -> Seen {
        let [a, b, c, d, e, f, g, h, i] = self.0;
        Seen([e * i - f * h, c * h - b * i, b * f - c * e, f * g - d * i, a * i - c * g, c * d - a * f, d * h - e * g, b * g - a * h, a * e - b * d])
    }

    /// The box around all of it.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn reach(&self) -> Rect {
        let all = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| self.at(x, y));
        let (mut a, mut b) = (all[0], all[0]);
        for p in &all[1..] {
            (a, b) = ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)));
        }
        Rect { x: a.0, y: a.1, w: b.0 - a.0, h: b.1 - a.1 }
    }
}

/// What hangs behind a window this large at this moment (in seconds), from the back to the front: whether it's the soft
/// picture, how it's seen, and how much of it is there.
pub fn hung(size: (f32, f32), time: f64) -> [(bool, Seen, f32); 3] {
    let wide = size.0.hypot(size.1);
    let far = 1.5 * wide;
    // Once around in this many seconds. (No two of them go together, so it's never the same again.)
    let turn = |secs: f64, from: f64| ((time / secs + from).rem_euclid(1.0) * TAU) as f32;
    let sway = |secs: f64, from: f64| turn(secs, from).sin();
    [
        (false, Seen::turned(size, far, 1.85 * wide, (0.0, 0.0, 0.0), (0.44 * sway(22.0, 0.0), 0.50 * sway(28.0, 0.16), turn(80.0, 0.0))), 1.0),
        (true, Seen::turned(size, far, 1.15 * wide, (0.24 * size.0 * sway(31.0, 0.25), 0.22 * size.1 * sway(25.0, 0.0), 0.10 * far * sway(21.0, 0.0)), (0.75 * sway(17.5, 0.32), 0.72 * sway(14.5, 0.0), -turn(50.0, -0.32))), 0.88),
        (true, Seen::turned(size, far, 0.85 * wide, (-0.34 * size.0 * sway(27.0, 0.35), 0.28 * size.1 * sway(34.0, 0.25), -0.15 * far * sway(23.5, 0.0)), (0.70 * sway(16.0, 0.0), 0.80 * sway(19.0, 0.25), turn(41.0, 0.64))), 0.85),
    ]
}

/// The same tiny picture in stronger colors, and how bright it is on the whole (0 to 1). Where three of them lie on each
/// other, they'd be gray otherwise.
pub fn lively(p: &Pixels) -> (Pixels, f32) {
    let grey = |d: &[u8]| 0.114 * d[0] as f32 + 0.587 * d[1] as f32 + 0.299 * d[2] as f32;
    let data: Vec<u8> = p.data.chunks_exact(4).flat_map(|d| {
        let l = grey(d);
        let c = |v: u8| (l + (v as f32 - l) * 1.35).clamp(0.0, 255.0) as u8;
        [c(d[0]), c(d[1]), c(d[2]), d[3]]
    }).collect();
    let light = data.chunks_exact(4).map(grey).sum::<f32>() / (data.len() / 4).max(1) as f32 / 255.0;
    (Pixels { data, w: p.w, h: p.h }, light)
}

/// How much darker a cover this bright has to be, so white words can be read on it wherever it turns to.
pub fn veil(light: f32) -> f32 {
    (light - 0.26).clamp(0.0, 0.55)
}

/// The same tiny picture, much softer, and gone towards its edges: one that comes closer has no more to see on it than the
/// large one behind it, and no border.
pub fn soften(p: &Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let mut now: Vec<[f32; 3]> = p.data.chunks_exact(4).map(|d| [d[0] as f32, d[1] as f32, d[2] as f32]).collect();
    const FAR: isize = 3;
    for (long, across, step, next) in [(w, h, 1, w), (h, w, w, 1), (w, h, 1, w), (h, w, w, 1)] {
        let from = now.clone();
        for line in 0..across {
            for i in 0..long as isize {
                let mut sum = [0.0f32; 3];
                for d in -FAR..=FAR {
                    let c = from[line * next + (i + d).clamp(0, long as isize - 1) as usize * step];
                    (0..3).for_each(|k| sum[k] += c[k]);
                }
                now[line * next + i as usize * step] = sum.map(|v| v / (2 * FAR + 1) as f32);
            }
        }
    }
    let data = now.iter().enumerate().flat_map(|(i, c)| {
        let off = |v: usize, n: usize| (((v as f32 + 0.5) / n as f32 * 2.0 - 1.0).abs()).powi(4);
        let left = ((1.0 - (off(i % w, w) + off(i / w, h)).powf(0.25)) / 0.55).clamp(0.0, 1.0);
        let a = left * left * (3.0 - 2.0 * left);
        [c[0] * a, c[1] * a, c[2] * a, 255.0 * a].map(|v| v as u8)
    }).collect();
    Pixels { data, w: p.w, h: p.h }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32); 5] = [(980.0, 560.0), (1280.0, 800.0), (1920.0, 1080.0), (3440.0, 1440.0), (900.0, 1500.0)];

    #[test]
    fn the_large_one_always_fills_the_window() {
        for size in SIZES {
            for step in 0..20_000 {
                let (_, seen, _) = hung(size, step as f64 * 0.37)[0];
                let back = seen.back();
                for (x, y) in [(0.0, 0.0), (size.0, 0.0), (0.0, size.1), size] {
                    let (u, v) = back.at(x, y);
                    assert!((0.01..=0.99).contains(&u) && (0.01..=0.99).contains(&v), "{size:?} after {step}: {u} {v}");
                }
            }
        }
    }

    #[test]
    fn nothing_comes_close_to_the_eye() {
        for size in SIZES {
            for step in 0..20_000 {
                for (_, seen, _) in hung(size, step as f64 * 0.37) {
                    let m = seen.0;
                    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                        assert!(m[6] * x + m[7] * y + m[8] > 0.3);
                    }
                }
            }
        }
    }

    #[test]
    fn there_and_back() {
        for (_, seen, _) in hung((1280.0, 800.0), 1234.5) {
            for (x, y) in [(0.0, 0.0), (0.3, 0.8), (1.0, 1.0)] {
                let (a, b) = seen.at(x, y);
                let (u, v) = seen.back().at(a, b);
                assert!((u - x).abs() < 0.001 && (v - y).abs() < 0.001, "{u} {v}");
            }
        }
        assert_eq!(Seen::flat(crate::gfx::rect(10.0, 20.0, 30.0, 40.0)).at(0.5, 1.0), (25.0, 60.0));
    }

    /// It moves so that it can be seen, and never in jumps.
    #[test]
    fn it_goes_on_smoothly() {
        let size = (1280.0, 800.0);
        for (n, limit) in [(0, 210.0), (1, 340.0), (2, 340.0)] {
            for step in 0..6_000 {
                let t = step as f64 * 0.41;
                let at = |t: f64| hung(size, t)[n].1.at(0.5, 0.2);
                let ((x, y), (x2, y2)) = (at(t), at(t + 0.1));
                assert!((x2 - x).hypot(y2 - y) < limit * 0.1, "{n} after {t}: {}", (x2 - x).hypot(y2 - y) * 10.0);
            }
        }
    }

    /// As it's drawn in cinema: stronger colors, a little of the tint, darker where it's bright.
    #[test]
    fn white_words_can_be_read_on_any_cover() {
        let line = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        for c in [[255, 255, 255], [0, 230, 255], [255, 240, 200], [120, 200, 90], [250, 90, 200], [128, 128, 128]] {
            let (p, light) = lively(&Pixels { data: [c[0], c[1], c[2], 255].repeat(64 * 64), w: 64, h: 64 });
            // (What there is least of darkness anywhere: at the top left.)
            let left = (1.0 - veil(light)) * (1.0 - 0.8 * 0.08) * (1.0 - 0.35 * 0.2);
            let [b, g, r] = [0, 1, 2].map(|k| line(p.data[k] as f32 / 255.0 * left));
            let ratio = 1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05);
            assert!(ratio > 3.0, "{c:?}: {ratio}");
        }
        assert_eq!(veil(0.2), 0.0);
    }

    #[test]
    fn stronger_colors_stay_as_bright() {
        let (p, light) = lively(&Pixels { data: [200, 100, 60, 255].repeat(16), w: 4, h: 4 });
        assert!(p.data[0] > 200 && p.data[2] < 60 && p.data[3] == 255);
        assert!((light - (0.114 * 200.0 + 0.587 * 100.0 + 0.299 * 60.0) / 255.0).abs() < 0.01, "{light}");
        let grey = Pixels { data: [90, 90, 90, 255].repeat(16), w: 4, h: 4 };
        assert_eq!(lively(&grey).0.data, grey.data);
    }

    #[test]
    fn soft_ones_end_in_nothing() {
        let p = Pixels { data: [40, 90, 200, 255].repeat(64 * 64), w: 64, h: 64 };
        let s = soften(&p);
        let at = |x: usize, y: usize| &s.data[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        for i in 0..64 {
            for (x, y) in [(i, 0), (i, 63), (0, i), (63, i)] {
                assert_eq!(at(x, y), [0, 0, 0, 0]);
            }
        }
        let middle = at(32, 32);
        assert!(middle[3] >= 254 && middle[2].abs_diff(200) <= 1 && middle[0].abs_diff(40) <= 1, "{middle:?}");
        // (Its colors are multiplied by how much of it is there.)
        assert!(s.data.chunks_exact(4).all(|d| d[2] <= d[3] && (d[2] as f32 - 200.0 * d[3] as f32 / 255.0).abs() < 2.0));
    }
}
