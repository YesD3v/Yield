// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What the settings on a page do, seen above them. The preview stays there while the settings scroll under it, shows
//! every change at once, and goes along with the pointer: over the settings for genres it shows genres. Everything in it
//! is drawn by what draws the real thing, with songs that don't exist where none is on.

use crate::app::{App, ColorTheme, Settings};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::lyric_view::LyricView;
use crate::lyrics::{self, Line, Lyrics, Word};
use crate::mini::{self, Mini};
use crate::model::{Song, TileKind, clock};
use crate::services::Service;
use crate::settings::use_theme;
use crate::sidebar::ground;
use crate::ui::{Id, Ui, ease_out, id};
use crate::{bar, links, logo, look, picture, presets, screens, sidebar, waves};
use std::collections::HashMap;

/// How long one takes to turn into the next.
const TURN: f64 = 0.3;
/// Nobody has moved the mouse for this long: what goes on by itself waits until somebody does.
const PATIENT: f64 = 20.0;

#[derive(Default)]
pub struct Previews {
    page: &'static str,
    /// The part of the page it shows, the one before, and since when.
    part: &'static str,
    before: &'static str,
    since: f64,
    /// For how long it has been going on.
    time: f32,
    turns: HashMap<Id, Turn>,
    side: LyricView,
    big: LyricView,
    mini: Mini,
    pulse: waves::Pulse,
    /// The lyrics that are sung in it, and the language they're translated to.
    song: Vec<Lyrics>,
    sung_in: Option<String>,
    /// The config under the pointer: what it's called, and Yield with it. Then the one that's shown, and the one before.
    pub config: Option<(String, Box<Settings>)>,
    shown: Option<(String, Box<Settings>)>,
    last: Option<Box<Settings>>,
    turned: f64,
}

/// A picture that turns into the next one once that's here.
#[derive(Default)]
struct Turn {
    now: String,
    before: Option<String>,
    since: f64,
}

/// How high the preview above a page is, with `room` for it and the settings. 0 for a page without one.
pub fn high(app: &App, page: &str, room: f32) -> f32 {
    let (part, most) = match page {
        "appearance" | "config" | "fonts" => (0.27, 160.0),
        "sidebar" => (0.32, 200.0),
        "icons" => (0.24, 132.0),
        "covers" => (0.22, 118.0),
        "lyrics" | "mini" => (0.28, 164.0),
        "discord" => (0.28, 160.0),
        // (With a song on, the player itself is there to be seen: see `bar::show`.)
        "bar" if !bar::on_show(app) => (0.22, 116.0),
        _ => return 0.0,
    };
    (room * part).min(most).round()
}

/// The same next to the settings, in a column this wide. 0 for a page that has none, or whose preview has to be wide.
pub fn high_beside(page: &str, wide: f32) -> f32 {
    match page {
        "appearance" | "config" | "fonts" => wide * 0.86,
        "covers" => wide * 0.9,
        "sidebar" => wide * 1.02,
        "icons" => 288.0,
        "lyrics" => wide * 1.12,
        "mini" => wide * 0.92,
        "discord" => wide * 0.38,
        _ => 0.0,
    }.round()
}

impl Previews {
    /// Which part of the page is looked at: the one under the pointer, or the first one that's in sight.
    pub fn follow(&mut self, ui: &Ui, page: &'static str, view: Rect, parts: &[(&'static str, f32)]) {
        let at = |y: f32| parts.iter().rev().find(|p| p.1 <= y).or(parts.first()).map_or("", |p| p.0);
        if self.page != page {
            *self = Previews { page, part: at(view.y + 8.0), since: ui.now - 9.0, ..Default::default() };
            return;
        }
        // (While something is dragged, it's about that.)
        if ui.is_down && parts.iter().any(|p| p.0 == self.part) {
            return;
        }
        let part = if view.has(ui.mouse.0, ui.mouse.1) {
            at(ui.mouse.1)
        } else {
            let end = |n: usize| parts.get(n + 1).map_or(f32::MAX, |p| p.1);
            let seen = parts.iter().enumerate().any(|(n, p)| p.0 == self.part && p.1 < view.bottom() - 40.0 && end(n) > view.y + 40.0);
            if seen { self.part } else { at(view.y + view.h * 0.3) }
        };
        if part != self.part {
            (self.before, self.part, self.since) = (std::mem::replace(&mut self.part, part), part, ui.now);
        }
    }

    fn scene(&mut self, app: &mut App, ui: &mut Ui, r: Rect, part: &str) {
        match (self.page, part) {
            ("covers", _) => self.covers(app, ui, r, part),
            ("icons", _) => self.icons(app, ui, r, part),
            ("sidebar", _) => {
                let tall = ui.glide(id("preview tall"), screens::TITLE + sidebar::least_high(&app.set) + 8.0, 260.0);
                let set = app.set.clone();
                picture::window(app, ui, r, (tall, ROUND, false), &set, self.time, "preview side");
            }
            ("appearance", "mark") | ("fonts", "songs") => self.marks(app, ui, r),
            ("fonts", "lyrics") => self.lyrics(app, ui, r, false),
            ("fonts", "covers") => self.covers(app, ui, r, "lists"),
            ("fonts", "mini") => self.miniplayer(app, ui, r),
            ("fonts", "player") => self.player(app, ui, r),
            ("fonts", _) => {
                // The names in the sidebar have to be there to be seen.
                let set = Settings { sidebar_collapsed: false, ..app.set.clone() };
                let tall = ui.glide(id("preview fonts"), screens::TITLE + sidebar::least_high(&set) + 8.0, 260.0);
                picture::window(app, ui, r, (tall, ROUND, false), &set, self.time, "preview fonts");
            }
            ("appearance", "library") => self.library(app, ui, r),
            ("appearance", _) => {
                let mut set = app.set.clone();
                if let Some(e) = &app.theme_edit {
                    // The theme that's being made, with every turn of its wheels.
                    let hex = |c: [f32; 3]| look::hex_of(look::from_hsv(c));
                    use_theme(&mut set, Some(&ColorTheme { main: hex(e.main), second: hex(e.second), ..Default::default() }));
                }
                let tall = whole(ui, r, &set, "look");
                picture::window(app, ui, r, (tall, ROUND, true), &set, self.time, "preview look");
            }
            ("config", _) => self.config(app, ui, r),
            ("lyrics", _) => self.lyrics(app, ui, r, part == "cinema"),
            ("mini", _) => self.miniplayer(app, ui, r),
            ("discord", _) => self.discord(app, ui, r),
            ("bar", _) => self.player(app, ui, r),
            _ => {}
        }
    }
}

