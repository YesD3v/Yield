// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Yield's own covers, for playlists without a picture: smooth sound waves in eight styles and any color, with the
//! playlist's name on them. Their address is "wave:style:hue|name" (a hue below 0 is grey).

use crate::app::{App, WindowAction};
use crate::covers;
use crate::gfx::*;
use crate::icons;
use crate::lang::t;
use crate::look;
use crate::screens;
use crate::ui::{Ui, id};
use std::f32::consts::PI;
use std::hash::{DefaultHasher, Hash, Hasher};

pub const STYLES: usize = 8;
/// The colors to pick from.
const HUES: [f32; 10] = [212.0, 262.0, 318.0, 346.0, 14.0, 38.0, 96.0, 158.0, 186.0, -1.0];

/// The cover something without a picture gets by itself: always the same one.
pub fn for_id(key: &str, name: &str) -> String {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    let n = h.finish();
    format!("wave:{}:{}|{name}", n % STYLES as u64, HUES[(n >> 8) as usize % (HUES.len() - 1)])
}

/// "wave:style:hue|name" in parts.
fn parts(url: &str) -> Option<(usize, f32, &str)> {
    let (look, name) = url.strip_prefix("wave:")?.split_once('|').unwrap_or((url.strip_prefix("wave:")?, ""));
    let (style, hue) = look.split_once(':')?;
    Some((style.parse::<usize>().ok()? % STYLES, hue.parse().ok()?, name))
}

// ---------------------------------------------------------------- the pictures

