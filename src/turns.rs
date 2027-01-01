// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Shuffle, repeat and refresh, which move along their own lines: shuffle's arrows fly off to the right and new ones come
//! in from the left, repeat's run around once, and refresh turns until what it's getting is there. At rest all of them are
//! exactly the icons they've always been.

use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::ui::{Id, Ui, ease_out, id};

type Point = (f32, f32);

fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

/// A little too far, and back.
fn springs(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * (2.9 * u - 1.9)
}

/// A line that can be walked: its points, and how far along each of them is.
struct Track {
    points: Vec<Point>,
    far: Vec<f32>,
}

impl Track {
    fn new(points: Vec<Point>) -> Track {
        let mut far = vec![0.0];
        for p in points.windows(2) {
            far.push(far[far.len() - 1] + (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1));
        }
        Track { points, far }
    }

    fn long(&self) -> f32 {
        self.far[self.far.len() - 1]
    }

    fn at(&self, s: f32) -> Point {
        let s = s.clamp(0.0, self.long());
        let i = self.far.partition_point(|f| *f < s).clamp(1, self.far.len() - 1);
        let (a, b) = (self.far[i - 1], self.far[i]);
        let t = if b > a { (s - a) / (b - a) } else { 0.0 };
        let (p, q) = (self.points[i - 1], self.points[i]);
        (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
    }

    /// From here to there. (Past its end it starts over, when `round`.)
    fn part(&self, from: f32, to: f32, round: bool) -> Vec<Point> {
        let n = (((to - from) / 0.55).ceil() as usize).clamp(1, 120);
        (0..=n).map(|i| {
            let s = from + (to - from) * i as f32 / n as f32;
            self.at(if round { s.rem_euclid(self.long()) } else { s })
        }).collect()
    }
}

fn curve(out: &mut Vec<Point>, a: Point, b: Point, to: Point) {
    let from = out[out.len() - 1];
    for i in 1..=12 {
        let (t, u) = (i as f32 / 12.0, 1.0 - i as f32 / 12.0);
        let f = |p: f32, q: f32, r: f32, s: f32| u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s;
        out.push((f(from.0, a.0, b.0, to.0), f(from.1, a.1, b.1, to.1)));
    }
}

/// A quarter of a circle, 4 wide, turning right.
fn corner(out: &mut Vec<Point>, center: Point, from: f32) {
    for i in 1..=8 {
        let a = (from + 90.0 * i as f32 / 8.0).to_radians();
        out.push((center.0 + 4.0 * a.sin(), center.1 - 4.0 * a.cos()));
    }
}

/// How an icon's box of 24 lies in `r`, and how thick its lines are.
struct Place {
    mid: Point,
    k: f32,
    pen: f32,
}

impl Place {
    fn of(r: Rect, size: f32, thick: f32) -> Place {
        let k = size * 1.25 / 24.0;
        let pen = (2.1 * k).max(1.45);
        Place { mid: r.mid(), k, pen: if thick > 1.0 { pen + (thick - 1.0) * 1.3 * k } else { pen * thick } }
    }

    fn at(&self, p: Point) -> Point {
        (self.mid.0 + (p.0 - 12.0) * self.k, self.mid.1 + (p.1 - 12.0) * self.k)
    }

    fn line(&self, ui: &Ui, points: &[Point], c: Color) {
        ui.g.polyline(&points.iter().map(|p| self.at(*p)).collect::<Vec<_>>(), self.pen, c, None);
    }