const ROUND: f32 = 16.0;

/// How many points high Yield is thought to be in it, so that all of its sidebar's buttons and the player are there.
/// (In a high shape there's more of it, so it's as wide as a window has to be.)
fn whole(ui: &mut Ui, r: Rect, s: &Settings, name: &str) -> f32 {
    let tall = (screens::TITLE + sidebar::least_high(s) + bar::high(s) + 16.0).max(880.0 * r.h / r.w);
    ui.glide(id(("preview whole", name)), tall, 260.0)
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect) {
    let mut v = std::mem::take(&mut app.previews);
    if ui.rest() < PATIENT {
        v.time += ui.dt;
        ui.busy |= !["covers", "icons"].contains(&v.page);
    }
    let was = std::mem::replace(&mut ui.off, true);
    ui.g.push_round(r, ROUND, 1.0);
    ground(app, ui, r);
    let u = ease_out(((ui.now - v.since) / TURN) as f32);
    // (All of the icons are there at once: nothing turns into anything else.)
    if u < 1.0 && v.page != "icons" {
        ui.busy = true;
        let (before, part) = (v.before, v.part);
        ui.g.push_opacity(r, 1.0 - u);
        v.scene(app, ui, r, before);
        ui.g.pop_layer();
        ui.g.push_opacity(r, u);
        ui.g.push_move(moved(0.0, 10.0 * (1.0 - u)));
        v.scene(app, ui, r, part);
        ui.g.pop_move();
        ui.g.pop_layer();
    } else {
        let part = v.part;
        v.scene(app, ui, r, part);
    }
    ui.g.pop_layer();
    let c = ui.p.text.alpha(0.12);
    ui.g.edge(r, ROUND, 1.0, c);
    ui.off = was;
    app.previews = v;
}

fn white(a: f32) -> Color {
    Color::rgb(1.0, 1.0, 1.0).alpha(a)
}

/// Draws `f` as if there were `high` points for it, or more. It gets how much room there is then.
fn fitted(ui: &mut Ui, r: Rect, high: f32, f: impl FnOnce(&mut Ui, Rect)) {
    fitted_in(ui, r, (0.0, high), f);
}

/// The same with this many across, too.
fn fitted_in(ui: &mut Ui, r: Rect, (wide, high): (f32, f32), f: impl FnOnce(&mut Ui, Rect)) {
    let k = (r.h / high).min(1.0).min(if wide > 0.0 { r.w / wide } else { 1.0 });
    ui.g.push_move(moved(r.x, r.y));
    ui.g.push_move(scaled(k, 0.0, 0.0));
    f(ui, rect(0.0, 0.0, r.w / k, r.h / k));
    ui.g.pop_move();
    ui.g.pop_move();
}

// ---------------------------------------------------------------- covers

/// Covers of mixes and playlists that aren't anybody's: which of Yield's they have, its hue, and their name.
const COVERS: [(usize, u32, &str); 7] = [(0, 212, "Late night"), (1, 318, "Party"), (4, 38, "On the road"), (5, 262, "Focus"), (6, 158, "Favorites"), (7, 14, "Evenings"), (3, 186, "Workout")];
/// Genres as they're called where their cards come from.
const GENRES: [&str; 6] = ["Hip-Hop", "Rock", "Jazz", "Chill", "Pop", "Blues"];

