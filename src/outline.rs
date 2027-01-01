// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The outlines of tiles that flow into one another. Each is told by how far a point is from its edge (less than zero:
//! inside); from that the edge itself is walked. So one tile can grow out of two others, with round corners on the way.

use crate::gfx::{Rect, rect};

pub type Point = (f32, f32);

/// The space between two tiles.
pub const GAP: f32 = 8.0;

/// How far a point is from a rounded rectangle.
fn tile((x, y): Point, r: &Rect, radius: f32) -> f32 {
    let k = radius.min(r.w / 2.0).min(r.h / 2.0);
    let (mx, my) = r.mid();
    let (dx, dy) = ((x - mx).abs() - r.w / 2.0 + k, (y - my).abs() - r.h / 2.0 + k);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - k
}

/// Two as one, the corners between them filled with a quarter of a circle.
fn joined(a: f32, b: f32, k: f32) -> f32 {
    k.max(a.min(b)) - (k - a).max(0.0).hypot((k - b).max(0.0))
}

/// What's in both, its corners rounded.
fn common(a: f32, b: f32, k: f32) -> f32 {
    (-k).min(a.max(b)) + (k + a).max(0.0).hypot((k + b).max(0.0))
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The corner where the side panel and the player bar meet, with a tile growing out of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corner {
    /// The page: it makes room for the new tile.
    pub main: Rect,
    /// The side panel. When it's closed it's just outside the window, so the window's edge takes its place.
    pub side: Rect,
    pub bar: Rect,
    /// How large the new tile gets.
    pub size: (f32, f32),
    /// How much of it there is, 0..1.
    pub part: f32,
    /// How round the tiles' corners are.
    pub round: f32,
}

impl Corner {
    /// The new tile's room, as far as it's there.
    pub fn room(&self) -> Rect {
        let (w, h) = (self.size.0 * self.part, self.size.1 * self.part);
        rect(self.side.x - w, self.bar.y - h, w, h)
    }

    /// The new tile. It reaches under the two it comes out of. (At first it's kept away from them, so it comes in softly.)
    fn new_tile(&self, p: Point) -> f32 {
        let (r, under) = (self.room(), self.round + 2.0);
        tile(p, &rect(r.x, r.y, r.w + under, r.h + under), self.round) + (self.round + GAP) * (1.0 - smooth(0.0, 0.3, self.part))
    }

    /// The side panel, the bar and the new tile in one.
    fn around(&self, p: Point) -> f32 {
        // The wall at the window's edge goes on down past the bar.
        let shut = 1.0 - ((self.window() - self.side.x) / GAP).clamp(0.0, 1.0);
        let side = Rect { h: self.side.h + (self.bar.h + 80.0) * shut, ..self.side };
        let two = tile(p, &side, self.round).min(tile(p, &self.bar, self.round));
        // Wide corners around the new tile, and a small round end for the gap between the other two.
        let far = (self.side.x - p.0).max(self.bar.y - p.1);
        joined(two, self.new_tile(p), GAP / 2.0 + (self.round + GAP / 2.0) * smooth(GAP, 44.0, far))
    }

    fn window(&self) -> f32 {
        self.bar.right() + GAP
    }

    /// The page, without the new tile and the gap around it.
    fn page(&self, p: Point) -> f32 {
        common(tile(p, &self.main, self.round), GAP - self.new_tile(p), self.round)
    }

    /// Where to look: closely around every tile's sides, and hardly in between, where the edges are straight.
    fn grid(&self) -> (Vec<f32>, Vec<f32>) {
        let (r, m, s, b) = (self.room(), &self.main, &self.side, &self.bar);
        let top = m.y.min(s.y) - 12.0;
        (close_to(&[m.x, m.right(), s.x, s.right(), b.x, b.right(), r.x], -12.0, self.window() + 24.0), close_to(&[m.y, m.bottom(), s.y, s.bottom(), b.y, b.bottom(), r.y], top, b.bottom() + 24.0))
    }

    /// The edge of the three in one, each time this far inside of it.
    pub fn joined_edge<const N: usize>(&self, inside: [f32; N]) -> [Vec<Vec<Point>>; N] {
        walk(self.grid(), inside, |p| self.around(p))
    }

    pub fn page_edge<const N: usize>(&self, inside: [f32; N]) -> [Vec<Vec<Point>>; N] {
        walk(self.grid(), inside, |p| self.page(p))
    }
}

const STEP: f32 = 4.0;

/// Steps from one end to the other: small ones near `lines`, and one over each stretch without any.
fn close_to(lines: &[f32], from: f32, to: f32) -> Vec<f32> {
    let n = ((to - from) / STEP).ceil() as usize;
    (0..=n).filter(|i| {
        let near = |i: usize| lines.iter().any(|l| (from + i as f32 * STEP - l).abs() < 36.0);
        *i == 0 || *i == n || near(*i)
    }).map(|i| from + i as f32 * STEP).collect()
}

/// Walks along where `far` is zero, or that far inside: closed lines, as points.
fn walk<const N: usize>((xs, ys): (Vec<f32>, Vec<f32>), inside: [f32; N], far: impl Fn(Point) -> f32) -> [Vec<Vec<Point>>; N] {
    let (nx, ny) = (xs.len(), ys.len());
    let mut values = Vec::with_capacity(nx * ny);
    for (j, y) in ys.iter().enumerate() {
        for (i, x) in xs.iter().enumerate() {
            let v = far((*x, *y));
            // (The area's own edge is always outside, so every line closes.)
            values.push(if i == 0 || j == 0 || i + 1 == nx || j + 1 == ny { v.max(2.0) } else { v });
        }
    }
    inside.map(|by| lines(&xs, &ys, &values, by, |p| far(p) + by))
}

fn lines(xs: &[f32], ys: &[f32], values: &[f32], by: f32, far: impl Fn(Point) -> f32) -> Vec<Vec<Point>> {
    const NONE: u32 = u32::MAX;
    let nx = xs.len();
    // Where the edge crosses the grid's lines (two to each of its points: the one across and the one down from it), and
    // which crossing comes after which.
    let mut next = vec![NONE; values.len() * 2];
    let mut points = vec![(0.0, 0.0); values.len() * 2];
    for j in 0..ys.len() - 1 {
        for i in 0..nx - 1 {
            let at = j * nx + i;
            // The square's corners, and its sides: above, right, below, left.
            let corners = [at, at + 1, at + 1 + nx, at + nx];
            let v = corners.map(|c| values[c] + by);
            let inside = v.map(|v| v < 0.0);
            if inside == [true; 4] || inside == [false; 4] {
                continue;
            }
            let sides = [at * 2, (at + 1) * 2 + 1, (at + nx) * 2, at * 2 + 1];
            for (n, (a, b)) in [(0, 1), (1, 2), (3, 2), (0, 3)].into_iter().enumerate() {
                if inside[a] != inside[b] {
                    let t = v[a] / (v[a] - v[b]);
                    let place = |c: usize| (xs[corners[c] % nx], ys[corners[c] / nx]);
                    let (p, q) = (place(a), place(b));
                    points[sides[n]] = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                }
            }
            // Around the square: from where inside ends to where it began.
            for b in (0..4).filter(|n| !inside[*n] && inside[(n + 1) % 4]) {
                if let Some(e) = (1..4).map(|d| (b + d) % 4).find(|n| inside[*n] && !inside[(n + 1) % 4]) {
                    next[sides[e]] = sides[b] as u32;
                }
            }
        }
    }
    let mut all = vec![];
    for first in 0..next.len() {
        let (mut line, mut k) = (vec![], first);
        while next[k] != NONE {
            line.push(points[k]);
            k = std::mem::replace(&mut next[k], NONE) as usize;
        }
        if line.len() > 2 {
            all.push(finer(&line, &far));
        }
    }
    all
}

/// More points where it bends, fewer where it's straight.
fn finer(line: &[Point], far: &impl Fn(Point) -> f32) -> Vec<Point> {
    let onto = |mut p: Point| {
        for _ in 0..2 {
            let (v, e) = (far(p), 0.05);
            let (gx, gy) = ((far((p.0 + e, p.1)) - far((p.0 - e, p.1))) / (2.0 * e), (far((p.0, p.1 + e)) - far((p.0, p.1 - e))) / (2.0 * e));
            let g = gx * gx + gy * gy;
            if g < 0.1 || v.abs() > 1.0 {
                break;
            }
            p = (p.0 - v * gx / g, p.1 - v * gy / g);
        }
        p
    };
    let mut all = Vec::with_capacity(line.len() * 2);
    for (n, a) in line.iter().enumerate() {
        let b = line[(n + 1) % line.len()];
        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        if far(mid).abs() > 0.004 || far(*a).abs() > 0.004 {
            all.push(onto(*a));
            all.push(onto(mid));
        } else {
            all.push(*a);
        }
    }
    let mut out: Vec<Point> = vec![];
    for (n, p) in all.iter().enumerate() {
        let after = all[(n + 1) % all.len()];
        if let Some(before) = out.last() {
            let (dx, dy) = (after.0 - before.0, after.1 - before.1);
            let long = dx.hypot(dy);
            if long < 0.001 || ((p.0 - before.0) * dy - (p.1 - before.1) * dx).abs() / long < 0.006 {
                continue;
            }
        }
        out.push(*p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(part: f32, open: bool) -> Corner {
        let (w, h, right) = (1440.0, 900.0, if open { 368.0 } else { 0.0 });
        Corner { main: rect(80.0, 46.0, w - 88.0 - right, h - 142.0), side: rect(w - right, 46.0, 360.0, h - 142.0), bar: rect(8.0, h - 88.0, w - 16.0, 80.0), size: (336.0, 370.0), part, round: 16.0 }
    }

    fn size(l: &[Point]) -> f32 {
        l.iter().enumerate().map(|(n, a)| { let b = l[(n + 1) % l.len()]; a.0 * b.1 - b.0 * a.1 }).sum::<f32>().abs() / 2.0
    }

    #[test]
    fn at_first_every_tile_is_as_it_was() {
        let c = corner(0.0, true);
        let ([two], [page]) = (c.joined_edge([0.0]), c.page_edge([0.0]));
        assert_eq!((two.len(), page.len()), (2, 1));
        let plain = |r: Rect| r.w * r.h - (4.0 - std::f32::consts::PI) * 256.0;
        assert!((two.iter().map(|l| size(l)).sum::<f32>() - plain(c.side) - plain(c.bar)).abs() < 40.0);
        assert!((size(&page[0]) - plain(c.main)).abs() < 40.0);
    }

    #[test]
    fn then_they_are_one_and_the_gap_stays() {
        for open in [true, false] {
            let c = corner(1.0, open);
            let ([one], [page]) = (c.joined_edge([0.0]), c.page_edge([0.0]));
            assert_eq!((one.len(), page.len()), (1, 1), "open: {open}");
            // Everywhere along the page's edge by the new tile there's the gap, and no more.
            let r = c.room();
            let near = page[0].iter().filter(|p| p.0 > r.x - 20.0 && p.1 > r.y - 20.0 && p.0 < c.main.right() && p.1 < c.main.bottom());
            for p in near {
                assert!((c.around(*p) - GAP).abs() < 0.2, "{p:?}: {}", c.around(*p));
            }
        }
    }

    #[test]
    fn nothing_jumps_on_the_way() {
        for open in [true, false] {
            let mut last = None;
            for n in 0..=200 {
                let c = corner(n as f32 / 200.0, open);
                let ([one], [page]) = (c.joined_edge([0.0]), c.page_edge([0.0]));
                let s = (one.iter().map(|l| size(l)).sum::<f32>(), page.iter().map(|l| size(l)).sum::<f32>());
                if let Some((a, b)) = last {
                    assert!(s.0 - a > -1.0 && s.0 - a < 2200.0 && b - s.1 > -1.0 && b - s.1 < 2200.0, "open: {open}, step {n}: {} {}", s.0 - a, b - s.1);
                }
                last = Some(s);
            }
        }
    }

    /// Not a check: how long one picture's outlines take. `cargo test --release how_long -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn how_long() {
        let t = std::time::Instant::now();
        for n in 0..200 {
            let c = corner(n as f32 / 200.0, true);
            std::hint::black_box((c.joined_edge([1.0, 0.5]), c.page_edge([1.0, 0.5])));
        }
        println!("{:.2} ms", t.elapsed().as_secs_f64() * 5.0);
    }
}