    /// An arrow's head at the end of a line, 2.5 to each side at `big` 1.
    fn head(&self, ui: &Ui, line: &[Point], big: f32, c: Color) {
        let tip = line[line.len() - 1];
        // (Where it comes from a little further back, or it would tremble in the bends.)
        let before = line.iter().rev().find(|p| (p.0 - tip.0).hypot(p.1 - tip.1) > 1.6).copied().unwrap_or(line[0]);
        let long = (tip.0 - before.0).hypot(tip.1 - before.1).max(0.001);
        let (dx, dy) = ((tip.0 - before.0) / long * 2.5 * big, (tip.1 - before.1) / long * 2.5 * big);
        self.line(ui, &[(tip.0 - dx + dy, tip.1 - dy - dx), tip, (tip.0 - dx - dy, tip.1 - dy + dx)], c);
    }
}

/// How far something is that starts whenever `what` changes, 0..1. The first time it's there already.
fn since(ui: &mut Ui, i: Id, what: u64, secs: f32) -> f32 {
    let new = ui.is_new(i ^ 0x51) || ui.sizes.get(&i).is_none();
    let was = ui.sizes.insert(i, what as f32);
    if !new && was != Some(what as f32) {
        ui.launch(i ^ 0x51, 0.0, 1.0, secs * 1000.0);
        // (Timed evenly: what's drawn bends the time itself.)
        ui.scrolls.entry(i).or_default().at = ui.now as f32;
        ui.scrolls.entry(i).or_default().rate = 1.0;
    }
    ui.glide(i ^ 0x51, 1.0, secs * 1000.0);
    match ui.scrolls.get(&i) {
        Some(s) if s.rate == 1.0 => {
            let t = ((ui.now as f32 - s.at) / secs).clamp(0.0, 1.0);
            ui.busy |= t < 1.0;
            t
        }
        _ => 1.0,
    }
}

// ---------------------------------------------------------------- shuffle

/// Smart shuffle's star. Its points are strong enough to be seen when it's this small.
const STAR: Icon = Icon { stroke: "", fill: "M12,0.6 C13.9,7.4 16.6,10.1 23.4,12 C16.6,13.9 13.9,16.6 12,23.4 C10.1,16.6 7.4,13.9 0.6,12 C7.4,10.1 10.1,7.4 12,0.6 Z", mirror: false, weight: 1.0 };

/// `on` is whether it's on, `smart` whether songs like these are mixed in.
pub fn shuffle(ui: &mut Ui, i: Id, r: Rect, look: (f32, f32), on: (bool, bool), c: Color) {
    whole(ui, r, c, |ui, c| shuffled(ui, i, r, look, on, c));
}

/// Lines that lie over each other are one: a see-through color would be stronger where they meet.
fn whole(ui: &mut Ui, r: Rect, c: Color, draw: impl FnOnce(&mut Ui, Color)) {
    if c.a >= 0.999 {
        return draw(ui, c);
    }
    ui.g.push_opacity(r.inset(-6.0), c.a);
    draw(ui, c.alpha(1.0));
    ui.g.pop_layer();
}

fn shuffled(ui: &mut Ui, i: Id, r: Rect, (size, thick): (f32, f32), (on, smart): (bool, bool), c: Color) {
    let t = since(ui, id((i, "shuffled")), u64::from(on) + u64::from(smart), 0.62);
    let star = ui.glide(id((i, "star")), if smart { 1.0 } else { 0.0 }, if smart { 520.0 } else { 200.0 });
    if t >= 1.0 && star <= 0.0 {
        return ui.morph_of(i, &icons::SHUFFLE, r, (size, thick), c);
    }
    let p = Place::of(r, size, thick);
    // From the top left down, and from the bottom left up, with a gap where they'd cross.
    let mut down = vec![(3.5, 7.0), (6.5, 7.0)];
    curve(&mut down, (9.0, 7.0), (10.2, 8.6), (12.0, 12.0));
    curve(&mut down, (13.8, 15.4), (15.0, 17.0), (17.5, 17.0));
    down.push((20.0, 17.0));
    let mut up = vec![(3.5, 17.0), (6.5, 17.0)];
    curve(&mut up, (8.2, 17.0), (9.3, 16.2), (10.4, 14.6));
    let gap = up.len();
    curve(&mut up, (11.8, 12.6), (12.4, 11.3), (13.6, 9.4));
    let over = up.len();
    curve(&mut up, (14.7, 7.8), (15.8, 7.0), (17.5, 7.0));
    up.push((20.0, 7.0));
    let (down, up) = (Track::new(down), Track::new(up));
    let hole = (up.far[gap - 1], up.far[over - 1]);
    // With the star in the top left corner, the line from there only starts behind the crossing, and the other one goes
    // through without a gap. (Both arrows stay.)
    let v = ease_out(star);
    let late = (down.long() * 0.5 + 2.1) * v;
    let hole = (hole.0 + (hole.1 - hole.0) * 0.5 * v, hole.1 - (hole.1 - hole.0) * 0.5 * v);
    let one = |ui: &Ui, track: &Track, hole: Option<(f32, f32)>, late: f32, from: f32, to: f32, o: f32| {
        let long = track.long();
        let (a, b) = ((from * long).max(late), to * long);
        let ink = c.fade(o);
        if b - a > 0.6 {
            match hole {
                Some((h0, h1)) if a < h1 && b > h0 => {
                    if a < h0 - 0.3 { p.line(ui, &track.part(a, h0.min(b), false), ink) }
                    if b > h1 + 0.3 { p.line(ui, &track.part(a.max(h1), b, false), ink) }
                }
                _ => p.line(ui, &track.part(a, b, false), ink),
            }
        }
        if b > late + 0.8 {
            p.head(ui, &track.part((b - 3.0).max(0.0), b, false), 1.0, ink);
        }
    };
    if t < 1.0 {
        // The ones that were there fly off along their lines...
        let away = soft(t / 0.52);
        if away < 1.0 {
            one(ui, &down, None, late, away, 1.0, 1.0 - away.powi(3));
            one(ui, &up, Some(hole), 0.0, away, 1.0, 1.0 - away.powi(3));
        }
        // ...and new ones follow, the lower one a moment later.
        for (track, hole, late, wait) in [(&up, Some(hole), 0.0, 0.30), (&down, None, late, 0.40)] {
            let come = ease_out((t - wait) / (1.0 - wait));
            if come > 0.0 {
                one(ui, track, hole, late, 0.0, come, (come * 4.0).min(1.0));
            }
        }
    } else {
        one(ui, &up, Some(hole), 0.0, 0.0, 1.0, 1.0);
        one(ui, &down, None, late, 0.0, 1.0, 1.0);
    }
    if star > 0.01 {
        // It pops up in the corner where the line began, turning into place.
        let v = springs(star).max(0.0);
        let (x, y) = p.at((7.4, 7.0));
        let side = 9.4 * p.k * v;
        if side > 0.4 {
            ui.g.push_move(turned(-100.0 * (1.0 - v), x, y));
            ui.g.icon(&STAR, rect(x - 12.0, y - 12.0, 24.0, 24.0), side / 1.25, c.fade(star.min(1.0)));
            ui.g.pop_move();
        }
    }
}

// ---------------------------------------------------------------- repeat

/// 0 off, 1 all, 2 only this one.
pub fn repeat(ui: &mut Ui, i: Id, r: Rect, look: (f32, f32), how: u8, c: Color) {
    whole(ui, r, c, |ui, c| repeated(ui, i, r, look, how, c));
}

fn repeated(ui: &mut Ui, i: Id, r: Rect, (size, thick): (f32, f32), how: u8, c: Color) {
    let t = since(ui, id((i, "round")), u64::from(how), 0.7);
    let one = ui.glide(id((i, "one")), if how == 2 { 1.0 } else { 0.0 }, if how == 2 { 460.0 } else { 220.0 });
    if t >= 1.0 && one <= 0.0 {
        return ui.morph_of(i, &icons::REPEAT, r, (size, thick), c);
    }
    let p = Place::of(r, size, thick);
    // All the way round: the first arrow, on to where the second one begins, that one, and back.
    let mut all = vec![(4.0, 12.0), (4.0, 10.0)];
    corner(&mut all, (8.0, 10.0), 270.0);
    all.push((19.0, 6.0));
    let head = all.len() - 1;
    all.extend([(19.7, 6.5), (20.0, 8.0), (20.0, 12.0)]);
    let half = all.len() - 1;
    all.push((20.0, 14.0));
    corner(&mut all, (16.0, 14.0), 90.0);
    all.extend([(5.0, 18.0), (4.3, 17.5), (4.0, 16.0), (4.0, 12.0)]);
    let track = Track::new(all);
    let (long, half) = (track.far[head], track.far[half]);
    // Off again they go back the way they came.
    let gone = if how == 0 { -1.0 } else { 1.0 } * (soft(t) - 1.0) * half;
    let stretch = (t * (1.0 - t) * 4.0).max(0.0) * 1.6;
    for n in 0..2 {
        let from = n as f32 * half + gone;
        let line = track.part(from + stretch, from + long, true);
        p.line(ui, &line, c);
        p.head(ui, &track.part(from + long - 3.0, from + long, true), 1.0, c);
    }
    if one > 0.01 {
        // The 1 is written, from its flag down.
        let digit = Track::new(vec![(11.0, 10.6), (12.4, 9.7), (12.4, 14.3)]);
        let to = digit.long() * soft(one);
        if to > 0.2 {
            p.line(ui, &digit.part(0.0, to, false), c.fade((one * 3.0).min(1.0)));
        }
    }
}

// ---------------------------------------------------------------- refresh

/// The arrow that's round. While something is fetched its head draws in and the line runs on by itself; when that's there it
/// comes to rest where it was, and the head grows back.
pub fn refresh(ui: &mut Ui, i: Id, r: Rect, size: f32, busy: bool, c: Color) {
    // Where its line starts at rest and how far it goes round, clockwise from the top, in degrees.
    const START: f32 = 105.6;
    const LONG: f32 = 299.0;
    let runs = ui.glide(id((i, "runs")), if busy { 1.0 } else { 0.0 }, if busy { 380.0 } else { 520.0 });
    let key = id((i, "turned"));
    let dt = ui.dt.min(0.05);
    let now = ui.now;
    let s = ui.scrolls.entry(key).or_default();
    if busy {
        s.max = (s.max + dt * 2600.0).min(430.0); // degrees a second
        s.at += s.max * dt;
        s.to = 0.0;
        ui.busy = true;
    } else if s.at != 0.0 {
        if s.to == 0.0 {
            // On to the next full turn, and at least a quarter of one: it never stops short.
            s.to = ((s.at + 90.0) / 360.0).ceil() * 360.0;
            (s.max, s.rate) = (s.at, now as f32);
        }
        let t = ((now as f32 - s.rate) / 0.62).clamp(0.0, 1.0);
        s.at = s.max + (s.to - s.max) * (1.0 - (1.0 - t).powi(2) * (1.0 + 0.6 * t));
        if t >= 1.0 {
            (s.at, s.to, s.max) = (0.0, 0.0, 0.0);
        }
        ui.busy = true;
    }
    let turn = ui.scrolls[&key].at;
    if runs <= 0.0 && turn == 0.0 {
        return ui.morph(i, &icons::ROUND, r, size, c);
    }
    let k = size * 1.25 / 24.0;
    let (x, y) = (r.mid().0, r.mid().1);
    let (radius, pen) = (7.1 * k, (2.8 * k).max(1.45));
    // Running it breathes: longer and shorter, never a full circle.
    let breath = 0.5 + 0.5 * (now as f32 * 4.1).sin();
    let long = LONG + (70.0 + 200.0 * breath - LONG) * runs;
    let from = START + turn + (LONG - long) * 0.5;
    ui.g.arc(x, y, radius, from, long, pen, c);
    let head = 1.0 - ease_out(runs * 1.5);
    if head > 0.02 {
        // The arrow's head, where it is in the icon, turned along and as big as is left of it.
        let shapes: Vec<Point> = [(20.8, 8.9), (19.3, 3.4), (14.2, 7.5)].iter().map(|p: &Point| {
            let (mx, my) = (18.1, 6.6);
            let (px, py) = (mx + (p.0 - mx) * head - 12.0, my + (p.1 - my) * head - 12.0);
            let (sin, cos) = (turn + (long - LONG) * 0.5).to_radians().sin_cos();
            (x + (px * cos - py * sin) * k, y + (px * sin + py * cos) * k)
        }).collect();
        ui.g.rounded_shapes(&[[shapes[0], shapes[1], shapes[2], shapes[0]]], 0.4 * k, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_is_walked_evenly() {
        let t = Track::new(vec![(0.0, 0.0), (3.0, 0.0), (3.0, 4.0)]);
        assert_eq!((t.long(), t.at(0.0), t.at(3.0), t.at(5.0), t.at(99.0)), (7.0, (0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (3.0, 4.0)));
        let p = t.part(1.0, 6.0, false);
        assert!(p[0] == (1.0, 0.0) && p[p.len() - 1] == (3.0, 3.0));
        // Round and round.
        let p = t.part(6.0, 8.0, true);
        assert!((p[p.len() - 1].0 - 1.0).abs() < 0.001);
    }

    #[test]
    fn a_quarter_ends_where_the_next_line_starts() {
        let mut all = vec![(4.0, 10.0)];
        corner(&mut all, (8.0, 10.0), 270.0);
        let end = all[all.len() - 1];
        assert!((end.0 - 8.0).abs() < 0.001 && (end.1 - 6.0).abs() < 0.001, "{end:?}");
    }
}
