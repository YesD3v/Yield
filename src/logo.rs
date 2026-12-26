// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Yield's logo at the top left, in the style and the colors that were picked for it. All of them are made from the
//! mark's own shape.

use crate::app::{App, Settings};
use crate::gfx::*;
use crate::icons::MARK;
use crate::look;
use crate::ui::Ui;
use std::collections::HashMap;
use std::rc::Rc;

/// The styles, and what they're called.
pub const STYLES: [(&str, &str); 6] = [("plain", "Plain"), ("outline", "Outline"), ("stripes", "Stripes"), ("dots", "Dotted"), ("pixels", "Pixels"), ("cover", "Song's cover")];

/// What it can be filled with.
pub const FILLS: [(&str, &str); 3] = [("flat", "Flat color"), ("fade", "Fade"), ("colorful", "Colorful")];

/// Which way a fade goes.
pub const WAYS: [(&str, &str); 5] = [("down", "Top to bottom"), ("up", "Bottom to top"), ("right", "Left to right"), ("left", "Right to left"), ("slant", "Corner to corner")];

/// How large it can be, in percent.
pub const SIZES: (f64, f64, f64) = (80.0, 150.0, 5.0);

/// The mark with its middle taken out.
const OUTLINE: &str = "M 66.365 3.684 A 30 30 0 1 1 36.373 55.632 A 70 70 0 0 0 -36.373 55.632 A 30 30 0 1 1 -66.365 3.684 A 70 70 0 0 0 -29.992 -59.316 A 30 30 0 1 1 29.992 -59.316 A 70 70 0 0 0 66.365 3.684 Z M 58.417 16.986 A 14.500 14.500 0 1 1 43.919 42.098 A 85.500 85.500 0 0 0 -43.919 42.098 A 14.500 14.500 0 1 1 -58.417 16.986 A 85.500 85.500 0 0 0 -14.498 -59.085 A 14.500 14.500 0 1 1 14.498 -59.085 A 85.500 85.500 0 0 0 58.417 16.986 Z";

/// The box the mark is in, in its own size.
const BOX: Rect = rect(-85.96, -94.0, 171.92, 158.0);
const ARMS: [(f32, f32); 3] = [(0.0, -59.316), (51.369, 29.658), (-51.369, 29.658)];

/// Whether this point is on the mark: three round arms, and what's between them, hollowed out by three large circles.
fn on_it(x: f32, y: f32) -> bool {
    const HOLLOWS: [(f32, f32); 3] = [(0.0, 115.44), (99.97, -57.72), (-99.97, -57.72)];
    let far = |c: &(f32, f32)| (x - c.0).hypot(y - c.1);
    // (The middle is only as wide as where the arms start.)
    ARMS.iter().any(|a| far(a) <= 30.0) || HOLLOWS.iter().all(|h| far(h) >= 70.0) && x.hypot(y) < 67.0
}

/// How much of each field of a grid over the mark is on it, row after row.
fn fields(across: usize, down: usize) -> Rc<Vec<f32>> {
    thread_local!(static KNOWN: std::cell::RefCell<HashMap<(usize, usize), Rc<Vec<f32>>>> = Default::default());
    const FINE: usize = 6;
    KNOWN.with(|k| k.borrow_mut().entry((across, down)).or_insert_with(|| {
        let (w, h) = (BOX.w / across as f32, BOX.h / down as f32);
        let at = |i: usize| (i as f32 + 0.5) / FINE as f32;
        Rc::new((0..across * down).map(|i| {
            let (x, y) = (BOX.x + (i % across) as f32 * w, BOX.y + (i / across) as f32 * h);
            (0..FINE * FINE).filter(|n| on_it(x + at(n % FINE) * w, y + at(n / FINE) * h)).count() as f32 / (FINE * FINE) as f32
        }).collect())
    }).clone())
}

// ---------------------------------------------------------------- its colors

