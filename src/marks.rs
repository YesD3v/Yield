// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What shows something going on: the mark songs and updates download with, and the notice at the top of the window.

use crate::gfx::*;
use crate::ui::{Id, Ui, id};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Going {
    No,
    Yes,
    Paused,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

/// The download mark. At rest an arrow onto a line; while songs come in, the line opens into a dotted circle that turns
/// round the arrow. Paused, the circle rolls to a stop and dims. An update's also shows how far along it is (`part`), in
/// how many of the dots are lit, and ends with the dots running together round a check mark.
#[allow(clippy::too_many_arguments)]
pub fn download(ui: &mut Ui, i: Id, (x, y): (f32, f32), side: f32, dots: usize, going: Going, part: Option<f32>, done: bool, c: Color) {
    const TURN: f32 = 3.2; // seconds
    let ring = ui.glide(id((i, "ring")), if done || going != Going::No { 1.0 } else { 0.0 }, 320.0);
    let glow = ui.glide(id((i, "glow")), if going == Going::Paused { 0.55 } else { 1.0 }, 320.0);
    let check = ui.glide(id((i, "check")), if done { 1.0 } else { 0.0 }, if done { 700.0 } else { 200.0 });
    let lit = ui.glide(id((i, "lit")), part.unwrap_or(1.0).clamp(0.0, 1.0), 300.0);
    let speed = ui.glide(id((i, "speed")), if going == Going::Yes && !done { 1.0 } else { 0.0 }, if going == Going::Yes { 1.0 } else { 640.0 });
    let dt = ui.dt;
    let s = ui.scrolls.entry(id((i, "turn"))).or_default();
    if speed > 0.001 {
        s.at = (s.at + dt / TURN * speed).fract();
        ui.busy = true;
    }
    let turn = ui.scrolls[&id((i, "turn"))].at;

    // Drawn for 26 px; larger ones are the same picture with slimmer lines.
    let s = side / 26.0;
    let slim = if s > 1.0 { s.powf(-0.3) } else { 1.0 };
    let k = 20.0 / 24.0 * s; // the arrow is drawn in a 24 x 24 box
    // Inside the circle the arrow is smaller, and sits in the middle.
    let size = k * (1.0 - 0.2 * ring);
    if check < 0.45 {
        let ink = c.fade(1.0 - check / 0.45);
        let at = |ax: f32, ay: f32| (x + (ax - 12.0) * size, y + (ay - (12.0 - 2.5 * ring)) * size);
        let w = 2.1 / (1.0 - 0.1 * ring) * slim * size;
        ui.g.line(at(12.0, 3.5), at(12.0, 15.0), w, ink);
        ui.g.line(at(7.0, 10.5), at(12.0, 15.5), w, ink);
        ui.g.line(at(12.0, 15.5), at(17.0, 10.5), w, ink);
    }
    if check > 0.3 {
        let at = |ax: f32, ay: f32| (x + (ax - 12.0) * size, y + (ay - 12.0) * size);
        write(ui, [at(7.2, 12.4), at(10.5, 15.7), at(16.8, 8.9)], (check - 0.3) / 0.7, 2.4 * size * slim, c);
    }
    if ring < 0.999 {
        // The line under it, drawing in to its middle.
        let half = 7.5 * k * (1.0 - ring);
        ui.g.line((x - half, y + 8.0 * k), (x + half, y + 8.0 * k), 2.1 * k * slim, c.fade(1.0 - ring));
    }
    if ring <= 0.001 {
        return;
    }
    let radius = (side / 2.0 - 1.3 * s) * (0.7 + 0.3 * ring);
    let shown = ring * glow * (1.0 - check);
    let n = dots as f32;
    let dot = 1.15 * s * (12.0 / n).sqrt();
    if shown > 0.01 {
        for d in 0..dots {
            let at = (turn + d as f32 / n).fract(); // from the top, in turns
            // The circle turns, but what's lit of it stays put: each dot lights up past the top, and fades where it ends.
            let on = if part.is_none() { 1.0 } else { (lit * (n + 1.0) - at * n).clamp(0.0, 1.0).min((at * n).max((lit - 1.0) * n + 1.0).clamp(0.0, 1.0)) };
            let a = at * std::f32::consts::TAU;
            ui.g.circle(x + radius * a.sin(), y - radius * a.cos(), dot * (0.7 + 0.3 * on), c.fade(shown * (0.26 + 0.74 * on)));
        }
    }
    if check > 0.01 {
        ui.g.arc(x, y, radius, 0.0, 360.0, 1.9 * k * slim, c.fade(check * ring));
    }
}

/// A check mark as it's written: the short stroke, then the long one.
fn write(ui: &mut Ui, [a, b, e]: [(f32, f32); 3], written: f32, width: f32, c: Color) {
    let long = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let first = long(a, b) / (long(a, b) + long(b, e));
    let to = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    ui.g.line(a, to(a, b, (written / first).min(1.0)), width, c);
    if written > first {
        ui.g.line(b, to(b, e, ((written - first) / (1.0 - first)).min(1.0)), width, c);
    }
}

/// A check mark that writes itself, `t` 0..1.
pub fn check(g: &mut Gfx, r: Rect, size: f32, t: f32, c: Color) {
    let k = size * 1.25 / 24.0;
    let (x, y) = r.mid();
    let at = |ax: f32, ay: f32| (x + (ax - 12.0) * k, y + (ay - 12.0) * k);
    let t = ease(t);
    if t > 0.001 {
        stroke(g, &[at(5.0, 12.5), at(10.0, 17.5), at(19.5, 7.0)], t, (2.1 * k).max(1.45), c);
    }
}

/// A cross, one line after the other.
pub fn cross(g: &mut Gfx, r: Rect, size: f32, t: f32, c: Color) {
    let k = size * 1.25 / 24.0;
    let (x, y) = r.mid();
    let at = |ax: f32, ay: f32| (x + (ax - 12.0) * k, y + (ay - 12.0) * k);
    for (line, t) in [([at(6.5, 6.5), at(17.5, 17.5)], t / 0.6), ([at(17.5, 6.5), at(6.5, 17.5)], (t - 0.4) / 0.6)] {
        let t = ease(t);
        if t > 0.001 {
            stroke(g, &line, t, (2.1 * k).max(1.45), c);
        }
    }
}

/// The first part of a line through these points, `t` 0..1 of it.
fn stroke(g: &mut Gfx, points: &[(f32, f32)], t: f32, width: f32, c: Color) {
    let long = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let mut left = t.clamp(0.0, 1.0) * points.windows(2).map(|p| long(p[0], p[1])).sum::<f32>();
    let mut line = vec![points[0]];
    for p in points.windows(2) {
        let l = long(p[0], p[1]);
        let part = (left / l).min(1.0);
        line.push((p[0].0 + (p[1].0 - p[0].0) * part, p[0].1 + (p[1].1 - p[0].1) * part));
        left -= l;
        if left <= 0.0 {
            break;
        }
    }
    g.polyline(&line, width, c, None);
}

/// The speaker: its waves spread out one by one as it gets louder, and when it's muted they give way to a cross.
/// `loud`: 0 muted, 1 quiet, 2 loud.
pub fn speaker(ui: &mut Ui, i: Id, r: Rect, size: f32, loud: u8, c: Color) {
    let near = ui.glide(id((i, "near")), if loud >= 1 { 1.0 } else { 0.0 }, 300.0);
    let far = ui.glide(id((i, "far")), if loud >= 2 { 1.0 } else { 0.0 }, 340.0);
    let none = ui.glide(id((i, "none")), if loud == 0 { 1.0 } else { 0.0 }, 360.0);
    const BODY: crate::icons::Icon = crate::icons::Icon { stroke: "", ..crate::icons::VOLUME };
    ui.g.icon(&BODY, r, size, c);
    let k = size * 1.25 / 24.0;
    let (x, y) = r.mid();
    let at = |ax: f32, ay: f32| (x + (ax - 12.0) * k, y + (ay - 12.0) * k);
    let pen = (2.1 * k).max(1.45);
    for (cx, radius, v) in [(13.85, 4.0, near), (14.17, 7.6, far)] {
        if v > 0.01 {
            // It opens from its middle, moving out from the speaker.
            let from = at(cx - 3.0 * (1.0 - v), 12.0);
            let points: Vec<(f32, f32)> = (0..=14).map(|n| {
                let a = (48.6 * v * (n as f32 / 7.0 - 1.0)).to_radians();
                (from.0 + radius * k * a.cos(), from.1 + radius * k * a.sin())
            }).collect();
            ui.g.polyline(&points, pen, c.fade(v.min(1.0)), None);
        }
    }
    for (a, b, t) in [((16.2, 9.4), (21.0, 14.2), none / 0.6), ((21.0, 9.4), (16.2, 14.2), (none - 0.4) / 0.6)] {
        if t > 0.01 {
            stroke(&mut ui.g, &[at(a.0, a.1), at(b.0, b.1)], t, pen, c);
        }
    }
}

/// Play and pause as one shape: the triangle is two halves that straighten into the two bars (`t` from 0 to 1), and back.
pub fn play_pause(ui: &mut Ui, (x, y): (f32, f32), size: f32, t: f32, c: Color) {
    // Both halves in a 24 x 24 box, a little inside their outline.
    const PLAY: [[(f32, f32); 4]; 2] = [[(9.0, 5.6), (13.4, 8.45), (13.4, 14.95), (9.0, 17.8)], [(13.4, 8.45), (18.5, 11.7), (18.5, 11.7), (13.4, 14.95)]];
    const PAUSE: [[(f32, f32); 4]; 2] = [[(5.75, 5.5), (9.25, 5.5), (9.25, 18.5), (5.75, 18.5)], [(14.75, 5.5), (18.25, 5.5), (18.25, 18.5), (14.75, 18.5)]];
    let k = (size * 1.25).round() / 24.0;
    let mut at = PLAY;
    for (half, to) in at.iter_mut().zip(PAUSE) {
        for (p, q) in half.iter_mut().zip(to) {
            *p = (x + (p.0 + (q.0 - p.0) * t - 12.0) * k, y + (p.1 + (q.1 - p.1) * t - 12.0) * k);
        }
    }
    ui.g.rounded_shapes(&at, 3.0 * k, c);
}

// ---------------------------------------------------------------- the notice

/// What the pill at the top of the window says.
#[derive(Clone, PartialEq, Default)]
pub struct Said {
    pub text: String,
    pub sign: Sign,
    pub part: Option<f32>,
    pub number: u64,
}

/// The pill, top middle. It swipes down with a turning circle while a job runs; when the job is done the circle becomes a
/// check mark, and the pill swipes back up. It stays where it is while what it says changes.
#[derive(Default)]
pub struct Pill {
    now: Said,
    old: String,
    up: bool,
    /// When it last set off, and from where; when the words changed; and when it began to fit them, from how wide.
    moved: (f64, f32),
    changed: f64,
    fits: (f64, f32, f32),
    color: Option<Color>,
    mark: Task,
}

impl Pill {
    /// Whether there's anything to see.
    pub fn shown(&self, now: f64) -> bool {
        self.up || now - self.moved.0 < 0.34 && self.moved.0 > 0.0
    }

    fn y(&self, now: f64) -> f32 {
        let gone = (now - self.moved.0) as f32;
        if self.up {
            // It goes a little too far, and comes back.
            let u = 1.0 - (gone / 0.46).clamp(0.0, 1.0);
            let t = 1.0 - (u.powi(3) - u * 0.35 * (u * std::f32::consts::PI).sin());
            self.moved.1 * (1.0 - t)
        } else {
            self.moved.1 + (-64.0 - self.moved.1) * (gone / 0.34).clamp(0.0, 1.0).powi(3)
        }
    }

    fn width(&self, now: f64, wide: f32) -> f32 {
        let (since, from, long) = self.fits;
        from + (wide - from) * ease((now - since) as f32 / long.max(0.001))
    }

    /// Draws it. `color` is what it should be now: the background's own. Returns where it is.
    pub fn draw(&mut self, ui: &mut Ui, said: Option<Said>, color: Color) -> Option<Rect> {
        let font = Font::new(13.5, 600);
        let now = ui.now;
        match said {
            Some(new) if !self.up => {
                let from = if self.shown(now) { self.y(now) } else { -64.0 };
                (self.up, self.moved, self.color) = (true, (now, from), Some(color));
                (self.old, self.changed, self.fits) = (String::new(), 0.0, (0.0, 0.0, 0.0));
                self.now = new;
            }
            Some(new) => {
                if new.text != self.now.text {
                    // Numbers ticking up in the same job ("12 of 80") just change; other words cross over.
                    let ticking = new.number == self.now.number && new.sign == Sign::Busy && self.now.sign == Sign::Busy && new.part.is_some() && self.now.part.is_some();
                    let wide = ui.g.measure(&self.now.text, &font, 0.0).0.min(560.0);
                    self.fits = (now, self.width(now, wide), if ticking { 0.12 } else { 0.26 });
                    if !ticking {
                        (self.old, self.changed) = (self.now.text.clone(), now);
                    }
                }
                self.now = new;
            }
            None if self.up => {
                self.moved = (now, self.y(now));
                self.up = false;
            }
            None => {}
        }
        if !self.shown(now) {
            self.color = None;
            return None;
        }
        let gone = (now - self.moved.0) as f32;
        let seen = if self.up { (gone / 0.16).min(1.0) } else { 1.0 - ((gone - 0.15) / 0.19).clamp(0.0, 1.0) };
        let wide = ui.g.measure(&self.now.text, &font, 0.0).0.min(560.0);
        let w = self.width(now, wide);
        ui.busy |= gone < 0.48 || now - self.changed < 0.32 || now - self.fits.0 < self.fits.2 as f64;
        let back = self.color.unwrap_or(color).mix(color, 1.0 - (-ui.dt * 14.0).exp());
        let left = (back.r - color.r).abs() + (back.g - color.g).abs() + (back.b - color.b).abs();
        self.color = Some(if left < 0.004 { color } else { ui.busy = true; back });
        let b = rect((ui.w - w - 57.0) / 2.0, 9.0 + self.y(now), w + 57.0, 38.0);
        ui.g.shadow(b, 19.0, 22.0, 4.0, 0.4 * seen);
        ui.g.fill(b, 19.0, self.color.unwrap_or(color).fade(seen));
        ui.g.edge(b, 19.0, 1.0, Color::hex(0x24FFFFFF).fade(seen));
        let white = Color::rgb(1.0, 1.0, 1.0);
        self.mark.draw(ui, (b.x + 22.0, b.mid().1), self.now.sign, self.now.part, self.now.number, white.fade(seen));
        let words = rect(b.x + 41.0, b.y, w + 1.0, b.h);
        ui.clip(rect(b.x, b.y, b.w - 10.0, b.h));
        let since = (now - self.changed) as f32;
        let before = 1.0 - (since / 0.14).clamp(0.0, 1.0);
        if before > 0.01 && !self.old.is_empty() {
            let old = ui.g.measure(&self.old, &font, 0.0).0;
            ui.g.text_mid(&self.old, rect(words.x, words.y, old + 1.0, words.h), &font, white.fade(seen * before));
        }
        let (come, rise) = (crate::ui::ease_out((since - 0.07) / 0.24), crate::ui::ease_out((since - 0.05) / 0.26));
        let room = rect(words.x, words.y + 9.0 * (1.0 - rise), wide + 1.0, words.h);
        ui.g.text_mid(&self.now.text, room, &font, white.fade(seen * come));
        ui.unclip();
        self.up.then_some(b)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sign {
    #[default]
    Busy,
    Done,
    Error,
    Info,
}

/// The sign at the left of a notice. While a job runs it's a circle: turning, or filling up when it's known how far along
/// it is. When the job is done the circle closes and its line runs on into a check mark.
#[derive(Default)]
struct Task {
    sign: Sign,
    number: u64,
    since: f64,
    seen: f64,
    /// Where the line starts and how long it is, in turns; and how both were when the sign last changed.
    turn: f32,
    length: f32,
    from: (f32, f32),
    circling: bool,
}

impl Task {
    /// 18 wide, around `x` and `y`.
    fn draw(&mut self, ui: &mut Ui, (x, y): (f32, f32), sign: Sign, part: Option<f32>, number: u64, c: Color) {
        const THICK: f32 = 2.2;
        let r = 9.0 - THICK / 2.0;
        let now = ui.now;
        let fresh = now - self.seen > 0.3;
        self.seen = now;
        if fresh || sign != self.sign || number != self.number {
            // (What a job ends in comes right after it: the same circle goes on.)
            self.circling = !fresh && self.sign == Sign::Busy;
            if !self.circling {
                (self.turn, self.length) = (if sign == Sign::Done { 0.75 } else { 0.0 }, if sign == Sign::Busy { part.map_or(0.28, |p| p.clamp(0.03, 1.0)) } else { 0.0 });
            }
            (self.sign, self.number, self.since, self.from) = (sign, number, now, (self.turn.fract(), self.length));
        }
        let gone = (now - self.since) as f32;
        let mut written = 0.0;
        let mut mark = 0.0;
        match sign {
            Sign::Busy => {
                let to = part.map_or(0.28, |p| p.clamp(0.03, 1.0));
                let by = 1.0 - (-ui.dt * 12.0).exp();
                self.length += (to - self.length) * by;
                if (to - self.length).abs() < 0.002 { self.length = to } else { ui.busy = true }
                if part.is_none() {
                    self.turn = (self.turn + ui.dt / 0.95).fract();
                    ui.busy = true;
                } else if self.turn > 0.0 {
                    // From wherever the line is to the top, filling up from there.
                    self.turn += (1.0 - self.turn) * by;
                    if self.turn > 0.997 { self.turn = 0.0 }
                    ui.busy = true;
                }
            }
            Sign::Done => {
                // The line ends at the left of the circle, where the check mark begins.
                let to = if self.from.0 > 0.75 { 1.75 } else { 0.75 };
                let t = if self.circling { ease(gone / 0.36) } else { 1.0 };
                self.turn = self.from.0 + (to - self.from.0) * t;
                self.length = self.from.1 + (1.0 - self.from.1) * ease(gone / 0.36);
                written = ease((gone - 0.33) / 0.44);
                ui.busy |= gone < 0.8;
            }
            Sign::Error | Sign::Info => {
                self.turn = 0.0;
                self.length = self.from.1 + (1.0 - self.from.1) * ease(gone / 0.32);
                mark = ease((gone - 0.14) / 0.26);
                ui.busy |= gone < 0.42;
            }
        }
        if sign == Sign::Busy || sign == Sign::Done && written < 1.0 {
            ui.g.arc(x, y, r, 0.0, 360.0, THICK, c.fade(0.22 * (1.0 - written)));
        }
        // The circle is used up from its start as the check mark is written from its end.
        let (from, to) = (self.turn + self.length * written, self.turn + self.length);
        if written < 0.999 && to - from > 0.004 {
            ui.g.arc(x, y, r, from * 360.0, (to - from) * 360.0, THICK, c);
        }
        if written > 0.001 {
            let at = |ax: f32, ay: f32| (x - 9.0 + ax, y - 9.0 + ay);
            write(ui, [at(2.6, 9.6), at(7.0, 14.0), at(15.6, 4.6)], written, THICK, c);
        }
        if mark > 0.01 {
            // "!" for errors; upside down it's the "i" of information.
            let up = if sign == Sign::Error { 1.0 } else { -1.0 };
            ui.g.line((x, y - 3.6 * up), (x, y - 3.6 * up + 4.2 * up * mark), THICK, c.fade(mark));
            ui.g.circle(x, y + 3.9 * up, 1.25, c.fade(mark));
        }
    }
}