impl Previews {
    /// A picture that's drawn, at the place called `k`. While another one is made there, this one stays.
    fn picture(&mut self, app: &mut App, ui: &mut Ui, k: Id, url: &str, r: Rect, radius: f32) {
        let (size, now) = (r.w.max(r.h), ui.now);
        let new = app.images.get(&ui.g, url, size).is_some();
        let e = self.turns.entry(k).or_default();
        if new && e.now != url {
            *e = Turn { before: Some(std::mem::replace(&mut e.now, url.into())).filter(|b| !b.is_empty()), now: std::mem::take(&mut e.now), since: now };
            e.now = url.into();
        }
        let u = ease_out(((now - e.since) / TURN) as f32);
        if u < 1.0 {
            ui.busy = true;
        }
        let all = [(e.before.clone().filter(|_| u < 1.0), 1.0), (Some(e.now.clone()).filter(|n| !n.is_empty()), u)];
        if all[0].0.is_none() && u < 1.0 || all[1].0.is_none() {
            ui.note(r, radius, r.h * 0.34);
        }
        for (url, o) in all {
            if let Some((img, _)) = url.and_then(|u| app.images.get(&ui.g, &u, size)) {
                ui.g.image(&img, r, radius, o);
            }
        }
    }

    fn covers(&mut self, app: &mut App, ui: &mut Ui, r: Rect, part: &str) {
        let (pad, gap) = (18.0, 12.0);
        let (least, most, shape) = if part == "genres" { (3.0, 5.0, 1.6) } else { (5.0, 7.0, 1.0) };
        // As many as fit when they're as high as there's room for.
        let n = ((r.w - 2.0 * pad + gap) / ((r.h - 2.0 * pad) * shape + gap)).floor().clamp(least, most);
        let w = ((r.w - 2.0 * pad - gap * (n - 1.0)) / n).min((r.h - 2.0 * pad) * shape);
        let x = r.mid().0 - (n * (w + gap) - gap) / 2.0;
        // In a high shape they're in two rows, or three.
        let stacked = r.w < r.h * 2.0;
        let (across, down) = if shape > 1.0 { (2, 3) } else { (2, 2) };
        let n = if stacked { (across * down) as f32 } else { n };
        let cell = ((r.w - 2.0 * pad - gap * (across - 1) as f32) / across as f32).min((r.h - 2.0 * pad - gap * (down - 1) as f32) / down as f32 * shape);
        let (left, top) = (r.mid().0 - (across as f32 * (cell + gap) - gap) / 2.0, r.mid().1 - (down as f32 * (cell / shape + gap) - gap) / 2.0);
        let at = |i: usize| if stacked {
            rect(left + (i % across) as f32 * (cell + gap), top + (i / across) as f32 * (cell / shape + gap), cell, cell / shape)
        } else {
            rect(x + i as f32 * (w + gap), r.mid().1 - w / shape / 2.0, w, w / shape)
        };
        let mood = app.mood_hue();
        let dots = |on: bool| u8::from(on);
        let names = |ui: &mut Ui, on: bool, c: Rect, f: &mut dyn FnMut(&mut Ui, Rect)| {
            let o = ui.glide(id(("preview names", part)), if on { 1.0 } else { 0.0 }, 240.0);
            if o > 0.01 {
                ui.g.push_round(c, 12.0, o);
                f(ui, c);
                ui.g.pop_layer();
            }
        };
        match part {
            "genres" => for (i, name) in GENRES.iter().take(n as usize).enumerate() {
                let url = app.tile_picture(&format!("genre:{name}"));
                self.picture(app, ui, id((part, i)), &url, at(i), 12.0);
                names(ui, app.set.genre_names, at(i), &mut |ui, c| screens::card_words(ui, name, c));
            },
            "corner" => for (i, (style, hue, _)) in COVERS.iter().take(n as usize).enumerate() {
                let from = [Service::Spotify, Service::Apple, Service::YouTube, Service::SoundCloud, Service::Deezer, Service::Amazon][i % 6];
                let url = format!("wave:{style}:{hue}:0");
                self.picture(app, ui, id((part, i)), &url, at(i), 12.0);
                let o = ui.glide(id("preview corner"), if app.set.service_corner { 1.0 } else { 0.0 }, 240.0);
                if o > 0.01 {
                    ui.g.push_opacity(at(i), o);
                    screens::service_corner(app, ui, from, Some(&url), at(i), 12.0);
                    ui.g.pop_layer();
                }
            },
            "lists" => for (i, (style, hue, name)) in COVERS.iter().take(n as usize).enumerate() {
                let hue = if app.set.list_dynamic { mood } else { *hue as f32 };
                let url = format!("wave:{style}:{hue}:{}", dots(app.set.list_dots));
                self.picture(app, ui, id((part, i)), &url, at(i), 12.0);
                names(ui, app.set.list_names, at(i), &mut |ui, c| presets::name_on(app, ui, t(name), c));
            },
            _ => {
                // Their own mixes, and made-up ones as long as there aren't enough.
                let own: Vec<(String, String)> = app.home.sections.iter().flat_map(|s| &s.items).filter(|i| i.kind == TileKind::Mix).filter_map(|i| Some((i.image.clone()?, i.cover_text.clone()))).take(n as usize).collect();
                for (i, (style, hue, name)) in COVERS.iter().take(n as usize).enumerate() {
                    let mine = own.get(i).cloned();
                    let url = match &mine {
                        Some((image, _)) => app.tile_picture(image),
                        None if app.set.mix_own && app.set.mix_image.is_some() => app.tile_picture(&format!("dots:{hue}|")),
                        None => format!("wave:{style}:{}:{}", if app.set.mix_dynamic { mood } else { *hue as f32 }, dots(app.set.mix_dots)),
                    };
                    self.picture(app, ui, id((part, i)), &url, at(i), 12.0);
                    names(ui, app.set.mix_names, at(i), &mut |ui, c| match &mine {
                        Some((_, words)) => screens::mix_words(ui, words, c),
                        None => presets::name_on(app, ui, t(name), c),
                    });
                }
            }
        }
    }