fn soft(from: f32, to: f32, v: f32) -> f32 {
    let u = ((v - from) / (to - from)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn mix(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

/// How bright a point is, and how far its color leans to one side or the other. `e` is a pixel's width.
fn light(style: usize, x: f32, y: f32, e: f32) -> (f32, f32) {
    match style {
        // Swell: waves behind waves, each lit at its crest.
        0 => {
            let (mut l, mut s) = (0.30 - 0.26 * y, -0.7);
            for i in 0..5 {
                let f = i as f32;
                let edge = 0.24 + 0.135 * f + 0.07 * (x * (4.2 + 0.7 * f) + f * 1.9).sin() + 0.022 * (x * (9.0 + f) + f * 3.1).sin();
                let on = soft(edge - e, edge + e, y);
                let deep = ((y - edge) / 0.30).clamp(0.0, 1.0);
                l = mix(l, (0.98 - 0.12 * f) * (1.0 - deep).powf(1.7) + 0.07, on);
                s = mix(s, -0.5 + 0.35 * f, on);
            }
            (l, s)
        }
        // Strands: thin lines swinging through each other.
        1 => {
            let mut l = 0.07 + 0.10 * (1.0 - ((x - 0.5).powi(2) + (y - 0.42).powi(2)).sqrt() * 1.6).max(0.0);
            let wide = e.max(0.0032);
            let room = (PI * x).sin().max(0.0).powf(0.9);
            for k in 0..20 {
                let f = k as f32 / 19.0;
                let at = 0.42 + 0.30 * room * ((x * 5.2 + f * 2.3).sin() * 0.72 + (x * 9.0 - f * 3.2).sin() * 0.28) * (0.25 + 0.75 * f);
                let d = (y - at).abs();
                l += 0.42 * (-(d / wide).powi(2)).exp() + 0.035 * (-(d / 0.03).powi(2)).exp();
            }
            (l.min(1.0), x * 2.0 - 1.0)
        }
        // Ripples: two of them, meeting.
        2 => {
            let (a, b) = (((x - 0.28).powi(2) + (y - 0.30).powi(2)).sqrt(), ((x - 0.92).powi(2) + (y - 0.12).powi(2)).sqrt());
            let v = 0.5 + 0.27 * (a * 44.0).sin() * (1.0 - 0.5 * a) + 0.23 * (b * 44.0).sin() * (1.0 - 0.5 * b);
            (v.clamp(0.0, 1.0).powf(1.7) * (1.05 - 0.75 * a) + 0.05, (a - b) * 1.4)
        }
        // Pulse: a song's bars.
        3 => {
            let n = 13.0;
            let i = (x * n).floor();
            let mid = (i + 0.5) / n;
            let tall = 0.045 + 0.30 * (PI * mid).sin().powf(0.8) * (0.35 + 0.65 * ((i * 1.9).sin() * (i * 0.77 + 1.0).cos()).abs());
            let r = 0.30 / n;
            let (dx, dy) = ((x - mid).abs(), ((y - 0.40).abs() - tall + r).max(0.0));
            let d = (dx * dx + dy * dy).sqrt() - r;
            let on = soft(e, -e, d);
            let inside = 0.98 - 0.5 * ((y - 0.40 + tall) / (2.0 * tall)).clamp(0.0, 1.0);
            (mix(0.07 + 0.22 * (-d.max(0.0) * 26.0).exp(), inside, on), (y - 0.4) * 2.4)
        }
        // Ridges: lines one in front of the other, high in the middle.
        4 => {
            let n = 21;
            let wide = e.max(0.0035);
            for i in (0..n).rev() {
                let f = i as f32;
                let hump = (-((x - 0.5 - 0.10 * (f * 1.3).sin()) / 0.17).powi(2)).exp();
                let rough = 0.55 + 0.45 * ((x * 23.0 + f * 2.1).sin() * (x * 11.0 - f * 1.7).cos());
                let at = 0.16 + 0.034 * f - hump * rough.max(0.05) * 0.135 - 0.004 * (x * 40.0 + f * 5.0).sin();
                if y > at - 2.0 * wide {
                    let line = (-((y - at) / wide).powi(2)).exp();
                    let under = 0.13 * (1.0 - ((y - at) / 0.05).clamp(0.0, 1.0));
                    return (0.04 + under + (0.45 + 0.5 * hump) * line, f / n as f32 * 2.0 - 1.0);
                }
            }
            (0.05, -1.0)
        }
        // Silk: folds of light.
        5 => {
            let a = (x * 3.1 + 1.7 * (y * 2.3 + 0.6).sin()).sin();
            let b = (y * 3.6 + 1.9 * a + x * 1.7).sin();
            let fold = 0.5 + 0.5 * (4.2 * b + 2.4 * a + 3.0 * (x + y)).sin();
            (0.05 + 0.85 * fold.powf(2.1), a)
        }
        // Halo: a ring that sings.
        6 => {
            let (dx, dy) = (x - 0.5, y - 0.41);
            let (r, turn) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx));
            let wide = e.max(0.0034);
            let mut l = 0.05 + 0.30 * (-((r - 0.25) / 0.10).powi(2)).exp();
            for k in 0..12 {
                let f = k as f32 / 11.0;
                let at = 0.245 + 0.012 * (f - 0.5) + (0.012 + 0.05 * f) * (turn * 5.0 + f * 2.6).sin() + 0.022 * (turn * 3.0 - f * 3.0).sin();
                l += 0.50 * (-((r - at) / wide).powi(2)).exp();
            }
            (l.min(1.0), dy / r.max(0.01) * 0.9)
        }
        // Dusk: a sun over a calm sea.
        _ => {
            let (dx, sky) = (x - 0.5, 0.56);
            let r = (dx * dx + (y - 0.40).powi(2)).sqrt();
            if y < sky {
                let sun = soft(0.235 + e, 0.235 - e, r);
                (mix(0.10 + 0.24 * (y / sky).powi(2) + 0.28 * (-(r - 0.235).max(0.0) * 9.0).exp(), 0.98 - 0.42 * ((y - 0.165) / 0.4).clamp(0.0, 1.0), sun), mix(-0.9, 0.7 * (y / sky), sun.max(0.3)))
            } else {
                let deep = (y - sky) / (1.0 - sky);
                let wave = ((deep + 0.05).sqrt() * 62.0 + (x * 9.0 + deep * 5.0).sin() * 1.1).sin();
                let wide = 0.20 * (1.0 - 0.45 * deep) + 0.05 * wave;
                let on = soft(wide + 0.03, wide - 0.03, dx.abs()) * soft(-0.25, 0.35, wave) * (1.0 - 0.75 * deep);
                (0.09 + 0.05 * wave.max(0.0) * (1.0 - deep) + 0.72 * on, 0.5 - deep)
            }
        }
    }
}

/// One of them, `size` pixels wide: smooth, or in dots like the mixes.
pub fn paint(style: usize, hue: f32, dotted: bool, size: u32) -> Pixels {
    if dotted {
        return covers::dotted(|x, y| light(style, x, y, 0.014).0, hue, size);
    }
    let n = size.max(64) as usize;
    let e = 1.0 / n as f32;
    let grey = hue < 0.0;
    // The colors along the way, so a pixel only looks its own up.
    let shades: Vec<[u8; 3]> = (0..33 * 256).map(|i| {
        let (lean, l) = ((i / 256) as f32 / 16.0 - 1.0, (i % 256) as f32 / 255.0);
        let c = look::from_hsl((hue.max(0.0) + 30.0 * lean).rem_euclid(360.0), if grey { 0.0 } else { 0.62 + 0.22 * l }, 0.045 + if grey { 0.80 } else { 0.70 } * l);
        [c.b, c.g, c.r].map(|v| (v * 255.0).round() as u8)
    }).collect();
    let mut data = Vec::with_capacity(n * n * 4);
    for j in 0..n {
        let y = (j as f32 + 0.5) * e;
        // It's darker where the name stands.
        let dim = 1.0 - 0.7 * soft(0.44, 0.95, y);
        for i in 0..n {
            let (l, lean) = light(style, (i as f32 + 0.5) * e, y, e);
            let at = ((lean.clamp(-1.0, 1.0) + 1.0) * 16.0).round() as usize * 256 + ((l * dim).clamp(0.0, 1.0) * 255.0) as usize;
            data.extend(shades[at]);
            data.push(255);
        }
    }
    Pixels { data, w: n as u32, h: n as u32 }
}

/// What images.rs asks for: "style:hue:dotted".
pub fn make(what: &str, size: u32) -> Option<Pixels> {
    let mut p = what.split(':');
    let (style, hue, dotted) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()? == "1");
    Some(paint(style, hue, dotted, size))
}

