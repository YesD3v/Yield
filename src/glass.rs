// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What Liquid Glass is made of. A pane bends what's behind it at its rim, like a thick piece of glass does: the background
//! is there again, moved inwards, more so the closer to the edge. Then come its own color, the frost on it, and the light
//! that runs along inside the rim.
//!
//! None of it needs a look at the screen, which is what makes glass expensive: the background is a blur, so a picture of it
//! that's 96 points wide (worked out here, whenever it changes) is all that's needed for every pane.

use crate::app::Settings;
use crate::gfx::*;
use crate::space::Seen;
use crate::ui::Ui;

/// How wide and high the small picture of the background is.
const SIZE: (usize, usize) = (96, 60);
/// How many steps the bending is made in, and the light.
const STEPS: usize = 6;

/// How it's set, each 0..1, and the corners' radius in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set {
    pub frost: f32,
    pub dark: f32,
    pub depth: f32,
    pub light: f32,
    pub round: f32,
}

impl Set {
    pub fn of(s: &Settings) -> Set {
        let part = |v: f64| (v / 100.0).clamp(0.0, 1.0) as f32;
        Set { frost: part(s.glass_frost), dark: part(s.glass_dark), depth: part(s.glass_depth), light: part(s.glass_light), round: s.glass_round.clamp(6.0, 28.0) as f32 }
    }
}

#[derive(Default)]
pub struct Glass {
    pub set: Option<Set>,
    /// The background as it is, and the same with its shapes gone, as wide as the window.
    behind: Option<[Image; 2]>,
    key: u64,
    size: (f32, f32),
}

/// One cover behind everything: its colors, how much of it is there, and its pictures: for each, which point of it is seen
/// where (`Seen::back`), and how much of it is there.
pub struct Layer<'a> {
    pub colors: [Color; 3],
    pub there: f32,
    pub hung: Vec<(&'a Pixels, Seen, f32)>,
    /// How much of its own colors lie over it, and how much darker it is because it's bright.
    pub tint: f32,
    pub veil: f32,
}

/// Everything the background is made of.
pub struct Ground<'a> {
    pub layers: Vec<Layer<'a>>,
    pub plain: Option<(Color, Color)>,
    pub bright: f32,
    /// How much of the shade that gets darker towards the bottom.
    pub shade: f32,
    pub light: bool,
}

impl Glass {
    /// Whether the picture that's here is of this background already.
    pub fn is(&self, key: u64) -> bool {
        self.key == key && self.behind.is_some()
    }

    /// Nothing is known about what's behind: panes are only as clear as their own colors.
    pub fn forget(&mut self) {
        (self.behind, self.key) = (None, 0);
    }