    // ---------------------------------------------------------------- icons and the logo

    /// Every place with icons as it looks now, all of them at once: the one that's being set is marked.
    fn icons(&mut self, app: &mut App, ui: &mut Ui, r: Rect, part: &str) {
        let stacked = r.w < r.h * 2.0;
        fitted_in(ui, r, if stacked { (344.0, 280.0) } else { (0.0, 142.0) }, |ui, r| {
            let (gap, edge) = (8.0, 8.0);
            let r = r.inset(edge);
            let high = (r.h - gap) / 2.0;
            let (one, two) = (high * 1.5, ((r.w - gap) * 0.57).round());
            let low = r.y + high + gap;
            let row = (r.h - 3.0 * gap) / 4.0;
            let line = |n: f32| rect(r.x, r.y + n * (row + gap), r.w, row);
            let places = if stacked { [line(0.0), line(1.0), line(2.0), line(3.0)] } else {
                [rect(r.x, r.y, one, high), rect(r.x + one + gap, r.y, r.w - one - gap, high), rect(r.x, low, two, high), rect(r.x + two + gap, low, r.w - two - gap, high)]
            };
            for (name, b) in ["logo", "side", "play", "right"].into_iter().zip(places) {
                match name {
                    "logo" => logo::draw_now(app, ui, b.mid()),
                    "side" => sidebar::strip(app, ui, b, false),
                    "play" => bar::strip(app, ui, b),
                    _ => sidebar::strip(app, ui, b, true),
                }
                let on = ui.glide(id(("preview tile", name)), if part == name { 1.0 } else { 0.0 }, 220.0);
                let c = ui.p.text.alpha(0.10).mix(ui.p.accent, on);
                ui.g.edge(b, 11.0, 1.0 + 0.8 * on, c);
            }
        });
    }

    // ---------------------------------------------------------------- the look