// ---------------------------------------------------------------- on the screen

/// What the picture is called among the others.
fn drawn(app: &mut App, style: usize, hue: f32) -> String {
    let hue = if app.set.list_dynamic { app.mood_hue() } else { hue };
    format!("wave:{style}:{hue}:{}", u8::from(app.set.list_dots))
}

pub fn drawn_as(app: &mut App, url: &str) -> Option<String> {
    parts(url).map(|(style, hue, _)| drawn(app, style, hue))
}

/// Draws one, with its name on it when there's room.
pub fn cover(app: &mut App, ui: &mut Ui, url: &str, r: Rect, radius: f32) {
    let Some((style, hue, name)) = parts(url) else { return ui.note(r, radius, r.h * 0.34) };
    let what = drawn(app, style, hue);
    let hue = if app.set.list_dynamic { app.mood_hue() } else { hue };
    let found = app.images.get(&ui.g, &what, r.w.max(r.h), ui.now);
    let shown = found.as_ref().map_or(0.0, |f| f.1);
    if shown < 1.0 {
        ui.g.fill(r, radius, look::from_hsl(hue.max(0.0), if hue < 0.0 { 0.0 } else { 0.5 }, 0.16));
    }
    if let Some((img, o)) = found {
        ui.g.image(&img, r, radius, o);
        ui.busy |= o < 1.0;
    }
    if app.set.list_names && r.w >= 84.0 && !name.trim().is_empty() {
        ui.g.push_round(r, radius, 1.0);
        name_on(app, ui, name, r);
        ui.g.pop_layer();
    }
}

/// A name in big letters on a cover, on as many lines as suit it.
pub fn name_on(app: &mut App, ui: &mut Ui, name: &str, r: Rect) {
    let words = match app.broken.get(name) {
        Some(w) => w.clone(),
        None => {
            let face = Font { display: true, stretch: 1.3, ..Font::new(100.0, 800) }.of(Text::Covers);
            let shared = std::cell::RefCell::new(&mut *ui);
            let lines = covers::break_lines(name, 3, |l| {
                let wide = l.iter().map(|l| shared.borrow_mut().g.measure(l, &face, 0.0).0).fold(1.0, f32::max);
                (100.0 * 414.0 / wide).min(match l.len() { 1 => 115.0, 2 => 96.0, _ => 78.0 })
            });
            let w = lines.join("\n").replace('|', "/");
            app.broken.insert(name.into(), w.clone());
            w
        }
    };
    screens::mix_words(ui, &words, r);
}

// ---------------------------------------------------------------- picking one

/// The covers a playlist can have, one page each: its own picture first, then Yield's.
#[derive(Default)]
pub struct Pages {
    /// Pictures: one of yours, or the first song's (`first`).
    pub pictures: Vec<String>,
    pub first: Option<usize>,
    pub at: usize,
    pub hue: f32,
    number: u64,
    turned: f64,
}

impl Pages {
    pub fn count(&self) -> usize {
        self.pictures.len() + STYLES
    }

    fn url(&self, i: usize, name: &str) -> String {
        match self.pictures.get(i) {
            Some(p) => p.clone(),
            None => format!("wave:{}:{}|{name}", i - self.pictures.len(), self.hue),
        }
    }