/// What it's filled with, where it's drawn.
enum Fill {
    One(Color),
    Fade { from: (f32, f32), to: (f32, f32), stops: [(f32, Color); 3] },
    /// An arm each, running into each other in the middle: how large the mark is, and where its own middle lies.
    Three { colors: [Color; 3], k: f32, mid: (f32, f32) },
}

/// Three colors that go together, around the one the app is in. In gray, three of Yield's own.
pub fn three(accent: Color, light: bool) -> [Color; 3] {
    let (h, much, _) = look::to_hsl(accent);
    let (s, l) = if light { (0.72, 0.5) } else { (0.85, 0.66) };
    if much < 0.18 { [348.0, 38.0, 222.0].map(|h| look::from_hsl(h, s, l)) } else { [h, h + 52.0, h - 58.0].map(|h| look::from_hsl(h.rem_euclid(360.0), s, l)) }
}

fn fill(s: &Settings, ui: &Ui, area: Rect) -> Fill {
    let (one, cover) = (ui.p.accent, &ui.cover);
    match s.logo_fill.as_str() {
        "fade" => {
            let a = look::picked(&s.logo_fade_from, one, cover);
            let b = look::picked(&s.logo_fade_to, a.alpha((s.logo_fade_rest.clamp(0.0, 100.0) / 100.0) as f32), cover);
            let (l, t, r, b_) = (area.x, area.y, area.right(), area.bottom());
            let (from, to) = match s.logo_fade_way.as_str() {
                "up" => ((l, b_), (l, t)),
                "right" => ((l, t), (r, t)),
                "left" => ((r, t), (l, t)),
                "slant" => ((l + area.w * 0.2, t), (r - area.w * 0.1, b_)),
                _ => ((l, t), (l, b_)),
            };
            Fill::Fade { from, to, stops: [(0.0, a), ((s.logo_fade_middle.clamp(5.0, 95.0) / 100.0) as f32, a.mix(b, 0.5)), (1.0, b)] }
        }
        "colorful" => {
            let colors = std::array::from_fn(|i| look::picked(s.logo_colors.get(i).map_or("", String::as_str), ui.three[i], cover));
            let k = area.w / BOX.w;
            Fill::Three { colors, k, mid: (area.x - BOX.x * k, area.y - BOX.y * k) }
        }
        _ => Fill::One(look::picked(&s.logo_color, one, cover)),
    }
}

impl Fill {
    /// Its color at one spot, for what's made of small pieces.
    fn at(&self, x: f32, y: f32) -> Color {
        match self {
            Fill::One(c) => *c,
            Fill::Fade { from, to, stops } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let t = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0.0, 1.0);
                let m = stops[1].0;
                if t < m { stops[0].1.mix(stops[1].1, t / m) } else { stops[1].1.mix(stops[2].1, (t - m) / (1.0 - m)) }
            }
            Fill::Three { colors, k, mid } => {
                let mut out = Self::ground(colors);
                for (c, (ax, ay)) in colors.iter().zip(ARMS) {
                    let near = (1.0 - (x - mid.0 - ax * k * 1.08).hypot(y - mid.1 - ay * k * 1.08) / (REACH * k)).clamp(0.0, 1.0);
                    out = out.mix(*c, near).mix(*c, near * 0.7);
                }
                out
            }
        }
    }

    fn ground([a, b, c]: &[Color; 3]) -> Color {
        a.mix(*b, 0.5).mix(*c, 0.34)
    }

    /// Fills a part of where it's drawn.
    fn lay(&self, ui: &mut Ui, r: Rect) {
        match self {
            Fill::One(c) => ui.g.fill(r, 0.0, *c),
            Fill::Fade { from, to, stops } => ui.g.fill_fade(r, 0.0, *from, *to, stops),
            Fill::Three { colors, k, mid } => {
                ui.g.fill(r, 0.0, Self::ground(colors));
                for (c, (ax, ay)) in colors.iter().zip(ARMS) {
                    let (x, y, far) = (mid.0 + ax * k * 1.08, mid.1 + ay * k * 1.08, REACH * k);
                    ui.g.glow(x, y, far, far, r, *c);
                    ui.g.glow(x, y, far, far, r, c.alpha(0.7));
                }
            }
        }
    }
}