    /// Songs in a list, the second one playing.
    fn marks(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let p = ui.p;
        fitted(ui, r, 172.0, |ui, r| {
            let r = if r.w > r.h * 2.0 { r } else { rect(r.x, r.mid().1 - 98.0, r.w, 196.0) };
            let row = (r.h - 16.0) / 3.0;
            for n in 0..3 {
                let (s, b) = (picture::song(n + 1), rect(r.x + 8.0, r.y + 8.0 + n as f32 * row, r.w - 16.0, row));
                let on = n == 1;
                if on {
                    ui.g.fill(b, 12.0, p.raised);
                }
                let mid = b.mid().1;
                let num = rect(b.x + 12.0, b.y, 26.0, b.h);
                if on {
                    // (The sound in it is made up too: it has a pulse of its own.)
                    let (real, was) = (std::mem::replace(&mut app.pulse, std::mem::take(&mut self.pulse)), std::mem::replace(&mut app.pretend, true));
                    waves::playing(app, ui, num, p.accent);
                    app.pretend = was;
                    self.pulse = std::mem::replace(&mut app.pulse, real);
                } else {
                    ui.g.text_mid(&(n + 1).to_string(), num, &Font::new(13.0, 500).center().of(Text::Details), p.subtle);
                }
                presets::cover(app, ui, s.image_url.as_deref().unwrap_or(""), rect(b.x + 52.0, mid - 20.0, 40.0, 40.0), 8.0);
                ui.g.text(&s.title, rect(b.x + 106.0, mid - 20.0, 300.0, 20.0), &Font::new(14.0, 700).of(Text::Songs), if on { p.accent } else { p.text });
                ui.g.text(&s.artist, rect(b.x + 106.0, mid, 300.0, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
                ui.g.text_mid(["3:34", "2:58", "4:12"][n], rect(b.right() - 86.0, b.y, 70.0, b.h), &Font::new(12.5, 500).right().of(Text::Details), p.subtle);
            }
        });
    }

    /// The Library in its order, as a grid or as a list: everything goes from one place to the other.
    fn library(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let p = ui.p;
        // (Where each of them is in somebody's own order, and in the order they came in.)
        const NEWEST: [usize; 6] = [3, 0, 5, 1, 4, 2];
        let mut order: Vec<usize> = (0..6).collect();
        match app.set.library_order.as_str() {
            "az" => order.sort_by_key(|i| t(COVERS[*i].2).to_lowercase()),
            "added" => order.sort_by_key(|i| NEWEST[*i]),
            _ => {}
        }
        let (wide, r) = (r.w > r.h * 2.0, if r.w > r.h * 2.0 { r } else { rect(r.x, r.mid().1 - r.w * 0.2, r.w, r.w * 0.4) });
        fitted_in(ui, r, (if wide { 0.0 } else { 520.0 }, 152.0), |ui, r| {
            let l = ui.glide(id("preview list"), if app.set.library_list { 1.0 } else { 0.0 }, 380.0);
            let across = (r.w - 32.0 + 12.0) / 6.0;
            let side = (across - 12.0).min(r.h - 50.0);
            let row = (r.h - 20.0) / 3.0;
            for (i, (style, hue, name)) in COVERS.iter().take(6).enumerate() {
                let at = order.iter().position(|o| *o == i).unwrap_or(i);
                let k = id(("preview library", i));
                let n = |ui: &mut Ui, k: Id, v: usize| ui.glide(k, v as f32, 420.0);
                // A place in the grid and one in the list, and how far it is from the first to the second.
                let (gx, lx, ly) = (n(ui, k, at), n(ui, k ^ 1, at / 3), n(ui, k ^ 2, at % 3));
                let grid = rect(r.x + 16.0 + gx * across + (across - 12.0 - side) / 2.0, r.y + (r.h - side - 28.0) / 2.0, side, side);
                let small = (row - 10.0).min(40.0);
                let list = rect(r.x + 18.0 + lx * (r.w - 24.0) / 2.0, r.y + 10.0 + ly * row + (row - small) / 2.0, small, small);
                let m = |a: f32, b: f32| a + (b - a) * l;
                let c = rect(m(grid.x, list.x), m(grid.y, list.y), m(grid.w, list.w), m(grid.h, list.h));
                let url = format!("wave:{style}:{hue}:0");
                self.picture(app, ui, id(("library", i)), &url, c, 10.0 - 2.0 * l);
                let f = Font::new(13.0, 600).of(Text::Songs);
                if l < 0.99 {
                    ui.g.text(t(name), rect(grid.x + 1.0, c.bottom() + 8.0, side, 18.0), &f, p.text.fade(1.0 - (l * 3.0).min(1.0)));
                }
                if l > 0.01 {
                    let o = ((l - 0.5) * 2.0).max(0.0);
                    ui.g.text(t(name), rect(c.right() + 12.0, c.mid().1 - 18.0, 200.0, 18.0), &f, p.text.fade(o));
                    ui.g.text(&tf("{0} songs", &[&(12 + 9 * i)]), rect(c.right() + 12.0, c.mid().1 + 1.0, 200.0, 17.0), &Font::new(11.5, 500).of(Text::Details), p.subtle.fade(o));
                }
            }
        });
    }

    /// Yield with the config the pointer is on, or as it's set.
    fn config(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let now = app.set.clone();
        let (name, set) = self.config.as_ref().map_or_else(|| (t("Current settings").to_string(), Box::new(now)), |c| c.clone());
        if self.shown.as_ref().is_some_and(|s| s.0 != name) {
            (self.last, self.turned) = (self.shown.take().map(|s| s.1), ui.now);
        }
        self.shown = Some((name.clone(), set.clone()));
        let u = ease_out(((ui.now - self.turned) / TURN) as f32);
        if let Some(last) = self.last.clone().filter(|_| u < 1.0) {
            ui.busy = true;
            let tall = whole(ui, r, &last, "last");
            picture::window(app, ui, r, (tall, ROUND, true), &last, self.time, "preview last");
            ui.g.push_opacity(r, u);
        }
        let tall = whole(ui, r, &set, "config");
        picture::window(app, ui, r, (tall, ROUND, true), &set, self.time, "preview config");
        if self.last.is_some() && u < 1.0 {
            ui.g.pop_layer();
        } else {
            self.last = None;
        }
        // Whose it is, on a plate that can be read on any of them.
        let f = Font::new(12.0, 600);
        let w = ui.g.measure(&name, &f, 260.0).0 + 22.0;
        let b = rect(r.right() - w - 12.0, r.y + r.h * 0.17, w, 26.0);
        ui.g.fill(b, 9.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.62));
        ui.g.text_mid(&name, rect(b.x + 11.0, b.y, w - 20.0, b.h), &f, white(0.95));
    }

    // ---------------------------------------------------------------- the player and the miniplayer

    fn player(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let p = ui.p;
        let high = ui.glide(id("preview bar"), bar::high(&app.set), 160.0);
        // As wide as in a window that isn't large. For its words larger than that: the end of it isn't there, then.
        let k = if self.page == "fonts" { 1.3 } else { ((r.w - 28.0) / 940.0).min((r.h - 20.0) / 122.0) };
        let b = rect(0.0, 0.0, ((r.w - 28.0) / k).max(940.0), high);
        ui.g.push_move(moved(r.x + 14.0, r.mid().1 - high * k / 2.0));
        ui.g.push_move(scaled(k, 0.0, 0.0));
        ui.g.fill(b.inset(1.0), 15.0, p.bar);
        ui.pane_edge(b, 16.0);
        picture::playing(app, ui, b, self.time);
        ui.g.edge(b, 16.0, 1.0, p.text.alpha(0.08));
        ui.g.pop_move();
        ui.g.pop_move();
    }

    /// The miniplayer itself, over something like a desktop.
    fn miniplayer(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let p = ui.p;
        ui.g.fill_fade(r, 0.0, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, p.accent.alpha(1.0).mix(Color::hex(0xFF4A5568), 0.72)), (1.0, p.accent.alpha(1.0).mix(Color::hex(0xFF1B1E26), 0.86))]);
        let least = mini::least(app.set.mini_style == "small");
        let (w, h) = (app.set.mini_width.clamp(least.0, mini::MOST.0) as f32, app.set.mini_height.clamp(least.1, mini::MOST.1) as f32);
        // It makes room for its lyrics as the real one does.
        self.mini.room = self.mini.want;
        self.mini.over = r.has(ui.mouse.0, ui.mouse.1);
        let high = h + self.mini.room;
        let k = ((r.h - 28.0) / high).min((r.w - 60.0) / w).min(1.0);
        let k = ui.glide(id("preview mini"), k, 260.0);
        self.sing_in(app, None);
        let was = (ui.p, ui.dark, ui.w, ui.h, std::mem::replace(&mut ui.mouse, (-1.0, -1.0)), ui.g.live.len());
        (ui.w, ui.h) = (w, high);
        ui.g.push_move(moved((r.mid().0 - w * k / 2.0).round(), (r.mid().1 - high * k / 2.0).round()));
        ui.g.push_move(scaled(k, 0.0, 0.0));
        let song = if app.current.is_none() { Some(picture::song(0)) } else { None };
        let (at, mini) = (self.moment(ui), &mut self.mini);
        app.on_stage(song, &mut self.song, at, |app| mini::draw(app, ui, mini));
        ui.g.pop_move();
        ui.g.pop_move();
        ui.g.live.truncate(was.5);
        (ui.p, ui.dark, ui.w, ui.h, ui.mouse) = (was.0, was.1, was.2, was.3, was.4);
    }

    // ---------------------------------------------------------------- lyrics

    /// How far the lyrics are, and whether they go on.
    fn moment(&self, ui: &Ui) -> (f64, bool) {
        (0.6 + self.time as f64 % (LINE * SONG[0].1.split('/').count() as f64), ui.rest() < PATIENT)
    }

    /// Lyrics that were made up for this, with a translation if that's on.
    fn sing_in(&mut self, app: &App, to: Option<&str>) {
        let to = to.filter(|_| app.set.translate_lyrics).unwrap_or("");
        if self.sung_in.as_deref() == Some(to) {
            return;
        }
        let read = |code: &str| SONG.iter().find(|s| s.0 == code).map_or(vec![], |s| s.1.split('/').collect::<Vec<_>>());
        // (To English they're translated from Spanish.)
        let (lines, others) = (read(if to == "en" { "es" } else { "en" }), read(to));
        let lines = lines.iter().enumerate().map(|(n, text)| {
            let from = 0.6 + n as f64 * LINE;
            let words: Vec<&str> = text.split(' ').collect();
            let each = (LINE - 0.7) / words.len() as f64;
            let words = words.iter().enumerate().map(|(i, w)| Word { text: format!("{w} "), start: from + i as f64 * each, end: from + (i + 1) as f64 * each, row: false }).collect();
            Line { time: Some(from), end: from + LINE, text: text.to_string(), words, word_timed: true, ..Default::default() }
        }).collect();
        let mut lines = lyrics::ready(lines);
        for (l, other) in lines.iter_mut().zip(others) {
            l.translation = other.into();
        }
        self.song = vec![Lyrics { from: String::new(), kind: 0, lines }];
        self.sung_in = Some(to.into());
        (self.side, self.big) = Default::default();
    }

    fn lyrics(&mut self, app: &mut App, ui: &mut Ui, r: Rect, cinema: bool) {
        let to = app.set.translate_to.clone();
        self.sing_in(app, Some(&to));
        let was = ui.p;
        if cinema {
            // (It's dark there, whatever the rest is.)
            ui.p = ui.dark;
            if was.light || was.glass {
                ui.g.fill(r, 0.0, Color::hex(0xFF101014).alpha(if was.light { 1.0 } else { 0.45 }));
            }
        }
        let k = if cinema { 0.52 } else { 0.72 };
        let view = rect(0.0, 0.0, (r.w - 52.0) / k, r.h / k);
        ui.g.push_fade(r, false, 26.0, 40.0);
        ui.g.push_move(moved(r.x + 26.0, r.y));
        ui.g.push_move(scaled(k, 0.0, 0.0));
        let at = self.moment(ui);
        let v = if cinema { &mut self.big } else { &mut self.side };
        v.picture = true;
        app.on_stage(Some(picture::song(0)), &mut self.song, at, |app| v.draw(app, ui, view, cinema));
        ui.g.pop_move();
        ui.g.pop_move();
        ui.g.pop_layer();
        ui.p = was;
    }

    // ---------------------------------------------------------------- Discord

    /// What others see there: next to the name, and on the profile.
    fn discord(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let (time, s) = (self.time, app.set.clone());
        fitted_in(ui, r, (560.0, 172.0), |ui, r| {
            let on = ui.glide(id("preview discord"), if s.discord_rpc { 1.0 } else { 0.25 }, 260.0);
            let pop = |ui: &mut Ui, what: &str, there: bool| ui.glide(id(("preview discord", what)), if there { 1.0 } else { 0.0 }, 240.0);
            let real = app.current.clone();
            let song: Song = real.clone().unwrap_or_else(|| picture::song(0));
            let (dark, plate) = (Color::hex(0xFF1A1B1E), Color::hex(0xFF26272B));
            let green = Color::hex(0xFF35C46A);
            let left = (r.w * 0.36).min(250.0);
            // Among the members: the picture, round as everywhere there, and what's said next to the name.
            let who = app.discord_account.clone();
            let a = rect(r.x + 14.0, r.y + 14.0, left - 14.0, r.h - 28.0);
            ui.g.fill(a, 12.0, dark);
            let row = rect(a.x + 8.0, a.mid().1 - 28.0, a.w - 16.0, 56.0);
            ui.g.fill(row, 9.0, plate);
            let face = rect(row.x + 10.0, row.y + 10.0, 36.0, 36.0);
            match &who {
                Some(w) => screens::cover(app, ui, Some(&w.picture), face, 18.0),
                None => {
                    ui.g.circle(face.mid().0, face.mid().1, 18.0, Color::hex(0xFF5865F2));
                    ui.g.icon(&icons::DISCORD, face, 19.0, white(1.0));
                }
            }
            ui.g.circle(face.right() - 4.5, face.bottom() - 4.5, 7.5, plate);
            ui.g.circle(face.right() - 4.5, face.bottom() - 4.5, 4.8, green);
            let what = match s.discord_status.as_str() {
                "song" if s.discord_show_song => song.title.clone(),
                "artist" if s.discord_show_song => song.artist.clone(),
                _ => "Yield".into(),
            };
            let x = face.right() + 11.0;
            let room = row.right() - x - 8.0;
            ui.g.text(who.as_ref().map_or(t("You"), |w| &w.name), rect(x, row.y + 9.0, room, 19.0), &Font::new(14.0, 700), white(0.95));
            ui.g.text(&tf("Listening to {0}", &[&what]), rect(x, row.y + 29.0, room, 17.0), &Font::new(12.0, 500), white(0.62 * ((on - 0.25) / 0.75).clamp(0.0, 1.0)));

            // On the profile.
            let c = rect(a.right() + 12.0, a.y, r.right() - 14.0 - a.right() - 12.0, a.h);
            ui.g.push_opacity(c, on);
            ui.g.fill(c, 12.0, dark);
            ui.g.text(&tf("Listening to {0}", &[&"Yield"]), rect(c.x + 14.0, c.y + 9.0, 300.0, 16.0), &Font::new(11.5, 700), white(0.72));
            let b = rect(c.x + 14.0, c.y + 32.0, 66.0, 66.0);
            let cover = pop(ui, "cover", s.discord_show_cover && s.discord_show_song);
            let ours = |ui: &mut Ui, b: Rect, round: f32| {
                ui.g.fill(b, round, Color::hex(0xFF060606));
                ui.g.mark(b.center(b.w * 0.56, b.w * 0.515), white(1.0));
            };
            ours(ui, b, 9.0);
            if cover > 0.01 {
                ui.g.push_opacity(b, cover);
                match real {
                    Some(_) => screens::song_cover(app, ui, &song, b, 9.0),
                    None => presets::cover(app, ui, links::cover(&song).as_deref().unwrap_or(""), b, 9.0),
                }
                ui.g.pop_layer();
                // In its corner, round: whoever plays, or Yield.
                let small = rect(b.right() - 19.0, b.bottom() - 19.0, 25.0, 25.0);
                ui.g.push_opacity(small.inset(-3.0), cover);
                ui.g.circle(small.mid().0, small.mid().1, 15.0, dark);
                ours(ui, small, 12.5);
                let artist = pop(ui, "artist", s.discord_show_artist);
                if artist > 0.01 {
                    ui.g.push_opacity(small, artist);
                    let name = song.everyone().first().map_or(String::new(), |a| a.name.clone());
                    match app.current.is_some().then(|| app.face(&name)).flatten() {
                        Some(url) => screens::cover(app, ui, Some(&url), small, 12.5),
                        None => presets::cover(app, ui, "wave:7:24|", small, 12.5),
                    }
                    ui.g.pop_layer();
                }
                ui.g.pop_layer();
            }
            let x = b.right() + 18.0;
            let room = c.right() - x - 14.0;
            let words = pop(ui, "song", s.discord_show_song);
            let album = pop(ui, "album", s.discord_show_album && s.discord_show_song && !song.album.is_empty());
            let line = pop(ui, "progress", s.discord_show_progress);
            // What's there stands in the middle of the cover's height.
            let high = 39.0 * words + 18.0 * album + 19.0 * line;
            let mut y = b.mid().1 - high / 2.0;
            ui.g.text(&song.title, rect(x, y, room, 19.0), &Font::new(14.0, 700), white(0.95 * words));
            ui.g.text(&song.artist, rect(x, y + 20.0, room, 17.0), &Font::new(12.0, 500), white(0.75 * words));
            y += 39.0 * words;
            ui.g.text(&song.album, rect(x, y, room, 17.0), &Font::new(12.0, 500), white(0.75 * album));
            y += 18.0 * album + 5.0;
            let long = if song.duration > 1.0 { song.duration } else { 214.0 };
            let at = (long * 0.27 + time as f64) % long;
            let f = Font::new(10.5, 500);
            let track = rect(x + 34.0, y + 5.5, (room - 68.0).max(1.0), 3.0);
            ui.g.text(&clock(at), rect(x, y, 34.0, 14.0), &f, white(0.75 * line));
            ui.g.text(&clock(long), rect(track.right(), y, 34.0, 14.0), &f.right(), white(0.75 * line));
            ui.g.fill(track, 1.5, white(0.2 * line));
            ui.g.fill(rect(track.x, track.y, track.w * (at / long) as f32, 3.0), 1.5, white(0.95 * line));
            // Its two buttons, in the words Discord is told.
            let both = pop(ui, "buttons", s.discord_buttons);
            if both > 0.01 {
                let first = pop(ui, "first", s.discord_show_song);
                let w = c.w - 28.0;
                let y = c.bottom() - 34.0;
                let half = (w - 8.0) / 2.0;
                for (name, r, o) in [("Play this song", rect(c.x + 14.0, y, half, 25.0), first), ("Get Yield", rect(c.x + 14.0 + (half + 8.0) * first, y, w - (half + 8.0) * first, 25.0), 1.0)] {
                    ui.g.fill(r, 7.0, Color::hex(0xFF3A3B41).fade(both * o));
                    ui.g.text_mid(name, r, &Font::new(11.5, 600).center(), white(0.92 * both * o));
                }
            }
            ui.g.pop_layer();
        });
    }
}