    /// The pages for a playlist that has this cover now, or for a new one.
    pub fn open(own: Option<String>, song: Option<String>, number: u64) -> Pages {
        let mut p = Pages { number, hue: HUES[number as usize % (HUES.len() - 1)], ..Default::default() };
        let mut wave = None;
        match own.as_deref().map(|u| (parts(u), u)) {
            Some((Some((style, hue, _)), _)) => {
                p.hue = hue;
                wave = Some(style);
            }
            Some((None, u)) => p.pictures.push(u.into()),
            None => {}
        }
        if let Some(s) = song.filter(|s| !p.pictures.contains(s)) {
            p.first = Some(p.pictures.len());
            p.pictures.push(s);
        }
        p.at = wave.map_or(0, |w| p.pictures.len() + w);
        p
    }

    /// A new playlist starts with one of Yield's.
    pub fn draw_one(&mut self) {
        self.at = self.pictures.len() + self.number as usize % STYLES;
    }

    /// A picture picked from this PC.
    pub fn picked(&mut self, path: String) {
        self.pictures.retain(|p| *p != path);
        self.pictures.insert(0, path);
        self.first = self.first.map(|f| f + 1).filter(|f| *f < self.pictures.len());
        self.at = 0;
    }

    /// What to remember: None is the first song's picture, whichever song that is.
    pub fn chosen(&self) -> Option<String> {
        if Some(self.at) == self.first {
            return None;
        }
        Some(self.url(self.at, "").trim_end_matches('|').to_string())
    }

    fn turn(&mut self, by: i64) {
        let n = self.count() as i64;
        self.at = (self.at as i64 + by).clamp(0, n - 1) as usize;
    }
}