/// How far an arm's color reaches.
const REACH: f32 = 92.0;

// ---------------------------------------------------------------- small pieces

/// How many pieces there are from side to side: from `least` to `most`, or to as many as are still `room` points of the
/// screen wide. Always as many on both sides of the middle.
fn count(set: &Settings, wide: f32, room: f32, (least, most): (f32, f32)) -> usize {
    let most = most.min(wide / room).max(3.0);
    let least = least.min(most);
    ((least + (most - least) * (set.logo_detail.clamp(0.0, 100.0) / 100.0) as f32 + 0.01) as usize - 1) | 1
}

/// The covers in the logo: the one that shows, the one it fades in over, and since when.
#[derive(Default)]
pub struct Covers {
    now: Option<String>,
    before: Option<String>,
    since: f64,
}

/// The playing song's cover. The last one's stays until it's there, and then fades into it.
fn song(app: &mut App, ui: &mut Ui, r: Rect) {
    const LONG: f64 = 0.5;
    let Some(s) = app.current.clone() else { return };
    let Some(url) = crate::links::cover(&s) else { return app.want_cover(&s) };
    let new = app.images.get(&ui.g, &url, r.w, ui.now).is_some();
    let c = &mut app.logo_covers;
    if new && c.now.as_ref() != Some(&url) {
        *c = Covers { before: c.now.take(), now: Some(url), since: ui.now };
    }
    let part = crate::ui::ease_out(((ui.now - c.since) / LONG).clamp(0.0, 1.0) as f32);
    for (url, o) in [(c.before.clone().filter(|_| part < 1.0), 1.0), (c.now.clone(), part)] {
        if let Some((img, _)) = url.and_then(|u| app.images.get(&ui.g, &u, r.w, ui.now)) {
            ui.g.image(&img, r, 0.0, o);
        }
    }
    ui.busy |= part < 1.0;
}

/// The logo as it's set, in the middle of `at` as large as it is in the title bar.
pub fn draw_now(app: &mut App, ui: &mut Ui, at: (f32, f32)) {
    let k = (app.set.logo_size.clamp(SIZES.0, SIZES.1) / 100.0) as f32;
    let style = app.set.logo.clone();
    draw(app, ui, &style, rect(at.0 - 11.0, at.1 - 10.0, 22.0, 20.0).center(22.0 * k, 20.0 * k));
}