/// How long a line is sung.
const LINE: f64 = 2.9;
/// What's sung, in every language lyrics can be translated to.
const SONG: [(&str, &str); 7] = [
    ("en", "Lanterns over quiet water/Row until the morning finds us/Leave a light on by the harbor/Hum it back to me/Every window learns your name/And the tide keeps time"),
    ("de", "Laternen über stillem Wasser/Rudere, bis der Morgen uns findet/Lass ein Licht am Hafen an/Summ es mir zurück/Jedes Fenster lernt deinen Namen/Und die Flut hält den Takt"),
    ("es", "Faroles sobre el agua en calma/Rema hasta que nos halle la mañana/Deja una luz junto al puerto/Tararéamelo otra vez/Cada ventana aprende tu nombre/Y la marea lleva el compás"),
    ("fr", "Des lanternes sur l'eau calme/Rame jusqu'à ce que le matin nous trouve/Laisse une lumière près du port/Fredonne-le-moi encore/Chaque fenêtre apprend ton nom/Et la marée bat la mesure"),
    ("it", "Lanterne sull'acqua quieta/Rema finché il mattino non ci trova/Lascia una luce accesa al porto/Canticchiamelo di nuovo/Ogni finestra impara il tuo nome/E la marea tiene il tempo"),
    ("pt", "Lanternas sobre a água calma/Reme até a manhã nos encontrar/Deixe uma luz acesa no porto/Cantarole de volta para mim/Cada janela aprende o seu nome/E a maré marca o compasso"),
    ("ru", "Фонари над тихою водой/Греби, пока нас утро не найдёт/Оставь огонь гореть у пристани/Напой мне это снова/Каждое окно узнаёт твоё имя/И прилив отбивает такт"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_whole_song() {
        for (code, name, _) in crate::lang::LANGUAGES {
            let lines = SONG.iter().find(|s| s.0 == code).map(|s| s.1.split('/').count());
            assert_eq!(lines, Some(6), "{name}");
        }
    }

    #[test]
    fn it_shows_what_the_pointer_is_on() {
        let mut ui = Ui::new(Gfx::new().expect("graphics"));
        let view = rect(0.0, 100.0, 600.0, 400.0);
        let parts = [("mixes", 110.0), ("lists", 300.0), ("genres", 700.0)];
        let mut v = Previews::default();
        ui.mouse = (-1.0, -1.0);
        v.follow(&ui, "covers", view, &parts);
        assert_eq!((v.page, v.part), ("covers", "mixes"));
        ui.mouse = (300.0, 350.0);
        v.follow(&ui, "covers", view, &parts);
        assert_eq!((v.part, v.before), ("lists", "mixes"));
        // Away from the settings it stays; scrolled out of sight, it's what's there now.
        ui.mouse = (300.0, 40.0);
        v.follow(&ui, "covers", view, &parts);
        assert_eq!(v.part, "lists");
        v.follow(&ui, "covers", view, &[("mixes", -700.0), ("lists", -500.0), ("genres", 90.0)]);
        assert_eq!(v.part, "genres");
        // A slider that's held doesn't change it, wherever the pointer goes.
        (ui.mouse, ui.is_down) = ((300.0, 120.0), true);
        v.follow(&ui, "covers", view, &parts);
        assert_eq!(v.part, "genres");
    }
}