/// The cover with its pages: arrows and the wheel turn them, and the dots under it unfold into small pictures.
pub fn picker(app: &mut App, ui: &mut Ui, c: Rect, wide: f32) {
    let p = ui.p;
    let mut pages = std::mem::take(&mut app.editor.pages);
    let name = app.editor.name.text.clone();
    let k = |what: &str| id(("cover pages", pages.number, what));
    let (n, over) = (pages.count(), ui.inside(&c));
    let at = ui.drift(k("at"), pages.at as f32, 420.0);
    let got = ui.press(k("cover"), c);
    let wheel = if over { ui.wheel_now() } else { 0.0 };
    ui.g.shadow(c, 16.0, 26.0, 8.0, 0.35);
    ui.g.push_round(c, 16.0, 1.0);
    for i in at.floor() as usize..=(at.ceil() as usize).min(n - 1) {
        let away = i as f32 - at;
        // The one leaving steps back a little.
        let b = c.shift(away * c.w, 0.0);
        let url = pages.url(i, &name);
        screens::cover(app, ui, Some(&url), b, 0.0);
        if away < 0.0 {
            ui.g.fill(b, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(-0.4 * away));
        }
    }
    ui.g.pop_layer();
    let h = ui.glide(k("over"), if over { 1.0 } else { 0.0 }, 200.0);
    let mut by = 0i64;
    for (icon, x, step, can) in [(&icons::LEFT, c.x + 10.0, -1i64, pages.at > 0), (&icons::RIGHT, c.right() - 40.0, 1, pages.at + 1 < n)] {
        if h > 0.01 && can {
            let b = rect(x, c.mid().1 - 15.0, 30.0, 30.0);
            let i = id((k("arrow"), step));
            let a = ui.press(i, b);
            let on = ui.glide(i, if a.hover { 1.0 } else { 0.0 }, 160.0);
            ui.g.fill(b, 15.0, Color::rgb(0.0, 0.0, 0.0).alpha((0.42 + 0.2 * on) * h));
            ui.g.icon(icon, b, 13.0, Color::rgb(1.0, 1.0, 1.0).fade(h));
            if a.clicked {
                by = step;
            }
        }
    }
    if got.clicked {
        by = if pages.at + 1 < n { 1 } else { -(pages.at as i64) };
    }
    if wheel != 0.0 && ui.now - pages.turned > 0.22 {
        pages.turned = ui.now;
        by = if wheel > 0.0 { -1 } else { 1 };
    }
    // The dots, or the small pictures they unfold into.
    let (thumb, gap) = (((wide - 16.0) / n as f32 - 6.0).min(40.0), 6.0);
    let long = |i: usize| { let near = 1.0 - (i as f32 - at).abs().min(1.0); 7.0 + 15.0 * near };
    let small = (0..n).map(long).sum::<f32>() + gap * (n - 1) as f32 + 20.0;
    let big = n as f32 * (thumb + gap) - gap + 16.0;
    let was = ui.sizes.get(&k("strip")).copied().unwrap_or(0.0);
    let strip = |v: f32| {
        let w = mix(small, big, v);
        rect(mix(c.mid().0 - small / 2.0, c.x, v), c.bottom() + 14.0, w, mix(20.0, thumb + 14.0, v))
    };
    let open = ui.inside(&strip(was).inset(-5.0));
    let v = ui.drift(k("unfold"), if open { 1.0 } else { 0.0 }, 300.0);
    ui.sizes.insert(k("strip"), v);
    let s = strip(v);
    ui.g.fill(s, mix(10.0, 14.0, v), p.chip);
    ui.pane_edge(s, mix(10.0, 14.0, v));
    let mut x = s.x + 10.0;
    for i in 0..n {
        let dot = rect(x, s.mid().1 - 3.5, long(i), 7.0);
        x += long(i) + gap;
        let full = rect(s.x + 8.0 + i as f32 * (thumb + gap), s.mid().1 - thumb / 2.0, thumb, thumb);
        let b = rect(mix(dot.x, full.x, v), mix(dot.y, full.y, v), mix(dot.w, full.w, v), mix(dot.h, full.h, v));
        let near = 1.0 - (i as f32 - at).abs().min(1.0);
        let i_ = id((k("dot"), i));
        let got = ui.press(i_, if v > 0.5 { full.inset(-gap / 2.0) } else { dot.inset(-gap / 2.0) });
        let lit = ui.glide(i_, if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.g.fill(b, mix(3.5, 8.0, v), p.text.alpha((0.28 + 0.72 * near) * (1.0 - v)));
        if v > 0.01 {
            let url = pages.url(i, "");
            let b = b.inset(-1.5 * lit * v);
            ui.g.push_opacity(b.inset(-4.0), v);
            screens::cover(app, ui, Some(&url), b, 8.0);
            ui.g.edge(b.inset(-2.0), 10.0, 2.0, p.text.fade(near));
            ui.g.pop_layer();
        }
        if got.clicked {
            pages.at = i;
        }
    }
    if by != 0 {
        pages.turn(by);
    }
    app.editor.pages = pages;
}

/// The colors for Yield's own covers. They step back while a picture is picked.
pub fn colors(app: &mut App, ui: &mut Ui, x: f32, y: f32) {
    let p = ui.p;
    let wave = app.editor.pages.at >= app.editor.pages.pictures.len();
    let on = ui.glide(id("cover colors"), if wave { 1.0 } else { 0.0 }, 220.0);
    if on < 0.01 {
        return;
    }
    ui.g.push_opacity(rect(x - 8.0, y - 8.0, 340.0, 44.0), on);
    for (n, hue) in HUES.into_iter().enumerate() {
        let c = rect(x + n as f32 * 31.0, y, 24.0, 24.0);
        let i = id(("cover color", n));
        let got = ui.press(i, c.inset(-3.0));
        let mine = (app.editor.pages.hue - hue).abs() < 0.5;
        let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let ring = ui.glide(i ^ 1, if mine { 1.0 } else { 0.0 }, 220.0);
        let (mx, my) = c.mid();
        ui.g.circle(mx, my, 12.0 + 1.5 * h - 3.0 * ring, look::from_hsl(hue.max(0.0), if hue < 0.0 { 0.0 } else { 0.68 }, 0.52));
        ui.g.edge(c.inset(-1.0), 13.0, 2.0, p.text.fade(ring));
        if got.clicked && wave {
            app.editor.pages.hue = hue;
        }
    }
    ui.g.pop_layer();
}

/// The button for a picture from this PC.
pub fn own(app: &mut App, ui: &mut Ui, x: f32, y: f32) {
    let words = t("Your own picture");
    let w = ui.small_width(words, true);
    if ui.small(id("own cover"), words, Some(&icons::PICTURE), rect(x, y, w, 34.0), false, false) {
        app.actions.push(WindowAction::PickCover);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_is_remembered_as_it_was_picked() {
        let mut p = Pages::open(None, Some("https://a/1.jpg".into()), 3);
        assert_eq!((p.at, p.chosen()), (0, None)); // the first song's
        p.at = 1 + 4;
        p.hue = 38.0;
        assert_eq!(p.chosen().as_deref(), Some("wave:4:38"));
        let again = Pages::open(p.chosen(), Some("https://a/1.jpg".into()), 9);
        assert_eq!((again.at, again.hue), (5, 38.0));
        p.picked("C:\\me.png".into());
        assert_eq!(p.chosen().as_deref(), Some("C:\\me.png"));
        assert_eq!(p.first, Some(1));
    }

    #[test]
    fn every_style_draws_something() {
        for style in 0..STYLES {
            let p = paint(style, 212.0, false, 96);
            let light: Vec<u32> = p.data.chunks(4).map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).collect();
            let (lo, hi) = (light.iter().min().unwrap(), light.iter().max().unwrap());
            assert!(hi - lo > 250, "style {style} is flat");
        }
    }
}