    pub fn learn(&mut self, g: &Gfx, key: u64, size: (f32, f32), ground: &Ground) {
        let sharp = small(size, ground);
        let soft = smear(&sharp);
        let up = |c: &[Color]| g.upload(&Pixels { data: c.iter().flat_map(|c| [c.b, c.g, c.r, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect(), w: SIZE.0 as u32, h: SIZE.1 as u32 });
        self.behind = up(&sharp).zip(up(&soft)).map(|(a, b)| [a, b]);
        (self.key, self.size) = (key, size);
    }
}

/// The same background as `screens::background` draws, point by point.
fn small((w, h): (f32, f32), g: &Ground) -> Vec<Color> {
    let along = |x: f32, y: f32| ((x * w + y * h) / (w * w + h * h)).clamp(0.0, 1.0);
    let three = |c: [Color; 3], t: f32| if t < 0.5 { c[0].mix(c[1], t * 2.0) } else { c[1].mix(c[2], t * 2.0 - 1.0) };
    let over = |under: Color, c: Color, a: f32| under.alpha(1.0).mix(c.alpha(1.0), a);
    let (white, black) = (Color::hex(0xFFFCFCFE), Color::rgb(0.0, 0.0, 0.0));
    let start = [0xFF26262C, 0xFF1C1C21, 0xFF141418].map(Color::hex);
    let mut out = Vec::with_capacity(SIZE.0 * SIZE.1);
    for row in 0..SIZE.1 {
        for column in 0..SIZE.0 {
            let (x, y) = ((column as f32 + 0.5) / SIZE.0 as f32 * w, (row as f32 + 0.5) / SIZE.1 as f32 * h);
            let mut c = three(start, along(x, y));
            if let Some((a, b)) = g.plain {
                c = a.alpha(1.0).mix(b.alpha(1.0), along(x, y));
                let d = 1.0 - g.bright;
                c = if g.light { over(c, white, 0.25 * (1.0 - d)) } else { over(c, black, 0.4 * d) };
                out.push(c);
                continue;
            }
            for l in &g.layers {
                for (picture, back, there) in &l.hung {
                    let (u, v) = back.at(x, y);
                    let p = at(picture, u, v);
                    // (What can be seen through has its colors multiplied by that already.)
                    let left = 1.0 - p.a * there;
                    c = Color::rgb(c.r * left + p.r * there, c.g * left + p.g * there, c.b * left + p.b * there);
                }
                c = over(c, three(l.colors, along(x, y)), l.tint * l.there);
                c = over(c, black, l.veil * l.there);
            }
            if g.light {
                c = over(c, white, (0.6 + (g.bright - 0.5) * 0.6).clamp(0.3, 0.9));
            } else {
                let d = ((1.0 - g.bright) * 2.0).clamp(0.0, 1.0) * g.shade;
                let v = y / h;
                c = over(c, black, d * if v < 0.5 { 0.08 + 0.2 * v } else { 0.18 + 0.48 * (v - 0.5) });
                if g.bright < 0.5 {
                    c = over(c, black, (0.5 - g.bright) * 1.3);
                }
            }
            out.push(c);
        }
    }
    out
}

/// A picture between its points, `u` and `v` 0..1.
fn at(p: &Pixels, u: f32, v: f32) -> Color {
    let (x, y) = ((u * p.w as f32 - 0.5).clamp(0.0, p.w as f32 - 1.0), (v * p.h as f32 - 0.5).clamp(0.0, p.h as f32 - 1.0));
    let (i, j) = (x as usize, y as usize);
    let px = |i: usize, j: usize| {
        let k = (j.min(p.h as usize - 1) * p.w as usize + i.min(p.w as usize - 1)) * 4;
        let d = &p.data[k..k + 4];
        Color::rgb(d[2] as f32 / 255.0, d[1] as f32 / 255.0, d[0] as f32 / 255.0).alpha(d[3] as f32 / 255.0)
    };
    let (fx, fy) = (x.fract(), y.fract());
    px(i, j).mix(px(i + 1, j), fx).mix(px(i, j + 1).mix(px(i + 1, j + 1), fx), fy)
}

/// As if it was seen through frost: only where it's light and dark in the large is left.
fn smear(from: &[Color]) -> Vec<Color> {
    let (w, h) = SIZE;
    let mut c = from.to_vec();
    for _ in 0..2 {
        for (long, across, step, next) in [(w, h, 1, w), (h, w, w, 1)] {
            let reach = 11isize;
            let src = c.clone();
            for line in 0..across {
                let get = |i: isize| src[line * next + i.clamp(0, long as isize - 1) as usize * step];
                let mut sum = (-reach..=reach).map(get).fold([0f32; 3], |s, c| [s[0] + c.r, s[1] + c.g, s[2] + c.b]);
                let n = (2 * reach + 1) as f32;
                for i in 0..long as isize {
                    c[line * next + i as usize * step] = Color::rgb(sum[0] / n, sum[1] / n, sum[2] / n);
                    let (new, old) = (get(i + reach + 1), get(i - reach));
                    sum = [sum[0] + new.r - old.r, sum[1] + new.g - old.g, sum[2] + new.b - old.b];
                }
            }
        }
    }
    c
}

/// What a pane looks like: a rounded box, or tiles that grew together.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Box(Rect, f32),
    Joined(Rect, &'a Outline),
}

const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

/// The background seen through a pane at this rectangle, moved `far` points inwards from every side.
fn bent(size: (f32, f32), r: Rect, far: f32) -> Rect {
    let (sx, sy) = (1.0 + 2.0 * far / r.w.max(1.0), 1.0 + 2.0 * far / r.h.max(1.0));
    let (cx, cy) = r.mid();
    rect(cx - cx * sx, cy - cy * sy, size.0 * sx, size.1 * sy)
}

/// A pane of glass, without the line at its edge (see `rim`). `body` is its color.
pub fn pane(ui: &mut Ui, shape: Shape, body: Color) {
    let Some(set) = ui.glass.set else { return };
    let light = ui.p.light;
    let r = match shape { Shape::Box(r, _) | Shape::Joined(r, _) => r };
    let rim = (3.0 + 15.0 * set.depth).min(r.w.min(r.h) / 3.0);
    let behind = ui.glass.behind.as_ref().map(|b| (b[0].clone(), b[1].clone(), ui.glass.size));
    let g = &mut ui.g;
    if let Shape::Box(r, radius) = shape {
        // It lies a little above what's under it.
        for (out, a) in [(2.5, 0.05), (1.5, 0.08), (0.5, 0.13)] {
            g.edge(r.inset(-out), radius + out, 1.2, Color::rgb(0.0, 0.0, 0.0).alpha(a * if light { 0.35 } else { 1.0 }));
        }
    }
    if let Shape::Joined(r, o) = shape {
        g.push_outline(r, o);
    }
    let dim = body.a * set.dark * 2.0;
    let frost = set.frost;
    if let Some((sharp, soft, size)) = behind {
        // From the edge inwards: each step lies on the one before, and is bent less.
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let far = 58.0 * set.depth * (1.0 - t).powi(2);
            let (m, o) = (bent(size, r, far), 1.0);
            match shape {
                Shape::Box(r, radius) => {
                    let d = rim * t;
                    let (r, radius) = (r.inset(d), (radius - d).max(2.0));
                    g.image_at(&sharp, r, radius, m, o);
                    if frost > 0.0 {
                        g.image_at(&soft, r, radius, m, frost);
                    }
                }
                // (Here it's the other way round: first all of it, then lines along the edge that get thinner.)
                Shape::Joined(r, line) => {
                    if i == 0 {
                        g.image_at(&sharp, r, 0.0, bent(size, r, 0.0), 1.0);
                        g.image_at(&soft, r, 0.0, bent(size, r, 0.0), frost);
                    } else {
                        let far = 58.0 * set.depth * t.powi(2);
                        g.image_along(&sharp, line, 2.0 * rim * (1.0 - t) + 1.0, bent(size, r, far), 1.0);
                    }
                }
            }
        }
    }
    let veil = if light { 0.10 + 0.42 * frost } else { 0.015 + 0.10 * frost };
    let fades = [(0.0, WHITE.alpha(veil * 1.25)), (0.5, WHITE.alpha(veil * 0.85)), (1.0, WHITE.alpha(veil))];
    // The light inside the rim: strongest at the bottom, where it leaves the glass, and at the top, where it comes in.
    let glow = set.light * if light { 0.5 } else { 0.21 };
    let lit = |a: f32| [(0.0, WHITE.alpha(a * 0.62)), (0.22, WHITE.alpha(a * 0.2)), (0.72, WHITE.alpha(a * 0.24)), (1.0, WHITE.alpha(a))];
    match shape {
        Shape::Box(r, radius) => {
            g.fill(r, radius, body.alpha(dim.min(1.0)));
            g.fill_fade(r, radius, (0.0, r.y), (0.0, r.bottom()), &fades);
            for i in 0..STEPS {
                let d = 1.2 + i as f32 * rim / STEPS as f32 * 0.8;
                g.edge_fade_of(r.inset(d), (radius - d).max(2.0), rim / STEPS as f32 * 0.8 + 0.6, &lit(glow * (1.0 - i as f32 / STEPS as f32).powi(2)));
            }
        }
        Shape::Joined(r, o) => {
            g.fill(r, 0.0, body.alpha(dim.min(1.0)));
            g.fill_fade(r, 0.0, (0.0, r.y), (0.0, r.bottom()), &fades);
            for i in (0..STEPS).rev() {
                let d = 1.2 + i as f32 * rim / STEPS as f32 * 0.8;
                g.edge_outline_of(o, r.y, r.bottom(), d * 2.0 + 1.2, &lit(glow * 0.62 * (1.0 - i as f32 / STEPS as f32).powi(2)));
            }
            g.pop_layer();
        }
    }
}

/// The line at its edge. It's drawn last: what moves in the pane goes under it.
pub fn rim(ui: &mut Ui, shape: Shape) {
    let Some(set) = ui.glass.set else { return };
    let light = ui.p.light;
    match shape {
        Shape::Box(r, radius) => line(&mut ui.g, r, radius, set.light, light),
        Shape::Joined(r, o) => ui.g.edge_outline(o, r.y, r.bottom(), &rim_light(set.light, light)),
    }
}

fn rim_light(much: f32, light: bool) -> [(f32, Color); 4] {
    let a = |v: f32| WHITE.alpha(((0.25 + 1.5 * much) * v * if light { 2.2 } else { 1.0 }).min(1.0));
    [(0.0, a(0.34)), (0.3, a(0.12)), (0.7, a(0.10)), (1.0, a(0.40))]
}

/// The thin line at the very edge, lit from the top left; it leaves the glass at the bottom right.
fn line(g: &mut Gfx, r: Rect, radius: f32, much: f32, light: bool) {
    // (Along the diagonal of a square, so long panes are lit like short ones.)
    let k = r.w.min(r.h * 2.6);
    g.edge_across(r, radius, 1.0, (r.x + (r.w - k) * 0.5, r.y), (r.x + (r.w + k) * 0.5, r.bottom()), &rim_light(much, light));
}

/// Something small out of glass on a pane: only its light. `v` is how much of it is there.
pub fn bead(ui: &mut Ui, r: Rect, radius: f32, v: f32) {
    let Some(set) = ui.glass.set else { return };
    let light = ui.p.light;
    let much = set.light * v;
    let a = |k: f32| WHITE.alpha((k * much * if light { 1.8 } else { 1.0 }).min(1.0));
    for (d, k) in [(1.4, 0.16), (2.6, 0.08), (3.8, 0.035)] {
        ui.g.edge_fade_of(r.inset(d), (radius - d).max(1.0), 1.4, &[(0.0, a(k * 0.5)), (0.5, a(k * 0.15)), (1.0, a(k))]);
    }
    let edge: Vec<_> = rim_light(set.light, light).iter().map(|(at, c)| (*at, c.fade(v))).collect();
    ui.g.edge_across(r, radius, 1.0, (r.x, r.y), (r.right(), r.bottom()), &edge);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_moves_in_the_middle_and_the_edge_looks_inwards() {
        let (size, r) = ((1000.0, 600.0), rect(100.0, 50.0, 400.0, 300.0));
        // Where a point of the window is taken from.
        let from = |far: f32, x: f32, y: f32| {
            let m = bent(size, r, far);
            ((x - m.x) / m.w * size.0, (y - m.y) / m.h * size.1)
        };
        for far in [0.0, 20.0, 58.0] {
            let (x, y) = from(far, 300.0, 200.0);
            assert!((x - 300.0).abs() < 0.01 && (y - 200.0).abs() < 0.01);
        }
        assert_eq!(from(0.0, 100.0, 50.0), (100.0, 50.0));
        let (x, y) = from(40.0, 100.0, 50.0);
        assert!(x > 125.0 && x < 145.0 && y > 75.0 && y < 95.0, "{x} {y}");
    }

    #[test]
    fn frost_only_takes_the_shapes_away() {
        let n = SIZE.0 * SIZE.1;
        let plain = vec![Color::rgb(0.2, 0.4, 0.6); n];
        assert!(smear(&plain).iter().all(|c| (c.r - 0.2).abs() < 0.001 && (c.b - 0.6).abs() < 0.001));
        let half: Vec<Color> = (0..n).map(|i| if i % SIZE.0 < SIZE.0 / 2 { Color::rgb(0.0, 0.0, 0.0) } else { Color::rgb(1.0, 1.0, 1.0) }).collect();
        let s = smear(&half);
        assert!(s[0].r < 0.02 && s[SIZE.0 - 1].r > 0.98 && (s[SIZE.0 / 2].r - 0.5).abs() < 0.05);
        assert!(s.windows(2).all(|w| (w[0].r - w[1].r).abs() < 0.06 || w[0].r > 0.9));
    }
}