/// Draws the logo in `r`, which is 22 wide for 20 high.
pub fn draw(app: &mut App, ui: &mut Ui, style: &str, r: Rect) {
    let p = ui.p;
    let k = (r.w / BOX.w).min(r.h / BOX.h);
    let area = r.center(BOX.w * k, BOX.h * k);
    let s = ui.g.scale;
    let snap = |v: f32| (v * s).round() / s;
    let ink = fill(&app.set, ui, area);
    match style {
        "outline" => {
            ui.g.push_mark(OUTLINE, r);
            ink.lay(ui, area);
            ui.g.pop_layer();
        }
        "stripes" => {
            // Thick at the top, and thinner on the way down.
            ui.g.push_mark(MARK, r);
            let n = count(&app.set, area.h * s, 3.4, (3.0, 9.0));
            let step = area.h / n as f32;
            for i in 0..n {
                let part = 0.86 - 0.52 * i as f32 / (n - 1) as f32;
                ink.lay(ui, rect(area.x, snap(area.y + i as f32 * step), area.w, snap(step * part).max(1.0 / s)));
            }
            ui.g.pop_layer();
        }
        "dots" => {
            let across = count(&app.set, area.w * s, 3.0, (5.0, 13.0));
            let cell = area.w / across as f32;
            let down = (area.h / cell).round() as usize;
            for (i, on) in fields(across, down).iter().enumerate().filter(|(_, on)| **on > 0.2) {
                let (x, y) = (i % across, i / across);
                let size = 0.62 - 0.3 * y as f32 / (down - 1) as f32;
                let (mx, my) = (area.x + (x as f32 + 0.5) * cell, area.y + (y as f32 + 0.5) * area.h / down as f32);
                ui.g.circle(mx, my, cell * size * on.sqrt(), ink.at(mx, my));
            }
        }
        "pixels" => {
            // Whole points of the screen, or they'd be blurred.
            let across = count(&app.set, area.w * s, 1.9, (5.0, 11.0));
            let cell = (area.w * s / across as f32).round().max(1.0) / s;
            let down = (across as f32 * BOX.h / BOX.w).round() as usize;
            let (x, y) = (snap(area.mid().0 - cell * across as f32 / 2.0), snap(area.mid().1 - cell * down as f32 / 2.0));
            for (i, _) in fields(across, down).iter().enumerate().filter(|(_, on)| **on >= 0.5) {
                let b = rect(x + (i % across) as f32 * cell, y + (i / across) as f32 * cell, cell, cell);
                ui.g.fill(b, 0.0, ink.at(b.mid().0, b.mid().1));
            }
        }
        "cover" if app.current.is_some() => {
            ui.g.push_mark(MARK, r);
            ui.g.fill(area, 0.0, p.accent);
            song(app, ui, area.center(area.w, area.w));
            ui.g.pop_layer();
        }
        _ => match ink {
            Fill::One(c) => ui.g.mark(r, c),
            _ => {
                ui.g.push_mark(MARK, r);
                ink.lay(ui, area);
                ui.g.pop_layer();
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_is_the_mark() {
        // As much of it is on as the outline in `MARK` takes up of its box: 0.526.
        let all = fields(172, 158);
        let part = all.iter().sum::<f32>() / all.len() as f32;
        assert!((part - 0.526).abs() < 0.008, "{part}");
        // The same on both sides, one arm up and two down.
        for (w, h) in [(5, 5), (7, 6), (7, 5), (11, 10), (11, 7), (25, 16)] {
            let f = fields(w, h);
            assert!((0..w * h).all(|i| (f[i] - f[i / w * w + w - 1 - i % w]).abs() < 0.08), "{w} by {h}");
            let low = &f[(h - 1) * w..];
            // (On a fine grid the round tip covers half of its field.)
            assert!(f[w / 2] > 0.4 && f[0] < 0.1 && low[w / 2] < low[w / 4], "{w} by {h}: {low:?}");
        }
    }

    #[test]
    fn as_many_pieces_as_there_is_room() {
        let mut s = Settings::default();
        assert_eq!((count(&s, 22.0, 1.9, (5.0, 11.0)), count(&s, 200.0, 1.9, (5.0, 11.0))), (11, 11));
        s.logo_detail = 0.0;
        assert_eq!((count(&s, 22.0, 1.9, (5.0, 11.0)), count(&s, 200.0, 4.0, (7.0, 25.0)), count(&s, 1.0, 4.0, (7.0, 25.0))), (5, 7, 3));
    }

    #[test]
    fn a_fade_has_its_middle_where_it_was_put() {
        let (a, b) = (Color::rgb(0.0, 0.0, 0.0), Color::rgb(1.0, 1.0, 1.0));
        let f = Fill::Fade { from: (0.0, 10.0), to: (0.0, 20.0), stops: [(0.0, a), (0.3, a.mix(b, 0.5)), (1.0, b)] };
        for (y, v) in [(0.0, 0.0), (10.0, 0.0), (13.0, 0.5), (16.5, 0.75), (20.0, 1.0), (99.0, 1.0)] {
            assert!((f.at(5.0, y).r - v).abs() < 0.001, "{y}");
        }
    }
}
