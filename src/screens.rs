// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What the window shows: the background, the sidebar, the pages, the player bar.

use crate::app::{App, Item, Overlay, Tone, View, WindowAction};
use crate::app::Settings;
use crate::gfx::*;
use crate::glass::{self, Shape};
use crate::icon_sets::{self, Inks};
use crate::icons::{self, Icon};
use crate::lang::{t, tf};
use crate::look::{self, palette};
use crate::lyric_view::LyricView;
use crate::model::*;
use crate::ui::{Cursor, Ui, id};
use crate::{links, logo, offline, overlays, sidebar, skeleton};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const TITLE: f32 = 46.0;
const ROW: f32 = skeleton::ROW;
const TILE: f32 = 184.0;
const TILE_H: f32 = 231.0;

struct Back {
    url: String,
    image: Image,
    /// Only made once it turns.
    turning: Option<Turning>,
    colors: [Color; 3],
    since: f64,
}

/// The same picture in stronger colors, and once more, soft and without a border; and how bright they are.
struct Turning {
    large: (Pixels, Image),
    soft: (Pixels, Image),
    light: f32,
}

impl Turning {
    fn of(g: &Gfx, blur: &Pixels) -> Option<Turning> {
        let (large, light) = crate::space::lively(blur);
        let soft = crate::space::soften(&large);
        let (a, b) = (g.upload(&large)?, g.upload(&soft)?);
        Some(Turning { large: (large, a), soft: (soft, b), light })
    }
}

impl Back {
    /// How much darker it has to be while it turns.
    fn veil(&self) -> f32 {
        self.turning.as_ref().map_or(0.0, |t| crate::space::veil(t.light))
    }

    /// The cover it's from. (Other colors taken from it make it another background.)
    fn cover(&self) -> &str {
        self.url.split(' ').next().unwrap_or_default()
    }
}

/// Halftone's light behind a page. It's see-through, so one laid over another would be too bright until the lower one goes:
/// the two are mixed into one picture instead, from what was last seen.
struct Wash {
    key: u64,
    from: Vec<u8>,
    to: Pixels,
    now: Vec<u8>,
    image: Image,
    since: f64,
    /// It's all the new one.
    there: bool,
}

/// What drawing remembers between frames.
#[derive(Default)]
pub struct Stage {
    back: Vec<Back>,
    wash: Option<Wash>,
    pub side: LyricView,
    pub big: LyricView,
    wave: Wave,
    library: (u64, Arc<Vec<LibItem>>),
    pub main: Rect,
    queue: crate::queue::QueueView,
    accent: Option<Color>,
    /// The cover's two colors, and a colorful logo's three.
    colors: Option<[Color; 5]>,
    /// The tiles' outlines while speed and effects are open, for where they were worked out.
    tiles: Option<(crate::outline::Corner, f32, Tiles)>,
    /// Where the mouse last went down, so a click next to speed and effects closes them once.
    pressed: (f32, f32),
    /// Which page showed last, and whether the one now was gone back to.
    page_at: usize,
    back_to: bool,
}

/// The page, and the side panel with the player bar and the tile between them: their insides and their edges.
struct Tiles {
    page: [Outline; 2],
    joined: [Outline; 2],
}

#[derive(Clone)]
pub struct LibItem {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub view: View,
    /// 0 playlists, 1 albums, 2 on this PC.
    pub group: u8,
    pub liked: bool,
    pub added: String,
    /// The service it came from.
    pub from: Option<crate::services::Service>,
    /// An album whose songs are made with AI, nearly all of them.
    pub ai: Option<crate::ai::Says>,
}

/// A mix's name on its cover, with the mark over it. "MIX|1" has a part on the left and one on the right.
pub fn mix_words(ui: &mut Ui, words: &str, c: Rect) {
    let k = c.w / 480.0;
    let white = Color::rgb(1.0, 1.0, 1.0);
    ui.g.mark(rect(c.x + 31.0 * k, c.y + 31.0 * k, 58.0 * k, 53.0 * k), white);
    let face = |size: f32| Font { display: true, stretch: 1.3, ..Font::new(size, 800) }.of(Text::Covers);
    let lines: Vec<&str> = words.split('\n').collect();
    let wide = lines.iter().map(|l| ui.g.measure(&l.replace('|', "  "), &face(100.0), 0.0).0).fold(1.0, f32::max);
    let size = match lines.len() { 1 => 115.0f32, 2 => 96.0, _ => 78.0 }.min(100.0 * 414.0 / wide);
    let f = face(size * k);
    // The last line stands on the bottom edge's margin; each is a little closer to the next than type usually is.
    let base = c.y + 445.0 * k;
    for (n, l) in lines.iter().rev().enumerate() {
        let y = base - n as f32 * size * 0.72 * 1.24 * k - size * 1.08 * k;
        let (a, b) = l.split_once('|').unwrap_or((l, ""));
        ui.g.text(a, rect(c.x + 31.0 * k, y, c.w, size * 1.5 * k), &f, white);
        if !b.is_empty() {
            let w = ui.g.measure(b, &f, 0.0).0;
            ui.g.text(b, rect(c.x + 449.0 * k - w, y, w + 4.0, size * 1.5 * k), &f, white);
        }
    }
}

/// A genre's name in big letters on its card.
pub fn card_words(ui: &mut Ui, title: &str, c: Rect) {
    let k = c.w / 528.0;
    let face = |size: f32| Font { display: true, stretch: 1.22, ..Font::new(size, 800) }.of(Text::Covers);
    let room = 460.0;
    let name = title.to_uppercase();
    let fits = |ui: &mut Ui, lines: &[String]| {
        let wide = lines.iter().map(|l| ui.g.measure(l, &face(100.0), 0.0).0).fold(1.0, f32::max);
        (100.0 * room / wide).min(60.0)
    };
    let shared = std::cell::RefCell::new(&mut *ui);
    let lines = crate::covers::break_lines(&name, 3, |l| fits(&mut shared.borrow_mut(), l));
    let size = fits(ui, &lines);
    let f = face(size * k);
    for (n, l) in lines.iter().rev().enumerate() {
        let y = c.y + (330.0 - 36.0 - n as f32 * size * 0.9 - size * 1.08) * k;
        ui.g.text(l, rect(c.x + 34.0 * k, y, c.w, size * 1.5 * k), &f, Color::rgb(1.0, 1.0, 1.0));
    }
}

pub fn cover(app: &mut App, ui: &mut Ui, url: Option<&str>, r: Rect, radius: f32) {
    if let Some(own) = url.filter(|u| u.starts_with("wave:")) {
        return crate::presets::cover(app, ui, own, r, radius);
    }
    let found = url.and_then(|u| app.images.get(&ui.g, u, r.w.max(r.h)));
    let shown = found.as_ref().map_or(0.0, |f| f.1);
    if shown < 1.0 {
        ui.note(r, radius, r.h * 0.34);
    }
    if let Some((img, o)) = found {
        ui.g.image(&img, r, radius, o);
        if o < 1.0 {
            ui.busy = true;
        }
    }
}

/// How much of a cover is there already. Its shadow comes with it: through what's shown until then, it would be seen.
pub fn cover_there(app: &mut App, ui: &Ui, url: Option<&str>, r: Rect) -> f32 {
    match url {
        Some(u) if u.starts_with("wave:") => 1.0,
        Some(u) => app.images.get(&ui.g, u, r.w.max(r.h)).map_or(0.0, |i| i.1),
        None => 0.0,
    }
}

pub fn song_cover(app: &mut App, ui: &mut Ui, s: &Song, r: Rect, radius: f32) {
    let url = links::cover(s);
    if url.is_none() {
        app.want_cover(s);
    }
    cover(app, ui, url.as_deref(), r, radius);
}

// ---------------------------------------------------------------- everything

pub fn draw(app: &mut App, ui: &mut Ui, st: &mut Stage) {
    ui.g.wear(&app.dress());
    let light = app.is_light();
    let halftone = app.set.halftone();
    let want = app.accent(light);
    let dark_want = if light { app.accent(false) } else { want };
    // The accent glides from one cover's to the next, and so do the cover's own colors.
    let part = 1.0 - (-ui.dt * 9.0).exp();
    let mut glide = |from: Color, want: Color| if (from.r - want.r).abs() + (from.g - want.g).abs() + (from.b - want.b).abs() < 0.01 { want } else { ui.busy = true; from.mix(want, part) };
    let accent = glide(st.accent.unwrap_or(want), want);
    st.accent = Some(accent);
    let ([a, b], [c, d, e]) = (app.dynamic(light), logo::three(want, light));
    let want = [a, b, c, d, e];
    let from = st.colors.unwrap_or(want);
    let [a, b, c, d, e] = std::array::from_fn(|n| glide(from[n], want[n]));
    st.colors = Some([a, b, c, d, e]);
    (ui.cover, ui.three) = ([a, b], [c, d, e]);
    ui.p = palette(halftone, light, accent);
    ui.dark = palette(halftone, false, if light { dark_want } else { accent });
    ui.glass.set = (!halftone).then(|| crate::glass::Set::of(&app.set));
    look::take(&app.set.cover_color, app.set.cover_colorful, app.set.cover_bright);
    let white = Color::rgb(1.0, 1.0, 1.0);
    ui.tint = if halftone {
        ui.p.floor.mix(accent, if light { 0.10 } else { 0.14 })
    } else {
        let under = app.plain_back().map(|c| c.0).or_else(|| app.mood().map(|m| m.a)).unwrap_or(Color::hex(0xFF26262C));
        if light { under.mix(white, 0.82) } else { under.mix(Color::hex(0xFF0A0A0E), 0.55) }
    };

    if app.tour.as_ref().is_some_and(|t| t.covers(ui.now)) {
        // Nothing else can be seen.
        ui.g.clear(ui.p.window);
        overlays::draw(app, ui, 0.0);
        app.images.tidy();
        return;
    }
    let cinema = ui.glide(id("cinema"), if app.cinema { 1.0 } else { 0.0 }, if app.cinema { 420.0 } else { 300.0 });
    let shade = ui.glide(id("overlay"), if app.overlay != Overlay::None { 1.0 } else { 0.0 }, 260.0);
    let tab = if cinema > 0.0 { crate::lyric_view::unfolded(app, ui) } else { 0.0 };
    let floats = shade > 0.0 || app.menu.is_some() || tab > 0.0;
    if floats {
        ui.g.scene_begin(ui.w, ui.h);
    }
    ui.g.clear(ui.p.window);
    let mouse = ui.mouse;
    if app.overlay != Overlay::None || app.menu.is_some() {
        ui.mouse = (-1.0, -1.0); // nothing under what's on top reacts
    }
    background(app, ui, st, cinema);
    if cinema < 1.0 {
        if cinema > 0.0 {
            ui.g.push_opacity(rect(0.0, 0.0, ui.w, ui.h), 1.0 - cinema);
        }
        shell(app, ui, st);
        if cinema > 0.0 {
            ui.g.pop_layer();
        }
    }
    if cinema > 0.0 {
        if app.cinema {
            ui.wall(rect(0.0, 0.0, ui.w, ui.h));
        }
        let p = ui.p;
        ui.p = in_cinema(app, ui);
        ui.g.push_opacity(rect(0.0, 0.0, ui.w, ui.h), cinema);
        ui.g.push_move(scaled(1.0 + if app.cinema { 0.04 } else { 0.03 } * (1.0 - cinema), ui.w / 2.0, ui.h / 2.0));
        if cinema < 1.0 {
            ui.stir(); // the buttons show at first
        }
        crate::lyric_view::cinema(app, ui, &mut st.big);
        ui.g.pop_move();
        ui.g.pop_layer();
        ui.p = p;
    }
    ui.mouse = mouse;
    if app.set.show_stats {
        stats(app, ui);
    }
    if floats {
        ui.g.scene_end();
    }
    if cinema > 0.0 {
        let (p, mouse) = (ui.p, ui.mouse);
        ui.p = in_cinema(app, ui);
        if app.overlay != Overlay::None || app.menu.is_some() {
            ui.mouse = (-1.0, -1.0);
        }
        crate::lyric_view::tab(app, ui, &mut st.big, cinema);
        (ui.p, ui.mouse) = (p, mouse);
    }
    overlays::draw(app, ui, shade);
    crate::fly::draw(app, ui);
    app.images.tidy();
    if let Some(s) = app.images.wait() {
        ui.later(s);
    }
}

/// The colors in Cinema. Halftone's are made for its own dark ground: while a cover turns behind them, or a video plays, they
/// are Liquid Glass's instead, buttons and all.
fn in_cinema(app: &App, ui: &Ui) -> look::Palette {
    ui.dark.toward(&palette(false, false, ui.dark.accent), app.over_picture)
}

fn background(app: &mut App, ui: &mut Ui, st: &mut Stage, cinema: f32) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    // (Until a new cover's colors are known it's still the last one's: what's drawn goes by the cover it's from.)
    let has = app.mood().is_some();
    let url = if has { app.mood_shown.clone() } else { app.backdrop_url().unwrap_or_default() };
    // (The same cover with other colors taken from it is another background.)
    let url = app.mood().map_or(url.clone(), |m| if m.taken == look::Taking::AS_IT_IS { url } else { format!("{url} {:?}", m.taken) });
    let halftone = app.set.halftone();
    if let Some(m) = app.mood() {
        if st.back.last().is_none_or(|b| b.url != url) {
            if let Some(image) = ui.g.upload(&m.blur) {
                let since = if st.back.is_empty() { ui.now - 10.0 } else { ui.now };
                st.back.push(Back { url: url.clone(), image, turning: None, colors: [m.a, m.c, m.b], since });
            }
        }
    }
    let now = ui.now;
    let fade = |since: f64, secs: f64| crate::ui::ease_out(((now - since) / secs) as f32);
    let part = |on: bool| if on { 1.0 } else { 0.0 };
    // Whether the cover turns in space behind the window, and behind cinema. Cinema has it in Halftone too, and in place of a
    // theme's two colors.
    let covers = !halftone && app.plain_back().is_none();
    let here = ui.glide(id("backdrop turns"), part(app.set.backdrop_motion && covers), 900.0);
    let there = ui.glide(id("cinema turns"), part(app.set.cinema_motion), 900.0) * cinema;
    let turns = if covers { here * (1.0 - cinema) + there } else { there };
    // (A video hides all of it.)
    let hidden = cinema >= 1.0 && app.set.cinema_video && app.video.seen >= 1.0;
    let time = if turns > 0.0 && !hidden { turning(app, ui) } else { 0.0 };
    if halftone {
        let p = if cinema > 0.5 { ui.dark } else { ui.p };
        ui.g.fill(all, 0.0, p.window);
        // The cover in the accent color, fading down the page.
        let key = id((&url, st.back.last().map(|b| b.url.clone()), look::hex_of(app.accent(ui.p.light)), ui.p.light));
        if st.wash.as_ref().is_none_or(|w| w.key != key) {
            let (accent, light) = (app.accent(ui.p.light), ui.p.light);
            let to = look::wash(app.mood(), accent, light);
            if let Some(image) = ui.g.upload(&to) {
                let seen = st.wash.take().map(|w| w.now);
                let there = seen.is_none();
                let from = seen.unwrap_or_default();
                st.wash = Some(Wash { key, now: if there { to.data.clone() } else { from.clone() }, from, to, image, since: now, there });
            }
        }
        if let Some(w) = st.wash.as_mut().filter(|w| !w.there) {
            let o = fade(w.since, 0.8);
            w.there = o >= 1.0;
            w.now = w.from.iter().zip(&w.to.data).map(|(a, b)| (*a as f32 + (*b as f32 - *a as f32) * o).round() as u8).collect();
            if let Some(i) = ui.g.upload(&Pixels { data: w.now.clone(), w: w.to.w, h: w.to.h }) {
                w.image = i;
            }
            ui.busy = true;
        }
        if cinema > 0.0 && there < 1.0 {
            if let Some(w) = &st.wash {
                ui.g.image_smooth(&w.image, all, cinema * 0.7);
            }
        }
    } else if st.back.is_empty() {
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, Color::hex(0xFF26262C)), (0.5, Color::hex(0xFF1C1C21)), (1.0, Color::hex(0xFF141418))]);
    }
    if let (Some((a, b)), false) = (app.plain_back(), halftone) {
        let (a, b) = if ui.p.light { (a.mix(Color::hex(0xFFFFFFFF), 0.58), b.mix(Color::hex(0xFFFFFFFF), 0.74)) } else { (a, b) };
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, a), (1.0, b)]);
        let d = (100.0 - app.set.backdrop_brightness as f32) / 100.0;
        ui.g.fill(all, 0.0, if ui.p.light { Color::hex(0xFFFCFCFE).alpha(0.25 * (1.0 - d)) } else { Color::rgb(0.0, 0.0, 0.0).alpha(0.4 * d) });
    } else if covers && !hidden {
        let light = ui.p.light && cinema < 0.5;
        covers_behind(app, ui, st, turns, time, light, (app.set.backdrop_tint, app.set.backdrop_brightness));
    }
    if !covers && there > 0.0 && !hidden {
        // (How strong its tint is and how bright it is belongs to Liquid Glass: here nobody could see where that's set.)
        ui.g.push_opacity(all, there);
        covers_behind(app, ui, st, 1.0, time, false, (50.0, 50.0));
        ui.g.pop_layer();
    }
    // (All that's made of glass is gone behind cinema.)
    if halftone || cinema >= 1.0 { ui.glass.forget() } else { glass_ground(app, ui, st, turns, time) }
    app.over_picture = if halftone { there } else { 0.0 };
    app.cover_turns = there;
    if cinema > 0.0 && app.set.cinema_video {
        if let Some(s) = app.now_song() {
            let mut video = std::mem::take(&mut app.video);
            video.draw(ui, &s, app.position(), app.playing(), app.set.cinema_video_blur, cinema);
            app.video = video;
            app.over_picture = app.over_picture.max(app.video.seen);
            if app.playing() && app.now_length() - app.position() < 40.0 {
                if let Some((next, ..)) = app.coming(1).pop() {
                    crate::video::look_ahead(&next);
                }
            }
        }
    } else {
        app.video.close();
    }
    // Once the newest has faded in, the ones under it go.
    if st.back.len() > 1 {
        ui.busy = true;
        if st.back.last().is_some_and(|b| now - b.since > 0.85) {
            st.back.drain(..st.back.len() - 1);
        }
    }
}

/// What time it is for a background that turns: it goes on in as many steps a second as that's set to, and asks for the next.
fn turning(app: &App, ui: &mut Ui) -> f64 {
    let step = 1.0 / app.set.backdrop_motion_fps.clamp(5.0, 120.0);
    let time = (ui.now / step).floor() * step;
    ui.later((time + step - ui.now).max(0.001));
    time
}

/// How large one that stands still is, and where.
fn still(ui: &Ui) -> Rect {
    let r = rect(0.0, 0.0, ui.w, ui.h).inset(-60.0);
    let side = r.w.max(r.h);
    rect(r.x, r.y, side, side)
}

/// The covers behind everything, tinted and lit that much (in percent): standing still, or turning in space. `turns` is how
/// much of that is there, `time` when it is. One that turns has stronger colors, less tint and less shade over it, and is
/// only as dark as it has to be: or nobody would see it turn.
fn covers_behind(app: &App, ui: &mut Ui, st: &mut Stage, turns: f32, time: f64, light: bool, (tint, bright): (f64, f64)) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    let (tint, bright) = (tint as f32 / 100.0 * (1.0 - LESS_TINT * turns), bright as f32);
    let (still, hung) = (still(ui), crate::space::hung((ui.w, ui.h), time));
    let d = ((100.0 - bright) / 50.0).clamp(0.0, 1.0);
    let black = |a: f32| Color::rgb(0.0, 0.0, 0.0).alpha(a);
    for b in &mut st.back {
        let o = crate::ui::ease_out(((ui.now - b.since) / 0.8) as f32);
        if turns < 1.0 {
            ui.g.image_smooth(&b.image, still, o);
        }
        if turns > 0.0 {
            if b.turning.is_none() {
                let mood = app.moods.get(b.cover()).and_then(|m| m.as_ref());
                b.turning = mood.and_then(|m| Turning::of(&ui.g, &m.blur));
            }
            for (soft, seen, much) in &hung {
                // (Until its colors are here, or if they're gone already, it's the plain one.)
                let image = match &b.turning {
                    Some(t) => Some(if *soft { &t.soft.1 } else { &t.large.1 }),
                    None => (!soft).then_some(&b.image),
                };
                if let Some(i) = image {
                    ui.g.image_in_space(i, seen, *soft, much * o * turns);
                }
            }
        }
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, b.colors[0].alpha(tint * o)), (0.5, b.colors[1].alpha(tint * o)), (1.0, b.colors[2].alpha(tint * o))]);
        if !light {
            ui.g.fill(all, 0.0, black(b.veil() * d * turns * o));
        }
    }
    if light {
        ui.g.fill(all, 0.0, Color::hex(0xFFFCFCFE).alpha((0.6 + (bright - 50.0) / 50.0 * 0.3).clamp(0.3, 0.9)));
    } else {
        let d = d * (1.0 - LESS_SHADE * turns);
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (0.0, ui.h), &[(0.0, black(0.08 * d)), (0.5, black(0.18 * d)), (1.0, black(0.42 * d))]);
        if bright < 50.0 {
            ui.g.fill(all, 0.0, black((50.0 - bright) / 50.0 * 0.65));
        }
    }
}

/// How much less tint and shade there is over a cover that turns.
const LESS_TINT: f32 = 0.6;
const LESS_SHADE: f32 = 0.2;

/// Tells the glass what's behind it, when that has changed.
fn glass_ground(app: &mut App, ui: &mut Ui, st: &Stage, turns: f32, time: f64) {
    let (tint, bright) = (app.set.backdrop_tint as f32 / 100.0, app.set.backdrop_brightness as f32 / 100.0);
    let (plain, light, now, size) = (app.plain_back(), ui.p.light, ui.now, (ui.w, ui.h));
    let there = |b: &Back| crate::ui::ease_out(((now - b.since) / 0.8) as f32);
    let backs: Vec<(&str, f32)> = st.back.iter().map(|b| (b.url.as_str(), there(b))).collect();
    let bits = |v: f32| v.to_bits();
    // (While it turns, a new one fifteen times a second is plenty for something seen through glass.)
    let time = if turns > 0.0 { (time * 15.0).floor() / 15.0 } else { 0.0 };
    let key = id((&backs.iter().map(|b| (b.0, (b.1 * 40.0) as u32)).collect::<Vec<_>>(), bits(tint), bits(bright), light, bits(ui.w), bits(ui.h), ((turns * 40.0) as u32, time.to_bits()), plain.map(|(a, b)| (look::hex_of(a), look::hex_of(b)))));
    if ui.glass.is(key) {
        return;
    }
    let (still, hung) = (crate::space::Seen::flat(still(ui)).back(), crate::space::hung(size, time).map(|(soft, seen, much)| (soft, seen.back(), much)));
    // (A cover's colors may be gone by the time the next one has faded in: then it's only the new one.)
    let layers = st.back.iter().filter_map(|b| {
        let (mood, o) = (app.moods.get(b.cover())?.as_ref()?, there(b));
        let mut all = vec![];
        if turns < 1.0 {
            all.push((&mood.blur, still, o));
        }
        if let (Some(t), true) = (&b.turning, turns > 0.0) {
            all.extend(hung.iter().map(|(soft, back, much)| (if *soft { &t.soft.0 } else { &t.large.0 }, *back, much * o * turns)));
        }
        let veil = if light { 0.0 } else { b.veil() * ((1.0 - bright) * 2.0).clamp(0.0, 1.0) * turns };
        Some(crate::glass::Layer { colors: b.colors, there: o, hung: all, tint: tint * (1.0 - LESS_TINT * turns), veil })
    }).collect();
    let plain = plain.map(|(a, b)| if light { (a.mix(Color::hex(0xFFFFFFFF), 0.58), b.mix(Color::hex(0xFFFFFFFF), 0.74)) } else { (a, b) });
    let ground = crate::glass::Ground { layers, plain, bright, light, shade: 1.0 - LESS_SHADE * turns };
    ui.glass.learn(&ui.g, key, size, &ground);
}

fn shell(app: &mut App, ui: &mut Ui, st: &mut Stage) {
    title_bar(app, ui);
    let open = ui.glide(id("sidebar"), if app.set.sidebar_collapsed { 0.0 } else { 1.0 }, 340.0);
    let closed = sidebar::Size::of(&app.set).closed;
    let side = closed + (sidebar::OPEN - closed) * open;
    // Without a song there's nothing to show in the player bar: it goes, and the page takes its room.
    let has = app.is_far() || app.now_song().as_ref().is_some_and(|s| !app.is_away(s));
    let up = ui.drift(id("bar up"), if has { 1.0 } else { 0.0 }, 520.0);
    let high = crate::bar::high(&app.set);
    let low = 8.0 + (high + 8.0) * up;
    if !has {
        app.sound_open = false;
    }
    let round = ui.glass.set.map_or(16.0, |g| g.round);
    let left = rect(8.0, TITLE, side - 8.0, ui.h - TITLE - low);
    if ui.glass.set.is_some() {
        // In Liquid Glass it's a pane of its own.
        glass::pane(ui, Shape::Box(left, round), ui.p.panel);
        sidebar::draw(app, ui, st, left, open);
        glass::rim(ui, Shape::Box(left, round));
    } else {
        sidebar::draw(app, ui, st, left, open);
    }

    // (Without a song there's nothing to show there.)
    let open = (app.set.show_queue || app.set.show_lyrics) && has;
    let wide = (app.set.right_panel_width as f32).clamp(280.0, (ui.w - side - 440.0).clamp(280.0, 640.0));
    let shown = ui.glide(id("right"), if open { 1.0 } else { 0.0 }, 380.0);
    let right = (wide + 8.0) * shown;
    let main = rect(8.0 + side, TITLE, ui.w - side - 16.0 - right, ui.h - TITLE - low);
    st.main = main;
    let p = ui.p;
    let inner = main.inset(1.0);
    let bar = rect(8.0, ui.h - low + 8.0, ui.w - 16.0, high);
    // Speed and effects: a tile that grows out of the corner between the side panel and the bar. The three become one,
    // and the page makes room. Without a side panel, the window's edge is in its place.
    let wall = rect(ui.w - right, TITLE, wide, main.h);
    let part = ui.drift(id("sound open"), if app.sound_open { 1.0 } else { 0.0 }, if app.sound_open { 460.0 } else { 360.0 });
    let corner = crate::outline::Corner { main, side: wall, bar, size: if part > 0.0 { crate::sound::size(app, ui, main.h - 56.0) } else { (0.0, 0.0) }, part, round };
    if part <= 0.0 {
        st.tiles = None;
    } else if st.tiles.as_ref().is_none_or(|t| t.0 != corner || t.1 != ui.h) {
        let (page, joined) = (corner.page_edge([1.0, 0.5]).map(|e| ui.g.outline(&e)), corner.joined_edge([1.0, 0.5]).map(|e| ui.g.outline(&e)));
        st.tiles = match (page, joined) {
            ([Some(a), Some(b)], [Some(c), Some(d)]) => Some((corner, ui.h, Tiles { page: [a, b], joined: [c, d] })),
            _ => None,
        };
    }
    if app.cinema {
        app.sound_open = false;
    }
    if st.pressed != ui.down_at {
        // A click on the page or the sidebar closes it, and does what it does.
        st.pressed = ui.down_at;
        let (x, y) = ui.down_at;
        let mine = corner.room().has(x, y) || bar.has(x, y) || shown > 0.0 && wall.inset(-8.0).has(x, y);
        if app.sound_open && !mine && app.menu.is_none() && app.overlay == Overlay::None {
            app.sound_open = false;
            ui.busy = true;
        }
    }
    let mouse = ui.mouse;
    if part > 0.0 && corner.room().has(mouse.0, mouse.1) {
        ui.mouse = (-1.0, -1.0); // it's not on the page
    }
    let tiles = st.tiles.take();
    match &tiles {
        Some((_, _, t)) => {
            if p.glass { glass::pane(ui, Shape::Joined(main, &t.page[0]), p.main) } else { ui.g.fill_outline(&t.page[0], main.y, main.bottom(), &[(0.0, p.main), (1.0, p.main)]) }
            ui.g.push_outline(inner, &t.page[0]);
        }
        None => {
            if p.glass { glass::pane(ui, Shape::Box(main, round), p.main) } else { ui.g.fill(inner, 15.0, p.main) }
            ui.g.push_round(inner, round - 1.0, 1.0);
        }
    }
    if app.set.halftone() {
        if let Some(w) = &st.wash {
            ui.g.image_smooth(&w.image, main, 1.0);
        }
    } else {
        // A page's color is strongest at its top, and nearly gone behind its songs.
        let on = ui.glide(id("page shade"), if matches!(app.view(), View::Home | View::Library) { 0.0 } else { 1.0 }, 420.0);
        let c = if p.light { Color::hex(0xFFFCFCFD) } else { Color::hex(0xFF060608) };
        let (a, b) = if p.light { (0.55, 0.65) } else { (0.65, 0.8) };
        ui.g.fill_fade(main, 0.0, (0.0, main.y), (0.0, main.bottom()), &[(0.0, c.alpha(0.0)), (0.2, c.alpha(0.15 * on)), (0.52, c.alpha(a * on)), (1.0, c.alpha(b * on))]);
    }
    ui.clip(main);
    // A new page slides up and fades in; going back, it comes from above.
    let page = id(("page", app.view_at, app.view()));
    let entry = id("page in");
    if st.library.0 & 1 == 0 && ui.glide(id("page is"), (page % 100_000) as f32, 1.0) != (page % 100_000) as f32 {
        st.back_to = app.view_at < st.page_at;
        ui.launch(entry, 1.0, 0.0, 460.0);
    }
    st.page_at = app.view_at;
    let rise = ui.glide(entry, 0.0, 460.0);
    if rise > 0.002 {
        ui.g.push_move(moved(0.0, if st.back_to { -26.0 } else { 34.0 } * rise));
        ui.g.push_opacity(main.inset(-40.0), 1.0 - rise);
    }
    // (What's opened is asked about before what's only there because it's yours.)
    crate::ai::looked_for(!matches!(app.view(), View::Home | View::Library | View::Liked | View::Downloads | View::Local | View::Mine(_) | View::Kept(_)));
    match app.view().clone() {
        View::Home => home(app, ui, st, inner),
        View::Explore => explore(app, ui, inner),
        View::Library => library(app, ui, st, inner),
        _ => page_view(app, ui, inner),
    }
    if rise > 0.002 {
        ui.g.pop_layer();
        ui.g.pop_move();
    }
    ui.unclip();
    ui.g.pop_layer();
    ui.mouse = mouse;
    if let (Some((_, _, t)), true) = (&tiles, p.glass) {
        glass::rim(ui, Shape::Joined(main, &t.page[1]));
        let all = rect(bar.x, wall.y, bar.w.max(wall.right() - bar.x), bar.bottom() - wall.y);
        glass::pane(ui, Shape::Joined(all, &t.joined[0]), p.panel.mix(p.bar, 0.5));
        glass::rim(ui, Shape::Joined(all, &t.joined[1]));
    } else if let Some((_, _, t)) = &tiles {
        ui.g.edge_outline(&t.page[1], main.y, main.bottom(), &p.edge());
        // One color over all three, from the panel's to the bar's; the edge's light goes on from one to the other.
        let (top, long) = (wall.y, bar.bottom() - wall.y);
        let at = |y: f32| ((y - top) / long).clamp(0.0, 1.0);
        let low = p.panel.mix(p.bar, part);
        ui.g.fill_outline(&t.joined[0], top, bar.bottom(), &[(0.0, p.panel), (at(bar.y - 8.0 - corner.size.1 * part), p.panel), (at(bar.y - 8.0), low), (at(bar.y), p.bar), (1.0, p.bar)]);
        let mut light: Vec<(f32, Color)> = p.edge().iter().map(|(a, c)| (a * wall.h / long, *c)).collect();
        if let (Some(first), Some(last)) = (p.edge().first(), light.pop()) {
            light.push((at(bar.y - 8.0 - 40.0 * part), last.1));
            light.extend(p.edge().iter().map(|(a, c)| (at(bar.y) + a * bar.h / long, *c)));
            debug_assert_eq!(first.0, 0.0);
        }
        ui.g.edge_outline(&t.joined[1], top, bar.bottom(), &light);
    } else if p.glass {
        glass::rim(ui, Shape::Box(main, round));
    } else {
        ui.pane_edge(main, 16.0);
    }

    if shown > 0.0 {
        let r = wall;
        let inner = r.inset(1.0);
        if tiles.is_none() && p.glass {
            glass::pane(ui, Shape::Box(r, round), p.panel);
            glass::rim(ui, Shape::Box(r, round));
        } else if tiles.is_none() {
            ui.g.fill(inner, 15.0, p.panel);
            ui.pane_edge(r, 16.0);
        }
        ui.clip(inner);
        if app.set.show_queue {
            crate::queue::draw(app, ui, &mut st.queue, inner);
        } else {
            crate::lyric_view::side(app, ui, &mut st.side, inner);
        }
        ui.unclip();
        // Dragged to make it wider.
        let grip = rect(r.x - 8.0, r.y, 8.0, r.h);
        let got = ui.hit(id("grip"), grip);
        if got.hover || got.down {
            ui.cursor = Cursor::Sideways;
            ui.g.fill(rect(grip.x + 3.0, r.mid().1 - 18.0, 2.5, 36.0), 1.2, p.scroll);
        }
        if got.down {
            app.set.right_panel_width = (ui.w - 4.0 - ui.mouse.0).clamp(280.0, 640.0) as f64;
            app.save_settings();
        }
    }
    if tiles.is_none() && p.glass {
        glass::pane(ui, Shape::Box(bar, round), p.bar);
        glass::rim(ui, Shape::Box(bar, round));
    } else if tiles.is_none() {
        ui.g.fill(bar.inset(1.0), 15.0, p.bar);
        ui.pane_edge(bar, 16.0);
    }
    crate::bar::draw(app, ui, bar);
    if part > 0.0 {
        let (w, h) = corner.size;
        crate::sound::tile(app, ui, rect(wall.x - w, bar.y - h, w, h), corner.room(), part);
    }
    st.tiles = tiles;
}

pub fn window_buttons(app: &mut App, ui: &mut Ui, right: f32, y: f32) {
    for (i, (icon, tip, act)) in [
        (&icons::CLOSE, t("Close"), WindowAction::Close),
        (if app.set.window_maximized { &icons::RESTORE } else { &icons::MAXIMIZE }, t("Maximize"), WindowAction::Maximize),
        (&icons::MINIMIZE, t("Minimize"), WindowAction::Minimize),
    ].into_iter().enumerate() {
        let r = rect(right - 38.0 * (i + 1) as f32, y, 38.0, 28.0);
        let c = ui.p.subtle;
        if ui.icon_button_in(id(("caption", i, app.cinema)), icon, r, 12.0, tip, c, 8.0) {
            app.actions.push(act);
        }
    }
}

fn title_bar(app: &mut App, ui: &mut Ui) {
    let p = ui.p;
    logo::draw_now(app, ui, (40.0, 23.0));
    let (back, on) = (app.view_at > 0, app.view_at + 1 < app.views.len());
    ui.slide(id("steps"), (0.0, 0.0), p.hover, true);
    for (i, (icon, able, tip, by)) in [(&icons::BACK, back, "Back", -1), (&icons::FORWARD, on, "Forward", 1)].into_iter().enumerate() {
        let r = rect(72.0 + 32.0 * i as f32, 8.0, 30.0, 30.0);
        if able {
            if ui.icon_button(id(("step", i)), icon, r, 13.0, t(tip), false) {
                app.step_view(by);
            }
        } else {
            ui.g.icon(icon, r, 13.0, p.subtle.fade(0.4));
        }
    }
    ui.slide_end();
    if app.set.offline_mode || app.no_network {
        let on = app.set.offline_mode;
        let words = t(if on { "Offline mode" } else { "No internet" });
        let b = rect(148.0, 9.0, ui.g.measure(words, &Font::new(12.5, 600), 0.0).0 + 44.0, 28.0);
        let got = if on { ui.press(id("offline"), b) } else { ui.hit(id("offline"), b) };
        ui.g.fill(b, 10.0, p.chip);
        ui.light(id("offline"), b, 10.0, got.hover && on);
        ui.g.icon(&icons::OFFLINE, rect(b.x + 11.0, b.y, 14.0, b.h), 13.0, p.text);
        ui.g.text_mid(words, rect(b.x + 32.0, b.y, b.w, b.h), &Font::new(12.5, 600), p.text);
        if got.hover {
            ui.tip(id("offline"), b, t(if on { "Only what's on this PC plays. Click to go online again" } else { "This PC isn't connected. Downloads, your files and cached songs still play" }));
        }
        if on && got.clicked {
            app.set_offline(false);
        }
    }
    ui.slide(id("caption"), (ui.w, 0.0), p.hover, true);
    window_buttons(app, ui, ui.w - 10.0, 9.0);
    let c = p.subtle;
    if ui.icon_button_in(id("title mini"), &icons::MINI, rect(ui.w - 162.0, 9.0, 38.0, 28.0), 14.0, t("Miniplayer"), c, 8.0) {
        app.mini = !app.mini;
    }
    ui.slide_end();
}

// ---------------------------------------------------------------- tiles and rows

fn tile_height(s: &Section) -> f32 {
    if s.items.iter().all(|t| t.kind == TileKind::Category) { 121.0 } else { TILE_H }
}

fn tile(app: &mut App, ui: &mut Ui, tl: &Tile, key: u64, r: Rect) {
    let i = id((key, "tile"));
    let got = ui.press(i, r);
    let p = ui.p;
    let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, if got.hover { 120.0 } else { 260.0 });
    let s = ui.glide(i ^ 2, if got.down { 1.0 } else { 0.0 }, 140.0);
    ui.g.push_move(scaled(1.0 - 0.015 * s, r.mid().0, r.mid().1));
    ui.light(i, r, 14.0, got.hover);
    let (ai, gray) = (crate::ai::tag_tile(tl), crate::ai::silent_tile(tl));
    if gray {
        ui.g.push_opacity(r, 0.42 + 0.58 * h);
    }
    if tl.kind == TileKind::Category {
        let c = rect(r.x + 8.0, r.y + 8.0, 168.0, 105.0);
        let url = app.tile_picture(tl.image.as_deref().unwrap_or("genre:"));
        cover(app, ui, Some(&url), c, 12.0);
        if app.set.genre_names {
            card_words(ui, &tl.title, c);
        }
    } else {
        let round = matches!(tl.kind, TileKind::Artist | TileKind::SpotArtist);
        let c = rect(r.x + 8.0, r.y + 8.0, 168.0, 168.0);
        let url = tl.image.as_deref().map(|u| app.tile_picture(u));
        cover(app, ui, url.as_deref(), c, if round { 84.0 } else { 12.0 });
        if tl.kind == TileKind::Mix && app.set.mix_names {
            mix_words(ui, &tl.cover_text, c);
        }
        // A song shows it can be played.
        if tl.kind == TileKind::Track && h > 0.01 {
            let b = rect(c.right() - 46.0, c.bottom() - 46.0 + 6.0 * (1.0 - h), 38.0, 38.0);
            ui.g.circle(b.mid().0, b.mid().1, 19.0, p.play.fade(h));
            ui.g.icon(&icons::PLAY, b, 14.0, p.on_accent.fade(h));
        }
        let align = u8::from(round);
        ui.g.text(&tl.title, rect(c.x + 2.0, c.bottom() + 10.0, 164.0, 20.0), &Font { align, ..Font::new(14.0, 700) }.of(Text::Songs), p.text);
        ui.g.text(&tl.subtitle, rect(c.x + 2.0, c.bottom() + 31.0, 164.0, 18.0), &Font { align, ..Font::new(12.0, 500) }.of(Text::Details), p.subtle);
    }
    if gray {
        ui.g.pop_layer();
    }
    if let Some(says) = ai {
        let b = rect(r.x + if matches!(tl.kind, TileKind::Artist | TileKind::SpotArtist) { 78.0 } else { 16.0 }, r.y + 16.0, 28.0, 22.0);
        ui.g.fill(b, 7.0, p.floor.alpha(0.82));
        ui.ai_mark(b.x + 5.0, b.y + 4.75, says);
    }
    ui.g.pop_move();
    if got.clicked {
        app.open_tile(tl);
    }
    if got.right {
        let items = app.tile_menu(tl);
        app.show_menu(ui.mouse, items);
    }
    if got.hover && tl.kind == TileKind::Track {
        if let Some(s) = tl.tracks.get(tl.index) {
            crate::yt::YT.looked_at(s);
        }
    }
}

/// A heading: its last word (the last two, when there are four or more) in the accent color.
pub fn heading(ui: &mut Ui, text: &str, x: f32, y: f32, w: f32, size: f32) -> f32 {
    let p = ui.p;
    let f = Font::heading(size);
    let words: Vec<&str> = text.split_whitespace().collect();
    let tail = if words.len() >= 4 { 2 } else { usize::from(words.len() >= 2) };
    let (a, b) = words.split_at(words.len() - tail);
    let a = a.join(" ") + if tail > 0 { " " } else { "" };
    let used = ui.g.text(&a, rect(x, y, w, size * 1.4), &f, p.text).0;
    if tail == 0 { used } else { used + ui.g.text(&b.join(" "), rect(x + used, y, (w - used).max(1.0), size * 1.4), &f, p.accent).0 }
}

/// Makes a heading (`used` wide) open what it's about: an arrow slides out of it under the pointer.
fn heading_link(ui: &mut Ui, i: u64, used: f32, x: f32, y: f32) -> bool {
    let got = ui.press(i, rect(x, y, used + 30.0, 32.0));
    let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 200.0);
    let c = ui.p.subtle;
    ui.g.icon_bold(&icons::RIGHT, rect(x + used + 2.0 - 9.0 * (1.0 - h), y + 3.0, 22.0, 30.0), 15.0, c.fade(h), 0.7);
    got.clicked
}

fn section_height(s: &Section, w: f32) -> f32 {
    let head = if s.title.is_empty() { 0.0 } else { 34.0 } + if s.subtitle.is_empty() { 0.0 } else { 18.0 } + 10.0;
    let each = (((w + 12.0) / (TILE + 4.0)) as usize).max(1);
    let rows = if s.wrap { s.items.len().div_ceil(each) } else if s.double { 2 } else { 1 };
    26.0 + head + rows as f32 * (tile_height(s) + 4.0)
}

/// A heading and its tiles. `x` and `w` are where words start and how wide the page is. Returns whether the rest of them is
/// wanted (see `side_row`).
fn section(app: &mut App, ui: &mut Ui, s: &Section, key: u64, x: f32, y: f32, w: f32, edge: Rect) -> bool {
    let mut y = y + 26.0;
    if !s.title.is_empty() {
        let used = heading(ui, t(&s.title), x, y, w, 24.0);
        if let Some(more) = &s.more_id {
            if heading_link(ui, id((key, "more")), used, x, y) {
                app.go(if more.starts_with("VL") || more.starts_with("PL") { View::Playlist(more.clone()) } else { View::Browse(more.clone(), s.more_params.clone(), s.title.clone()) });
            }
        }
        y += 34.0;
    }
    if !s.subtitle.is_empty() {
        let c = ui.p.subtle;
        ui.g.text(t(&s.subtitle), rect(x, y - 1.0, w, 18.0), &Font::new(12.0, 500), c);
        y += 18.0;
    }
    y += 8.0;
    let h = tile_height(s);
    if s.wrap {
        let each = (((w + 12.0) / (TILE + 4.0)) as usize).max(1);
        for (i, tl) in s.items.iter().enumerate() {
            let r = rect(x - 8.0 + (i % each) as f32 * (TILE + 4.0), y + (i / each) as f32 * (h + 4.0), TILE, h);
            if ui.sees(&r) {
                tile(app, ui, tl, id((key, i)), r);
            }
        }
        return false;
    }
    let lines = if s.double { 2 } else { 1 };
    let band = rect(edge.x, y, edge.w, h * lines as f32 + 4.0 * (lines - 1) as f32);
    side_row(ui, key, band, x - 8.0 - edge.x, s.items.len().div_ceil(lines) as f32 * (TILE + 4.0), TILE + 4.0, |ui, off| {
        for (i, tl) in s.items.iter().enumerate() {
            let r = rect(x - 8.0 + (i / lines) as f32 * (TILE + 4.0) - off, y + (i % lines) as f32 * (h + 4.0), TILE, h);
            if ui.sees(&r) {
                tile(app, ui, tl, id((key, i)), r);
            }
        }
    })
}

/// A row that goes on sideways: dragged (a flick carries on and lands on a whole tile), with the wheel, or with the arrows
/// that come up under the pointer. It fades out where there's more. `step` is how wide a tile is. Returns whether the end of
/// what's there is near, so the rest can be fetched.
fn side_row(ui: &mut Ui, key: u64, band: Rect, lead: f32, content: f32, step: f32, draw: impl FnOnce(&mut Ui, f32)) -> bool {
    let sid = Ui::scroll_id((key, "row"), true);
    ui.scroll(sid, band, content + lead * 2.0);
    let arrows = [id((key, "arrow", 0usize)), id((key, "arrow", 1usize))];
    let held = ui.drag(sid, band, step, &arrows);
    let now = ui.scrolls[&sid];
    let (off, max) = ((now.at * ui.g.scale).round() / ui.g.scale, now.max);
    let (left, right) = ((off / 40.0).min(1.0), ((max - off) / 40.0).min(1.0));
    ui.clip(band);
    let fades = left > 0.0 || right > 0.0;
    if fades {
        ui.g.push_fade(band, true, 30.0 * left, 46.0 * right);
    }
    draw(ui, off);
    if fades {
        ui.g.pop_layer();
    }
    ui.unclip();
    let over = ui.inside(&band) && !held;
    for (n, (room, icon, x)) in [(left, &icons::LEFT, band.x + 10.0), (right, &icons::RIGHT, band.right() - 46.0)].into_iter().enumerate() {
        let i = arrows[n];
        let v = ui.glide(i ^ 8, if over && room > 0.0 { 1.0 } else { 0.0 }, 180.0);
        if v <= 0.01 {
            continue;
        }
        let r = rect(x, band.mid().1 - 18.0 - 20.0, 36.0, 36.0);
        if ui.arrow(i, icon, r, v) {
            // One view on or back, starting with a whole tile.
            let (from, room) = (now.to, band.w - lead);
            let to = if step > 0.0 {
                let fit = (room / step).floor().max(1.0);
                step * if n == 0 { ((from - 1.0) / step).ceil() - fit } else { ((from + 1.0) / step).floor() + fit }
            } else {
                from + room * 0.85 * if n == 0 { -1.0 } else { 1.0 }
            };
            ui.glide_to(sid, to, 9.5);
        }
    }
    (off > 1.0 || over) && max - off < band.w * 1.4
}

// ---------------------------------------------------------------- Home

#[derive(Default)]
struct Wave {
    level: [f32; 32],
    loud: [f32; 32],
    floor: f32,
    beat: f32,
    still: f32,
    /// How far the lines have moved on.
    turn: f32,
}

impl Wave {
    fn step(&mut self, app: &App, dt: f32) -> bool {
        let mut raw = [0f32; 32];
        let mut live = app.player.heard().map(|(s, rate)| crate::dsp::spectrum(&s, rate, &mut raw)).is_some();
        if app.pretend {
            // The same moment every time: strong lows, a few voices, a little on top.
            raw.iter_mut().enumerate().for_each(|(i, r)| *r = (0.9 * (-(i as f32) / 14.0).exp() + 0.5 * ((i as f32 * 1.7).sin().abs() * (i as f32 * 0.6).cos().abs())).min(1.0));
            live = true;
        }
        let mut bass = 0.0;
        for b in 0..32 {
            let k = if raw[b] > self.level[b] { 30.0 } else { 7.0 };
            self.level[b] += (raw[b] - self.level[b]) * (1.0 - (-dt * k).exp());
            self.loud[b] = self.level[b].max(0.08).max(self.loud[b] * (-dt * 0.35).exp());
            if b < 6 {
                bass += self.level[b] / 6.0;
            }
        }
        self.floor += (bass - self.floor) * (1.0 - (-dt * 1.5).exp());
        let hit = if live { ((bass - self.floor) * 4.2).clamp(0.0, 1.0) } else { 0.0 };
        self.beat += (hit - self.beat) * (1.0 - (-dt * if hit > self.beat { 40.0 } else { 7.5 }).exp());
        self.still = if live { 0.0 } else { self.still + dt };
        self.still < 1.6
    }

    fn reach(&self, b: f32) -> f32 {
        let i = (b as usize).min(31);
        let j = (i + 1).min(31);
        let (a, c) = (self.level[i] / self.loud[i].max(0.01), self.level[j] / self.loud[j].max(0.01));
        (0.06 + 0.94 * (a + (c - a) * b.fract()).max(0.0).powf(1.6)).clamp(0.0, 1.0)
    }
}

/// Home's visualizer: what's heard flows out of the Play button and fades out on its way across the page, as swinging
/// lines, bars, or dots. The lows are on the left.
fn flow(app: &mut App, ui: &mut Ui, st: &mut Stage, r: Rect) {
    if r.w < 60.0 {
        return;
    }
    if app.bare {
        return crate::waves::spot("flow", r, ui.p.accent, ui.p.text); // a picture for the website, which moves its own
    }
    let live = st.wave.step(app, ui.dt);
    if live {
        ui.busy = true;
        st.wave.turn = (st.wave.turn + ui.dt * (0.9 + 2.6 * st.wave.beat)) % 1000.0;
    }
    let (w, p) = (&st.wave, ui.p);
    let cy = r.mid().1;
    // Between the bands around it, so nothing jumps from one to the next.
    let at = |b: f32| (w.reach((b - 1.0).max(0.0)) + 2.0 * w.reach(b) + w.reach(b + 1.0)) / 4.0;
    ui.g.push_fade(r, true, 10.0, r.w * 0.45);
    match app.set.home_visual.as_str() {
        "bars" => {
            let n = (r.w / 9.0) as usize;
            for i in 0..n {
                let u = i as f32 / n as f32;
                let v = at(u * 29.0) * (0.72 + 0.28 * (i as f32 * 1.9 + w.turn * 2.0).sin());
                let h = (r.h * 0.92 * v).max(4.0);
                ui.g.fill(rect(r.x + 8.0 + i as f32 * 9.0, cy - h / 2.0, 4.6, h), 2.3, p.accent.mix(p.text, u * 0.6));
            }
        }
        "dots" => {
            let (n, rows) = ((r.w / 11.0) as usize, 4i32);
            for i in 0..n {
                let u = i as f32 / n as f32;
                let v = at(u * 29.0) * (0.75 + 0.25 * (i as f32 * 1.3 - w.turn * 2.0).sin()) * (rows as f32 + 0.6);
                for j in -rows..=rows {
                    let on = (v - j.abs() as f32 + 0.6).clamp(0.0, 1.0);
                    ui.g.circle(r.x + 12.0 + i as f32 * 11.0, cy + j as f32 * 11.0, 1.3 + 2.1 * on, p.accent.mix(p.text, u * 0.6).fade(0.13 + 0.87 * on));
                }
            }
        }
        _ => {
            let n = (r.w / 7.0) as usize;
            for k in (0..4).rev() {
                let f = k as f32;
                let points: Vec<(f32, f32)> = (0..=n).map(|i| {
                    let x = i as f32 / n as f32 * r.w;
                    let u = x / r.w;
                    let start = (x / 130.0).min(1.0);
                    let swing = (x / (46.0 + 17.0 * f) - w.turn * (2.1 - 0.25 * f) + f * 1.3).sin() * 0.74 + (x / (23.0 + 5.0 * f) - w.turn * 3.1 + f * 2.0).sin() * 0.26;
                    (r.x + x, cy + swing * r.h * 0.48 * at(u * 27.0 + f) * start * start * (3.0 - 2.0 * start) * (1.0 - 0.12 * f))
                }).collect();
                let c = if k == 0 { p.accent } else { p.accent.mix(p.text, 0.22 * f).fade(0.62 - 0.15 * f) };
                ui.g.polyline(&points, if k == 0 { 3.2 } else { 2.0 }, c, None);
            }
        }
    }
    ui.g.pop_layer();
}

/// How high the top of Home is.
const HERO: f32 = 206.0;

fn home(app: &mut App, ui: &mut Ui, st: &mut Stage, r: Rect) {
    if app.cut_off() {
        let words = t(if app.set.offline_mode { "Offline mode" } else { "No internet" });
        no_internet(ui, r, words, t("Your mixes come back by themselves once you're connected. What's on this PC is in your Library."));
        let open = t("Open Library");
        let w = ui.pill_width(open, true);
        if ui.pill(id("to library"), open, Some(&icons::LIBRARY), rect(r.mid().0 - w / 2.0, r.mid().1 + 112.0, w, 38.0), true) {
            app.go(View::Library);
        }
        return;
    }
    let (x, w) = (r.x + 32.0, r.w - 52.0);
    let hidden = &app.set.taste.hidden_rows;
    let (all, new) = (app.home.sections.clone(), app.release_row());
    let mut sections: Vec<&Section> = all.iter().filter(|s| !hidden.contains(&s.title)).collect();
    if let Some(r) = new.as_ref().filter(|r| !hidden.contains(&r.title)) {
        sections.insert(sections.len().min(1), r);
    }
    let ghosts = sections.is_empty() && app.home_busy;
    let tall: f32 = HERO + sections.iter().map(|s| section_height(s, w)).sum::<f32>() + if ghosts { 654.0 } else { 0.0 } + 24.0;
    let sid = Ui::scroll_id("home", false);
    let off = ui.scroll(sid, r, tall);
    ui.fade(sid, r);
    let top = r.y - off;
    if off < HERO + 26.0 {
        let p = ui.p;
        // One line across the page, and under it the sound itself, flowing out of the Play button.
        let f = Font { stretch: 1.3, ..Font::heading(70.0) };
        let my = ui.g.text(t("My"), rect(x - 3.0, top + 20.0, w, 96.0), &f, p.text).0;
        ui.g.text(t("Mix"), rect(x + my + 17.0, top + 20.0, (w - my).max(1.0), 96.0), &f, p.accent);
        let play = rect(x, top + 128.0, 64.0, 64.0);
        flow(app, ui, st, rect(play.right() + 4.0, play.mid().1 - 45.0, r.right() - play.right() - 5.0, 90.0));
        let i = id("my mix");
        let got = ui.press(i, play);
        let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 220.0);
        let d = ui.glide(i ^ 1, if got.down { 1.0 } else { 0.0 }, 140.0);
        let (cx, cy) = play.mid();
        ui.g.circle(cx, cy, 32.0 + 9.0 * st.wave.beat + 5.0 * h, p.accent.alpha(0.16));
        ui.g.circle(cx, cy, 32.0 + 2.0 * h - 2.0 * d, p.accent);
        ui.g.icon(&icons::PLAY, play, 24.0, p.on_accent);
        if got.hover {
            ui.tip(i, play, t("Play all your mixes, shuffled"));
        }
        if got.clicked {
            let all = app.home.my_mix();
            if all.is_empty() {
                app.tell(t("Play or like a few songs first, and your mixes appear here"));
            } else {
                let on = app.shuffle;
                if !app.far_start(&all, None, Some(true), true) {
                    app.shuffle = true;
                    app.play_list(all, None, true);
                    app.shuffle = on || app.shuffle;
                }
            }
        }
        let b = rect(r.right() - 26.0 - 44.0, top + 46.0, 44.0, 36.0);
        let busy = app.home_busy;
        let hit = ui.button_with(id("new picks"), b, if busy { "" } else { t("Get new picks") }, 12.0, |ui, h| {
            let ink = ui.quiet(b, 12.0, if busy { 0.0 } else { h }, 1.0);
            crate::turns::refresh(ui, id("new picks sign"), b, 16.0, busy, ink);
        });
        if hit && !busy {
            app.build_home_from(crate::app::dice());
        }
    }
    let mut y = top + HERO;
    if ghosts {
        let mut y = y;
        for _ in 0..2 {
            y += skeleton::section(ui, x, y, w, true, r);
        }
    } else if sections.is_empty() {
        let c = ui.p.subtle;
        ui.g.text(t("Play or like a few songs (or import a playlist) and Home fills up with mixes and songs picked for you."), rect(x, y + 24.0, 560.0, 60.0), &Font::new(14.0, 500).wrap(0), c);
    }
    let fill = ui.p.raised;
    ui.slide(id("home list"), (r.x, r.y - off), fill, false);
    for (i, s) in sections.iter().enumerate() {
        let h = section_height(s, w);
        if ui.sees(&rect(r.x, y, r.w, h)) {
            section(app, ui, s, id(("home", i, &s.title)), x, y, w, r);
        }
        y += h;
    }
    ui.slide_end();
    ui.unfade();
    ui.scrollbar(sid, r);
}

// ---------------------------------------------------------------- Explore

/// The sign for "no internet", with words under it.
fn no_internet(ui: &mut Ui, r: Rect, words: &str, more: &str) {
    let p = ui.p;
    let y = r.mid().1 - 74.0;
    ui.g.icon(&icons::OFFLINE, rect(r.x, y, r.w, 72.0), 62.0, p.accent);
    ui.g.text(words, rect(r.x, y + 88.0, r.w, 36.0), &Font { align: 1, stretch: 1.0, ..Font::heading(24.0) }, p.text);
    let w = (r.w - 60.0).min(460.0);
    ui.g.text(more, rect(r.mid().0 - w / 2.0, y + 126.0, w, 60.0), &Font::new(14.0, 500).wrap(3).center(), p.subtle);
}

fn explore(app: &mut App, ui: &mut Ui, r: Rect) {
    if app.cut_off() {
        let words = t(if app.set.offline_mode { "Offline mode" } else { "No internet" });
        return no_internet(ui, r, words, t("Explore comes back by itself once you're connected."));
    }
    let (x, w) = (r.x + 32.0, r.w - 52.0);
    let p = ui.p;
    let rows = app.explore.rows.clone();
    let spots = app.explore.spotlight.clone();
    let waiting = app.explore.busy && rows.is_empty();
    let top_h = if spots.is_empty() && !waiting { 0.0 } else { 336.0 };
    let hot_h = 14.0 + 36.0 + 12.0 + 32.0 + 12.0 + 232.0;
    let tall = top_h + hot_h + rows.iter().map(|s| section_height(s, w)).sum::<f32>() + 34.0;
    let sid = Ui::scroll_id("explore", false);
    let off = ui.scroll(sid, r, tall);
    ui.fade(sid, r);
    let top = r.y - off;
    if waiting && off < 336.0 {
        skeleton::spotlight(ui, x, top, w);
    } else if !spots.is_empty() && off < 336.0 {
        spotlight(app, ui, &spots, x, top, w);
    }
    let mut y = top + top_h;
    if app.explore.failed && rows.is_empty() {
        ui.g.text(t("Explore couldn't be loaded right now."), rect(x, y + 60.0, w, 30.0), &Font::new(14.0, 500), p.subtle);
        if ui.pill(id("again"), t("Try again"), Some(&icons::AGAIN), rect(x, y + 90.0, 130.0, 38.0), false) {
            app.load_explore();
        }
        ui.unfade();
        return;
    }
    ui.slide(id("explore list"), (r.x, r.y - off), p.raised, false);
    if y + hot_h > r.y && y < r.bottom() {
        whats_hot(app, ui, x, y, w, r);
    }
    y += hot_h;
    if waiting {
        let mut y = y;
        while y < r.bottom() {
            y += skeleton::section(ui, x, y, w, true, r);
        }
    }
    for (i, s) in rows.iter().enumerate() {
        let h = section_height(s, w);
        if ui.sees(&rect(r.x, y, r.w, h)) {
            if section(app, ui, s, id(("explore", i)), x, y, w, r) {
                app.more_tiles(true, i);
            }
        }
        y += h;
    }
    ui.slide_end();
    ui.unfade();
    ui.scrollbar(sid, r);
}

/// An album that fits you, with the others looking out behind it.
fn spotlight(app: &mut App, ui: &mut Ui, spots: &[crate::explore::Spot], x: f32, top: f32, w: f32) {
    const SIDE: f32 = 236.0;
    let p = ui.p;
    let n = spots.len();
    let at = app.explore.spot % n;
    let a = spots[at].clone();
    let deck = SIDE * 1.335;
    let dx = x + w - 16.0 - deck;
    let with_deck = w > 620.0;
    let room = if with_deck { dx - x - 30.0 } else { w - 20.0 };
    // The words stand on the buttons, so those stay put however long the name is.
    if ui.glide(id("spot is"), at as f32, 1.0) != at as f32 {
        ui.launch(id("spot in"), 1.0, 0.0, 420.0);
    }
    let v = ui.glide(id("spot in"), 0.0, 420.0);
    let o = 1.0 - v;
    let floor = top + 10.0 + (336.0 - 10.0 - 262.0) / 2.0 + 206.0;
    let letters = a.tile.title.chars().count();
    let size = match letters { 0..=8 => 74.0, 9..=13 => 60.0, 14..=20 => 46.0, 21..=32 => 37.0, 33..=50 => 30.0, _ => 25.0 };
    let line = (size * 1.12f32).round();
    let f = Font { line, ..Font::heading(size) }.wrap(2);
    let th = ui.g.measure(&a.tile.title, &f, room).1.min(line * 2.0 + 2.0);
    let sx = x + 22.0 * v;
    let by = rect(sx + 1.0, floor - 24.0, room, 24.0);
    let name = rect(sx - 2.0, floor - 30.0 - th, room, th + 4.0);
    let got = ui.press(id("spot name"), name);
    ui.g.text(&a.tile.title, name, &f, p.accent.fade(o));
    if got.clicked {
        app.open_tile(&a.tile);
    }
    let mut cx = sx;
    let cy = name.y - 10.0 - 27.0;
    for words in [&a.kind, &a.when, &a.style].into_iter().filter(|s| !s.is_empty()) {
        cx += ui.badge(words, None, cx, cy, o) + 6.0;
    }
    if link(ui, id("spot by"), &a.tile.by, by, 17.0) {
        app.go(View::NamedArtist(a.tile.by.split(',').next().unwrap_or("").trim().into()));
    }
    let y = floor + 18.0;
    if ui.pill(id("spot play"), t("Play"), Some(&icons::PLAY), rect(x, y, 136.0, 38.0), true) {
        app.play_tile(&a.tile);
    }
    if ui.glass_button(id("spot more"), &icons::MORE, rect(x + 144.0, y, 44.0, 38.0), t("More"), false) {
        let items = app.tile_menu(&a.tile);
        app.show_menu((x + 144.0, y + 44.0), items);
    }
    if !with_deck {
        return;
    }
    let ty = top + 12.0 + (336.0 - 12.0 - SIDE - 42.0) / 2.0;
    let places = [(1.0, 0.0, 0.0), (0.83, 0.19, 0.38), (0.68, 0.335, 0.62), (0.56, 0.36, 0.8)];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|i| std::cmp::Reverse((i + n - at) % n));
    for i in order {
        let depth = (i + n - at) % n;
        let (scale, beyond, shade) = places[depth.min(3)];
        let k = id(("deck", i));
        let scale = ui.glide(k, scale, 460.0);
        let beyond = ui.glide(k ^ 2, beyond, 460.0);
        let shade = ui.glide(k ^ 4, shade, 460.0);
        let seen = ui.glide(k ^ 6, if depth <= 2 { 1.0 } else { 0.0 }, 460.0);
        if seen <= 0.01 {
            continue;
        }
        let s = SIDE * scale;
        let c = rect(dx + SIDE * (1.0 + beyond) - s, ty + (SIDE - s) / 2.0, s, s);
        if seen < 1.0 {
            ui.g.push_opacity(c.inset(-30.0), seen);
        }
        ui.g.shadow(c, 17.0 * scale, 30.0, 7.0, 0.5);
        ui.g.fill(c, 17.0 * scale, p.window);
        cover(app, ui, spots[i].tile.image.as_deref(), c, 17.0 * scale);
        ui.g.fill(c, 17.0 * scale, Color::rgb(0.0, 0.0, 0.0).alpha(shade));
        if seen < 1.0 {
            ui.g.pop_layer();
        }
        if depth <= 2 && ui.press(k ^ 8, c).clicked {
            if depth == 0 { app.open_tile(&a.tile) } else { app.explore.spot = i }
        }
    }
    let by = ty + SIDE + 12.0;
    for (i, (icon, step)) in [(&icons::LEFT, n - 1), (&icons::RIGHT, 1)].into_iter().enumerate() {
        if ui.icon_button(id(("spot", "go", i)), icon, rect(dx + i as f32 * (SIDE - 30.0), by, 30.0, 30.0), 14.0, "", false) {
            app.explore.spot = (at + step) % n;
        }
    }
    // Which one it is: the lit dot is long.
    let wide = n as f32 * 6.0 + (n - 1) as f32 * 6.0 + 14.0;
    let mut gx = dx + (SIDE - wide) / 2.0;
    for i in 0..n {
        let lit = ui.glide(id(("dot", i)), if i == at { 1.0 } else { 0.0 }, 300.0);
        let dw = 6.0 + 14.0 * lit;
        let b = rect(gx, by + 12.0, dw, 6.0);
        ui.g.fill(b, 3.0, p.accent.fade(0.28 + 0.72 * lit));
        if ui.press(id(("dot", "to", i)), b.inset(-3.0)).clicked {
            app.explore.spot = i;
        }
        gx += dw + 6.0;
    }
}

/// What's hot: one list at a time, the types of music you play most first.
fn whats_hot(app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32, edge: Rect) {
    let p = ui.p;
    let used = heading(ui, t("What's hot"), x, y + 15.0, w, 24.0);
    if ui.press(id("hot all"), rect(x, y + 14.0, used, 36.0)).clicked {
        app.open_hot();
    }
    let songs = app.explore.hot.clone();
    if !songs.is_empty() {
        let right = x + w - 12.0;
        if ui.glass_button(id("hot play"), &icons::PLAY, rect(right - 88.0, y + 14.0, 40.0, 36.0), t("Play them all"), false) {
            app.play_all(songs.clone(), false);
        }
        if ui.glass_button(id("hot shuffle"), &icons::SHUFFLE, rect(right - 40.0, y + 14.0, 40.0, 36.0), t("Shuffle play"), false) {
            app.play_all(songs.clone(), true);
        }
    }
    let y = y + 62.0;
    let options = app.explore.options.clone();
    let f = Font::new(12.5, 600);
    let widths: Vec<f32> = options.iter().map(|o| ui.g.measure(t(o.name), &f, 0.0).0 + 28.0).collect();
    let all: f32 = widths.iter().map(|w| w + 8.0).sum();
    side_row(ui, id("hot chips"), rect(edge.x, y, edge.w, 32.0), x - edge.x, all, 0.0, |ui, off| {
        let mut cx = x - off;
        let fill = ui.p.hover;
        ui.slide(id("hot chip"), (cx, y), fill, true);
        for (o, cw) in options.iter().zip(&widths) {
            let (_, hit) = ui.chip(id(("hot", o.id)), t(o.name), cx, y + 1.0, 30.0, app.explore.hot_id == o.id);
            if hit {
                app.pick_hot(o.id);
            }
            cx += cw + 8.0;
        }
        ui.slide_end();
    });
    let y = y + 44.0;
    if app.explore.hot_busy {
        skeleton::shelf(ui, x, y, edge);
    } else if songs.is_empty() {
        ui.g.text(t("This list couldn't be loaded right now."), rect(x, y + 8.0, w, 22.0), &Font::new(14.0, 500), p.subtle);
    }
    if !app.explore.hot_busy {
        song_shelf(app, ui, id("hot songs"), &songs, None, x, y, edge);
    }
}

/// How wide a column of songs is: as many as fit share the width, with the start of the next one showing.
pub fn column(x: f32, edge: Rect) -> f32 {
    let room = edge.w - (x - edge.x) - 52.0;
    (room / ((room / 320.0).floor().clamp(1.0, 4.0))).floor()
}

/// Songs in columns of four that go on sideways. On an artist's page (`own`) their name says nothing: there it's who else is
/// on the song, or its album, and how often it was played.
#[allow(clippy::too_many_arguments)]
fn song_shelf(app: &mut App, ui: &mut Ui, key: u64, songs: &[Song], own: Option<&str>, x: f32, y: f32, edge: Rect) -> bool {
    let wide = column(x, edge);
    let band = rect(edge.x, y, edge.w, 4.0 * 58.0);
    side_row(ui, key, band, x - 8.0 - edge.x, songs.len().div_ceil(4) as f32 * wide, wide, |ui, off| {
        for (n, s) in songs.iter().enumerate() {
            let b = rect(x - 8.0 + (n / 4) as f32 * wide - off, y + (n % 4) as f32 * 58.0, wide - 8.0, 56.0);
            if !ui.sees(&b) {
                continue;
            }
            let note = match own {
                None => s.artist.clone(),
                Some(own) => {
                    let others: Vec<&str> = s.artist.split([',', '&']).map(str::trim).filter(|a| !a.is_empty() && a.to_lowercase() != own.to_lowercase()).take(3).collect();
                    let first = if others.is_empty() { s.album.clone() } else { tf("With {0}", &[&others.join(", ")]) };
                    [first, s.plays.clone()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ")
                }
            };
            shelf_row(app, ui, s, &note, (key, n), b, songs);
        }
    })
}

/// A song in a shelf: a click plays it, and on through the others.
fn shelf_row(app: &mut App, ui: &mut Ui, s: &Song, note: &str, (shelf, n): (u64, usize), b: Rect, all: &[Song]) {
    let p = ui.p;
    let k = id((shelf, n));
    let got = ui.press(k, b);
    let over = ui.inside(&b);
    ui.light(k, b, 12.0, over);
    let now = app.now_song().as_ref().is_some_and(|c| c.key() == s.key());
    let (mark, ai) = ui.marks(s);
    let gray = crate::ai::silent(s);
    if gray {
        ui.g.push_opacity(b, 0.42);
    }
    let num = rect(b.x + 6.0, b.y, 22.0, b.h);
    if over {
        ui.g.icon(&icons::PLAY, num, 12.0, p.text);
    } else if now {
        crate::waves::playing(app, ui, num, p.accent);
    } else {
        ui.g.text_mid(&(n + 1).to_string(), num, &Font::new(13.0, 500).center(), p.subtle);
    }
    song_cover(app, ui, s, rect(b.x + 38.0, b.y + 5.0, 46.0, 46.0), 9.0);
    let liked = app.is_liked(s);
    let tools = if over { 62.0 } else if liked { 34.0 } else { 0.0 };
    let room = b.w - 96.0 - 16.0 - tools;
    let used = ui.g.text(&s.title, rect(b.x + 96.0, b.y + 9.0, room - mark, 20.0), &Font::new(14.0, 700).of(Text::Songs), if now { p.accent } else { p.text }).0;
    if mark > 0.0 {
        ui.draw_marks(s, ai.filter(|_| !gray), b.x + 102.0 + used, b.y + 12.5);
    }
    ui.g.text(note, rect(b.x + 96.0, b.y + 29.0, room, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
    if gray {
        ui.g.pop_layer();
        ui.draw_marks(&Track::default(), ai, b.x + 102.0 + used + if s.is_explicit == Some(true) { 18.0 } else { 0.0 }, b.y + 12.5);
    }
    if tools > 0.0 {
        let hb = rect(b.right() - 8.0 - if over { 58.0 } else { 30.0 }, b.y + 13.0, 30.0, 30.0);
        if heart(ui, id((shelf, n, "heart")), hb, liked, 14.0) {
            app.toggle_like(s);
        }
    }
    let more = over && ui.icon_button(id((shelf, n, "more")), &icons::MORE, rect(b.right() - 36.0, b.y + 14.0, 28.0, 28.0), 13.0, t("More"), false);
    if got.hover {
        crate::yt::YT.looked_at(s);
    }
    if got.clicked && !app.stays_silent(s) {
        app.play_list(all.to_vec(), Some(n), true);
    }
    if more || got.right {
        let items = app.song_menu(s, None);
        app.show_menu(ui.mouse, items);
    }
}

// ---------------------------------------------------------------- the Library

/// An album's name without its editions: "Graduation (Deluxe Edition)" is "graduation".
pub fn album_key(s: &str) -> String {
    let s = s.to_lowercase();
    let mut out = String::new();
    let mut deep = 0;
    for c in s.split(" - ").next().unwrap_or("").chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            _ if deep == 0 => out.push(c),
            _ => {}
        }
    }
    squash(&out)
}

/// An album that's in the Library because songs of yours are from it.
pub struct FromSongs {
    /// Its name's `album_key`, and those of everybody on its songs.
    pub key: String,
    names: HashSet<String>,
    songs: Vec<Song>,
}

impl FromSongs {
    fn title(&self) -> String {
        self.songs.iter().map(|s| s.album.as_str()).min_by_key(|a| a.chars().count()).unwrap_or("").to_string()
    }

    /// Whoever most of the songs are by.
    fn artist(&self) -> String {
        let mut who: HashMap<&str, usize> = HashMap::new();
        self.songs.iter().for_each(|s| *who.entry(s.primary_artist()).or_default() += 1);
        who.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map_or("", |w| w.0).to_string()
    }

    /// What the Library calls it.
    fn name(&self) -> String {
        format!("album:{}|{}", album_key(&self.title()), album_key(&self.artist()))
    }

    /// What it's called among the ones that were taken out: its name and one of its artists. (More songs of it may come, by others
    /// as well.)
    fn away(&self) -> String {
        let first = album_key(self.artist().split([',', '&']).next().unwrap_or(""));
        let one = if self.names.contains(&first) { Some(&first) } else { self.names.iter().min() };
        format!("{}|{}", self.key, one.map_or("", |n| n))
    }

    fn is_away(&self, hidden: &[String]) -> bool {
        hidden.iter().filter_map(|h| h.split_once('|')).any(|(key, name)| key == self.key && (self.names.contains(name) || name.is_empty() && self.names.is_empty()))
    }
}

/// Every album these songs come from: "VULTURES 1" by "¥$, Kanye West" and by "Kanye West" is one album, and two that only
/// share a name stay apart.
fn albums_of(songs: Vec<Song>) -> Vec<FromSongs> {
    let mut by_name: HashMap<String, Vec<FromSongs>> = HashMap::new();
    for s in songs {
        let key = album_key(&s.album);
        if key.is_empty() || s.album == "YouTube" || s.local_path.is_some() {
            continue;
        }
        let names: HashSet<String> = s.artist.split([',', '&']).map(album_key).filter(|n| !n.is_empty()).collect();
        let groups = by_name.entry(key.clone()).or_default();
        let (hits, mut rest): (Vec<_>, Vec<_>) = std::mem::take(groups).into_iter().partition(|g| !g.names.is_disjoint(&names));
        let mut all = FromSongs { key, names, songs: vec![] };
        for g in hits {
            all.names.extend(g.names);
            all.songs.extend(g.songs);
        }
        all.songs.push(s);
        rest.push(all);
        *groups = rest;
    }
    by_name.into_values().flatten().collect()
}

impl App {
    pub fn leave_library(&mut self, i: &LibItem) {
        if let View::Kept(id) = &i.view { self.unkeep(id) } else { self.hide_album(&i.key) }
    }

    /// Takes a saved album or playlist out of the Library. If songs of yours are from that album it would still be there
    /// because of them, so that one goes, too. (The songs stay liked, and in their playlists.)
    pub fn unkeep(&mut self, id: &str) {
        let Some(at) = self.set.saved_collections.iter().position(|c| c.id == id) else { return };
        let c = self.set.saved_collections.remove(at);
        let (songs, linked) = (self.imported.remove(id), self.linked.clone());
        self.forget_linked(id);
        let mut gone = vec![];
        if c.kind.is_album() {
            let key = album_key(&c.name);
            let by: HashSet<String> = songs.iter().flatten().map(|s| s.artist.as_str()).chain([c.owner.as_str()]).flat_map(|a| a.split([',', '&'])).map(album_key).filter(|n| !n.is_empty()).collect();
            let all = albums_of(self.every_song());
            gone = all.iter().filter(|a| a.key == key && (by.is_empty() || !a.names.is_disjoint(&by)) && !a.is_away(&self.set.hidden_albums)).map(FromSongs::away).collect();
            self.set.hidden_albums.extend(gone.iter().cloned());
        }
        crate::store::save("library-tracks.json", &self.imported);
        self.save_settings();
        self.offer(&tf("Removed “{0}” from your library. Undo?", &[&c.name]), move |app| {
            if app.is_kept(&c.id) {
                return;
            }
            if let Some(s) = songs {
                app.imported.insert(c.id.clone(), s);
            }
            app.set.saved_collections.insert(at.min(app.set.saved_collections.len()), c);
            app.set.hidden_albums.retain(|h| !gone.contains(h));
            app.linked = linked;
            app.save_linked();
            crate::store::save("library-tracks.json", &app.imported);
            app.save_settings();
        });
    }

    /// Takes an album out of the Library that's only there because of songs of yours. It's back when it's added by hand.
    fn hide_album(&mut self, name: &str) {
        let Some(a) = albums_of(self.every_song()).into_iter().find(|a| a.name() == name) else { return };
        let gone = a.away();
        self.set.hidden_albums.push(gone.clone());
        self.save_settings();
        self.offer(&tf("Removed “{0}” from your library. Undo?", &[&a.title()]), move |app| {
            app.set.hidden_albums.retain(|h| *h != gone);
            app.save_settings();
        });
    }
}

pub fn library_items(app: &mut App, st: &mut Stage) -> Arc<Vec<LibItem>> {
    app.look_at_cache();
    let sum = |v: &Vec<Song>| v.len();
    let offline_songs = app.count_offline();
    let key = id((
        app.liked.len(),
        (app.locals.len(), offline::count(), offline_songs),
        app.playlists.iter().map(|p| (&p.id, &p.name, p.tracks.len(), p.cover())).collect::<Vec<_>>(),
        app.set.saved_collections.iter().map(|c| (&c.id, app.imported.get(&c.id).map_or(0, sum))).collect::<Vec<_>>(),
        &app.set.library_order,
        (&app.set.pinned_library, &app.set.hidden_albums),
        &app.set.library_custom,
        (app.cut_off(), crate::ai::round()),
    )) | 2;
    if st.library.0 == key {
        return st.library.1.clone();
    }
    let songs = |n: usize| if n == 1 { t("1 song").to_string() } else { tf("{0} songs", &[&n]) };
    // Without the internet: only what plays from its first song to its last.
    let cut = app.cut_off();
    let whole = |s: &[Song]| !cut || !s.is_empty() && s.iter().all(|s| s.local_path.is_some() || offline::has(&s.key()));
    let mut out = vec![LibItem { key: "liked".into(), title: t("Liked Songs").into(), subtitle: songs(app.liked.len()), image: None, view: View::Liked, group: 0, liked: true, added: "9".into(), from: None, ai: None }];
    if !whole(&app.liked) {
        out.clear();
    }
    let kept = app.offline_songs();
    if !kept.is_empty() {
        out.push(LibItem { key: "downloads".into(), title: t("Offline songs").into(), subtitle: { let n = offline::count(); if n < kept.len() { format!("{} · {}", songs(kept.len()), tf("{0} from the cache", &[&(kept.len() - n)])) } else { format!("{} · {}", songs(n), t("offline")) } }, image: None, view: View::Downloads, group: 2, liked: false, added: "8".into(), from: None, ai: None });
    }
    if !app.locals.is_empty() {
        out.push(LibItem { key: "local".into(), title: t("Your own music").into(), subtitle: songs(app.locals.len()), image: app.locals.iter().find_map(|s| s.image_url.clone()), view: View::Local, group: 2, liked: false, added: "8".into(), from: None, ai: None });
    }
    for p in app.playlists.iter().filter(|p| whole(&p.tracks)) {
        out.push(LibItem { key: format!("user:{}", p.id), title: p.name.clone(), subtitle: format!("{} · {}", if p.author.is_empty() || p.author == "Me" { t("Me") } else { &p.author }, songs(p.tracks.len())), image: p.cover(), view: View::Mine(p.id.clone()), group: 0, liked: false, added: p.created.clone().unwrap_or_default(), from: None, ai: None });
    }
    for c in app.set.saved_collections.iter().filter(|c| whole(app.imported.get(&c.id).map_or(&[], |s| s))) {
        let n = app.imported.get(&c.id).map_or(0, |s| s.len());
        let subtitle = match (c.kind.is_album(), c.owner.is_empty()) {
            (true, false) => format!("{} · {}", t("Album"), c.owner),
            (true, true) => t("Album").into(),
            (false, false) if n > 0 => format!("{} · {}", c.owner, songs(n)),
            (false, false) => c.owner.clone(),
            _ => songs(n),
        };
        out.push(LibItem { key: format!("saved:{}", c.id), title: c.name.clone(), subtitle, image: c.image_url.clone().or_else(|| Some(crate::presets::for_id(&c.id, &c.name))), view: View::Kept(c.id.clone()), group: u8::from(c.kind.is_album()), liked: false, added: c.added.clone().unwrap_or_default(), from: Some(crate::services::Service::of(c.kind)), ai: if c.kind.is_album() { crate::ai::songs(app.imported.get(&c.id).map_or(&[], |s| s), Some(&c.id)) } else { None } });
    }
    // (One that's saved is there already.)
    let kept: HashSet<String> = app.set.saved_collections.iter().map(|c| album_key(&c.name)).collect();
    let albums = albums_of(app.every_song()).into_iter().filter(|a| !kept.contains(&a.key) && !a.is_away(&app.set.hidden_albums));
    let mut albums: Vec<(usize, LibItem)> = albums.filter(|a| whole(&a.songs)).map(|a| {
        let g = &a.songs;
        let count = g.iter().map(|s| album_key(&s.title)).collect::<HashSet<_>>().len();
        let best = g.iter().find(|s| s.album_id.is_some() && s.image_url.is_some()).or_else(|| g.iter().find(|s| s.album_id.is_some())).unwrap_or(&g[0]);
        let (title, artist) = (a.title(), a.artist());
        let view = match &best.album_id {
            Some(id) if !cut => View::Album(id.clone()),
            _ => View::Named(title.clone(), artist.clone()),
        };
        let subtitle = tf("Album · {0} · {1} saved", &[&artist, &count]);
        let ai = crate::ai::songs(g, best.album_id.as_deref());
        (count, LibItem { key: a.name(), image: g.iter().find_map(|s| links::cover(s)), title, subtitle, view, group: 1, liked: false, added: String::new(), from: None, ai })
    }).collect();
    albums.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase())));
    out.extend(albums.into_iter().map(|a| a.1));
    match app.set.library_order.as_str() {
        "az" => out.sort_by_key(|i| i.title.to_lowercase()),
        "added" => out.sort_by(|a, b| b.added.cmp(&a.added)),
        _ => {
            let own = &app.set.library_custom;
            out.sort_by_key(|i| own.iter().position(|k| *k == i.key).unwrap_or(usize::MAX));
        }
    }
    let pins = &app.set.pinned_library;
    out.sort_by_key(|i| pins.iter().position(|k| *k == i.key).unwrap_or(usize::MAX));
    st.library = (key, Arc::new(out));
    st.library.1.clone()
}

pub fn library_cover(app: &mut App, ui: &mut Ui, i: &LibItem, r: Rect, radius: f32) {
    if i.liked || i.key == "downloads" {
        liked_tile(ui, r, radius, if i.liked { &icons::HEART_FULL } else { &icons::DOWNLOAD });
    } else {
        cover(app, ui, i.image.as_deref(), r, radius);
        if let Some(s) = i.from.filter(|_| app.set.service_corner && r.w >= 40.0) {
            service_corner(app, ui, s, i.image.as_deref(), r, radius);
        }
    }
}

/// The logo of the service something came from, in the corner of its cover: one color, light or dark, whichever stands
/// out there, with a touch of what's under it.
pub fn service_corner(app: &mut App, ui: &mut Ui, s: crate::services::Service, url: Option<&str>, r: Rect, radius: f32) {
    let own = url.and_then(|u| crate::presets::drawn_as(app, u));
    let under = own.as_deref().or(url).and_then(|u| app.images.corner(u));
    let [red, green, blue] = under.unwrap_or(if ui.p.light { [0.9; 3] } else { [0.1; 3] });
    let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let under = Color::rgb(red, green, blue);
    let dark = light > 0.52;
    let ink = under.mix(if dark { Color::rgb(0.0, 0.0, 0.0) } else { Color::rgb(1.0, 1.0, 1.0) }, if dark { 0.78 } else { 0.84 });
    let size = if r.w > 100.0 { 22.0 } else { 14.0 };
    let gap = if r.w > 100.0 { 10.0 } else { 3.5 };
    let b = rect(r.right() - size - gap, r.bottom() - size - gap, size, size);
    // A busy cover calms down a little under it.
    let veil = if dark { Color::rgb(1.0, 1.0, 1.0) } else { Color::rgb(0.0, 0.0, 0.0) };
    ui.g.push_round(r, radius, 1.0);
    let (x, y) = b.mid();
    ui.g.glow(x, y, size * 1.9, size * 1.9, r, veil.alpha(0.42));
    ui.g.pop_layer();
    ui.g.icon(s.small(), b, size, ink);
}

fn liked_tile(ui: &mut Ui, r: Rect, radius: f32, icon: &Icon) {
    let [a, b] = ui.p.liked();
    ui.g.fill_fade(r, radius, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, a), (1.0, b)]);
    ui.g.icon(icon, r, r.h * 0.38, Color::rgb(1.0, 1.0, 1.0));
}

fn library_songs(app: &App, v: &View) -> Option<Vec<Song>> {
    Some(match v {
        View::Liked => app.liked.clone(),
        View::Local => app.locals.clone(),
        View::Downloads => app.offline_songs(),
        View::Mine(id) => app.playlists.iter().find(|p| p.id == *id)?.tracks.clone(),
        View::Kept(id) => app.imported.get(id).cloned()?,
        View::Named(album, artist) if app.cut_off() => app.saved_from(album, artist),
        View::Named(album, artist) => app.every_song().into_iter().filter(|s| squash(&s.album) == squash(album) && squash(s.primary_artist()) == squash(artist)).collect(),
        _ => return None,
    })
}

/// It was saved, or it's there because of songs of yours.
fn can_leave(i: &LibItem) -> bool {
    matches!(i.view, View::Kept(_)) || i.key.starts_with("album:")
}

pub fn library_menu(app: &mut App, ui: &Ui, i: &LibItem) {
    let mut items = match library_songs(app, &i.view) {
        Some(songs) if !songs.is_empty() => {
            let s = songs.clone();
            let mut m = vec![Item::Do(&icons::PLAY, t("Play").into(), Box::new(move |a| a.play_all(s, false)))];
            m.extend(app.list_menu(songs, Some(i.title.clone())));
            m
        }
        _ => vec![],
    };
    let (key, pinned) = (i.key.clone(), app.set.pinned_library.contains(&i.key));
    if !items.is_empty() {
        items.push(Item::Line);
    }
    items.push(Item::Do(&icons::PIN, t(if pinned { "Unpin" } else { "Pin" }).into(), Box::new(move |a| a.toggle_pin(key))));
    if let View::Mine(id) = &i.view {
        let (a, b) = (id.clone(), id.clone());
        items.push(Item::Do(&icons::EDIT, t("Edit").into(), Box::new(move |app| app.edit_playlist(Some(a), vec![]))));
        items.push(Item::Sure(&icons::REMOVE, t("Delete").into(), "Sure? Click again to remove", Box::new(move |app| app.delete_playlist(&b))));
    }
    if can_leave(i) {
        let i = i.clone();
        items.push(Item::Do(&icons::REMOVE, t("Remove from Library").into(), Box::new(move |app| app.leave_library(&i))));
    }
    app.show_menu(ui.mouse, items);
}

fn library(app: &mut App, ui: &mut Ui, st: &mut Stage, r: Rect) {
    let all = library_items(app, st);
    let q = app.library_search.text.trim().to_lowercase();
    let shown: Vec<&LibItem> = all.iter().filter(|i| {
        let group = match app.library_filter {
            1 => i.group != 1,
            2 => i.group == 1,
            3 => i.group == 2,
            _ => true,
        };
        group && (q.is_empty() || format!("{} {}", i.title, i.subtitle).to_lowercase().contains(&q))
    }).collect();
    let songs: Vec<Song> = if q.len() < 2 { vec![] } else { app.every_song().into_iter().filter(|s| !app.is_away(s) && format!("{} {} {}", s.title, s.artist, s.album).to_lowercase().contains(&q)).take(60).collect() };
    let (x, w) = (r.x + 32.0, r.w - 52.0);
    let list = app.set.library_list;
    let each = (((w + 12.0) / (TILE + 4.0)) as usize).max(1);
    let (rows, high) = if list { (shown.len(), 56.0) } else { (shown.len().div_ceil(each), 239.0) };
    let extra = if songs.is_empty() { 0.0 } else { 70.0 + songs.len() as f32 * ROW };
    let sid = Ui::scroll_id("library", false);
    let off = ui.scroll(sid, r, 150.0 + rows as f32 * high + extra + 24.0);
    ui.fade(sid, r);
    let top = r.y - off;
    let p = ui.p;
    if off < 150.0 {
        let used = ui.g.text(t("Library"), rect(x, top + 28.0, w, 56.0), &Font::heading(38.0), p.text).0;
        if app.cut_off() {
            let lx = x + used + 20.0;
            ui.g.icon(&icons::OFFLINE, rect(lx, top + 36.0, 28.0, 40.0), 22.0, p.accent);
            let mut words = t(if app.set.offline_mode { "Offline mode" } else { "No internet" }).to_string();
            if w > 760.0 {
                words = format!("{words} · {}", t("Only what's fully on this PC is shown"));
            }
            ui.g.text_mid(&words, rect(lx + 38.0, top + 36.0, x + w - lx - 50.0, 40.0), &Font::new(14.0, 500), p.subtle);
        }
        let cy = top + 98.0;
        let mut cx = x;
        ui.slide(id("library chips"), (x, cy), p.hover, true);
        for (i, name) in ["All", "Playlists", "Albums", "Offline"].into_iter().enumerate() {
            let (cw, clicked) = ui.chip(id(("library", i)), t(name), cx, cy, 34.0, app.library_filter == i as u8);
            if clicked {
                app.library_filter = i as u8;
            }
            cx += cw + 8.0;
        }
        ui.slide_end();
        let words = t("Create playlist");
        let mut bw = ui.small_width(words, true) + 4.0;
        // Too narrow for one line: the button and the switch go up, next to the heading.
        let up = cx + 91.0 + bw > x + w - 12.0;
        let short = up && used + 111.0 + bw > w;
        if short {
            bw = 36.0;
        }
        let (line, mut rx) = (if up { top + 40.0 } else { cy }, x + w - 12.0 - bw);
        let b = rect(rx, line - 1.0, bw, 36.0);
        if ui.pill(id("new playlist"), if short { "" } else { words }, (!short).then_some(&icons::ADD), b, true) {
            app.edit_playlist(None, vec![]);
        }
        if short {
            ui.g.icon(&icons::ADD, b, 14.0, p.on_accent);
            if b.has(ui.mouse.0, ui.mouse.1) {
                ui.tip(id("new playlist"), b, words);
            }
        }
        rx -= 81.0;
        let b = rect(rx, line, 74.0, 34.0);
        ui.quiet(b, 11.0, 0.0, 1.0);
        for (n, (icon, tip)) in [(&icons::GRID, "Grid"), (&icons::LIST, "List")].into_iter().enumerate() {
            let on = list == (n == 1);
            let c = rect(b.x + 3.0 + 34.0 * n as f32, b.y + 3.0, 34.0, 28.0);
            let lit = ui.glide(id(("layout lit", n)), if on { 1.0 } else { 0.0 }, 220.0);
            ui.g.fill(c, 9.0, p.selected.fade(lit));
            let color = if on { p.accent } else { p.subtle };
            if ui.icon_button_in(id(("layout", n)), icon, c, 13.0, t(tip), color, 9.0) {
                app.set.library_list = n == 1;
                app.save_settings();
            }
        }
        if up {
            rx = x + w - 4.0;
        }
        let room = (rx - 10.0 - cx + 8.0 - 12.0).min(260.0);
        let room = if room < 280.0 { (room / 2.0).clamp(140.0, 260.0) } else { room };
        if rx - 10.0 - room > cx {
            let mut e = std::mem::take(&mut app.library_search);
            // (Where it's too long for the box, one word says it as well.)
            let long = ui.g.measure(t("Search library"), &Font::new(13.0, 500), 0.0).0 > room - 48.0;
            ui.input_quiet(id("library search"), rect(rx - 8.0 - room, cy, room, 34.0), &mut e, t(if long { "Search" } else { "Search library" }), 13.0, Some(&icons::SEARCH));
            app.library_search = e;
        }
    }
    let y0 = top + 150.0;
    ui.slide(id(("library list", list)), (r.x, top), p.raised, false);
    for (n, i) in shown.iter().enumerate() {
        let b = if list { rect(x - 8.0, y0 + n as f32 * high, w - 4.0, 54.0) } else { rect(x - 8.0 + (n % each) as f32 * (TILE + 4.0), y0 + (n / each) as f32 * high, TILE, TILE_H) };
        if !ui.sees(&b) {
            continue;
        }
        let k = id(("lib", &i.key));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let pinned = app.set.pinned_library.contains(&i.key);
        let (ai, gray) = (i.ai.filter(|_| crate::ai::tags()), i.ai.is_some() && crate::ai::hides_any());
        if gray {
            let h = ui.glide(k ^ 3, if got.hover { 1.0 } else { 0.0 }, 160.0);
            ui.g.push_opacity(b, 0.42 + 0.58 * h);
        }
        if list {
            library_cover(app, ui, i, rect(b.x + 8.0, b.y + 6.0, 42.0, 42.0), 8.0);
            ui.g.text(&i.title, rect(b.x + 64.0, b.y + 9.0, b.w - 110.0, 20.0), &Font::new(14.0, 700).of(Text::Songs), p.text);
            ui.g.text(&i.subtitle, rect(b.x + 64.0, b.y + 29.0, b.w - 110.0, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
            if pinned {
                ui.g.icon(&icons::PIN, rect(b.right() - 40.0, b.y, 30.0, b.h), 12.0, p.subtle);
            }
        } else {
            let c = rect(b.x + 8.0, b.y + 8.0, 168.0, 168.0);
            library_cover(app, ui, i, c, 12.0);
            if pinned {
                let b = rect(c.right() - 36.0, c.y + 8.0, 28.0, 28.0);
                ui.g.fill(b, 8.0, Color::hex(0x99101016));
                ui.g.icon(&icons::PIN, b, 12.0, Color::rgb(1.0, 1.0, 1.0));
            }
            ui.g.text(&i.title, rect(c.x + 2.0, c.bottom() + 10.0, 164.0, 20.0), &Font::new(14.0, 700).of(Text::Songs), p.text);
            ui.g.text(&i.subtitle, rect(c.x + 2.0, c.bottom() + 31.0, 164.0, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
        }
        if gray {
            ui.g.pop_layer();
        }
        if let Some(says) = ai {
            let c = if list { rect(b.right() - 78.0, b.y + 16.0, 28.0, 22.0) } else { rect(b.x + 16.0, b.y + 16.0, 28.0, 22.0) };
            ui.g.fill(c, 7.0, p.floor.alpha(0.82));
            ui.ai_mark(c.x + 5.0, c.y + 4.75, says);
        }
        // Dragged, it finds its own place.
        if got.down && app.drag_library.is_none() && q.is_empty() && (ui.mouse.0 - ui.down_at.0).hypot(ui.mouse.1 - ui.down_at.1) > 8.0 {
            app.drag_library = Some((i.key.clone(), ui.down_at.0 - b.x, ui.down_at.1 - b.y));
        }
        if got.clicked && app.drag_library.is_none() {
            app.go(i.view.clone());
        }
        if got.right {
            library_menu(app, ui, i);
        }
    }
    if let Some((key, gx, gy)) = app.drag_library.clone() {
        ui.busy = true;
        let (mx, my) = ui.mouse;
        let n = if list { ((my - y0) / high).floor() } else { ((my - y0) / high).floor().max(0.0) * each as f32 + ((mx - x + 8.0) / (TILE + 4.0)).floor().clamp(0.0, each as f32 - 1.0) };
        let to = (n.max(0.0) as usize).min(shown.len().saturating_sub(1));
        let from = shown.iter().position(|i| i.key == key).unwrap_or(to);
        // A line where it would go.
        let after = to > from;
        let mark = if list { rect(x - 8.0, y0 + (to + usize::from(after)) as f32 * high - 2.0, w - 4.0, 3.0) } else { rect(x - 11.5 + ((to % each) + usize::from(after)) as f32 * (TILE + 4.0), y0 + (to / each) as f32 * high + 8.0, 3.0, 168.0) };
        ui.g.fill(mark, 1.5, p.accent);
        if let Some(i) = shown.get(from) {
            let side = if list { 42.0 } else { 120.0 };
            let c = rect(mx - gx.min(side * 0.5), my - gy.min(side * 0.5), side, side);
            ui.g.shadow(c, 12.0, 26.0, 8.0, 0.5);
            library_cover(app, ui, i, c, 12.0);
        }
        if !ui.is_down {
            app.drag_library = None;
            if to != from {
                let mut keys: Vec<String> = all.iter().map(|i| i.key.clone()).collect();
                let target = shown[to].key.clone();
                keys.retain(|k| *k != key);
                let at = keys.iter().position(|k| *k == target).map_or(keys.len(), |p| p + usize::from(after));
                keys.insert(at, key.clone());
                // Pinned ones are in front, in the order of the pins.
                let pins = &mut app.set.pinned_library;
                let order = |k: &String| keys.iter().position(|x| x == k).unwrap_or(usize::MAX);
                pins.sort_by_key(order);
                app.set.library_custom = keys;
                app.set.library_order = "own".into();
                app.save_settings();
            }
        }
    }
    if !songs.is_empty() {
        let y = y0 + rows as f32 * high;
        heading(ui, t("Songs"), x, y + 22.0, w, 24.0);
        for (n, s) in songs.iter().enumerate() {
            let b = rect(r.x + 17.0, y + 66.0 + n as f32 * ROW, r.w - 44.0, ROW);
            if ui.sees(&b) {
                song_row(app, ui, s, n, b, "found", false, None, || songs.clone());
            }
        }
    } else if shown.is_empty() && app.cut_off() && q.is_empty() {
        no_internet(ui, rect(r.x, y0, r.w, (r.bottom() - y0).max(220.0)), t(if app.set.offline_mode { "Offline mode" } else { "No internet" }), t("Nothing is fully downloaded yet. Download songs, playlists or albums to have them without the internet."));
    } else if shown.is_empty() {
        ui.g.text(t("Nothing here yet."), rect(x, y0 + 10.0, w, 24.0), &Font::new(14.0, 500), p.subtle);
    }
    ui.slide_end();
    ui.unfade();
    ui.scrollbar(sid, r);
}

// ---------------------------------------------------------------- a page of songs

#[allow(clippy::too_many_arguments)]
fn song_row(app: &mut App, ui: &mut Ui, s: &Song, n: usize, r: Rect, place: &str, album: bool, mine: Option<&str>, list: impl FnOnce() -> Vec<Song>) {
    let k = id((place, n));
    let got = ui.hit(k, r);
    let p = ui.p;
    let over = ui.inside(&r);
    let away = app.is_away(s);
    let h = ui.glide(k, if over { 1.0 } else { 0.0 }, if over { 80.0 } else { 200.0 });
    ui.light(k, r, 12.0, over);
    let (mark, ai) = ui.marks(s);
    let gray = if away { 0.36 } else if crate::ai::silent(s) { 0.42 } else { 1.0 };
    if gray < 1.0 {
        ui.g.push_opacity(r, gray); // offline mode, and it isn't on this PC; or it's made with AI
    }
    let now = app.now_song().as_ref().is_some_and(|c| Arc::ptr_eq(c, s) || c.key() == s.key());
    let ink = if now { p.accent } else { p.text };
    let num = rect(r.x + 8.0, r.y, 36.0, r.h);
    let mut play = got.double;
    if over {
        if ui.icon_button_in(id((place, n, "play")), &icons::PLAY, num.center(28.0, 28.0), 13.0, "", p.text, 14.0) {
            play = true;
        }
    } else if now {
        crate::waves::playing(app, ui, num, p.accent);
    } else {
        ui.g.text_mid(&(n + 1).to_string(), num, &Font::new(12.5, 500).center(), p.subtle);
    }
    let mut x = num.right();
    if !album {
        song_cover(app, ui, s, rect(x + 8.0, r.y + 6.0, 40.0, 40.0), 0.0);
        x += 48.0;
    }
    let right = r.right() - 8.0;
    let flex = right - 136.0 - x;
    let (tw, aw) = if album { (flex, 0.0) } else { (flex * 5.0 / 8.0, flex * 3.0 / 8.0) };
    let (tx, room) = (x + 12.0, tw - 28.0);
    let title = Font::new(14.0, 700).of(Text::Songs);
    let used = ui.g.text(&s.title, rect(tx, r.y + 6.0, room - mark, 20.0), &title, ink).0;
    if mark > 0.0 {
        ui.draw_marks(s, ai.filter(|_| gray == 1.0), tx + used + 6.0, r.y + 10.0);
    }
    let mut ax = tx;
    if offline::has(&s.key()) {
        ui.g.icon(&icons::DOWNLOAD, rect(tx - 1.0, r.y + 28.0, 14.0, 17.0), 10.5, p.accent);
        ax += 18.0;
    } else if s.local_path.is_none() && *app.view() == View::Downloads {
        // Not downloaded: it's still in the cache from when it played.
        let b = rect(tx - 1.0, r.y + 28.0, 14.0, 17.0);
        ui.g.icon(&icons::CACHED, b, 11.5, p.subtle);
        if ui.inside(&b) {
            ui.tip(id((place, n, "cached")), b, t("In the cache from when it played"));
        }
        ax += 18.0;
    }
    crate::artists::words(app, ui, id((place, n, "artist")), s, rect(ax, r.y + 27.0, room - (ax - tx), 17.0), 12.0);
    if aw > 60.0 {
        let words = if s.plays.is_empty() { &s.album } else { &s.plays };
        if words != "YouTube" && link(ui, id((place, n, "album")), words, rect(x + tw, r.y + 18.0, aw - 16.0, 19.0), 13.0) && s.plays.is_empty() {
            app.open_album(s);
        }
    }
    let liked = app.is_liked(s);
    if heart(ui, id((place, n, "heart")), rect(right - 136.0 + 10.0, r.y + 8.0, 36.0, 36.0), liked, 16.0) {
        app.toggle_like(s);
    }
    ui.g.text_mid(&s.duration_text(), rect(right - 84.0, r.y, 44.0, r.h), &Font::new(13.0, 500).right().of(Text::Details), p.subtle);
    if over && ui.icon_button(id((place, n, "more")), &icons::MORE, rect(right - 30.0, r.y + 12.0, 28.0, 28.0), 13.0, "", false) || got.right {
        let items = app.song_menu(s, mine.map(Into::into));
        app.show_menu(ui.mouse, items);
    }
    if gray < 1.0 {
        ui.g.pop_layer();
        // (Its mark isn't gray: it says why the rest is, and why it doesn't play.)
        ui.draw_marks(&Track::default(), ai, tx + used + 6.0 + if s.is_explicit == Some(true) { 18.0 } else { 0.0 }, r.y + 10.0);
    }
    if play {
        let all = list();
        let at = all.iter().position(|x| Arc::ptr_eq(x, s)).or_else(|| all.iter().position(|x| x.key() == s.key())).unwrap_or(0);
        if got.double { app.double_click(all, at) } else if !app.stays_silent(s) { app.play_list(all, Some(at), false) }
    }
    if over && ui.glide(k ^ 6, 1.0, 1.0) > 0.0 && h > 0.97 {
        crate::yt::YT.looked_at(s);
    }
}

pub fn heart(ui: &mut Ui, i: u64, r: Rect, on: bool, size: f32) -> bool {
    heart_now(ui, i, r, on, (size, 1.0))
}

/// The same with lines that are thicker, or thinner.
pub fn heart_now(ui: &mut Ui, i: u64, r: Rect, on: bool, size: (f32, f32)) -> bool {
    // Just filled, it swells, then settles back with a little bounce.
    let since = ui.turned(i ^ 0x55, on);
    let s = if !on || since > 0.44 {
        1.0
    } else if since < 0.12 {
        1.0 + 0.3 * (1.0 - (1.0 - since / 0.12).powi(2))
    } else {
        let u = 1.0 - (since - 0.12) / 0.32;
        1.0 + 0.3 * (u.powi(3) - u * 0.45 * (u * std::f32::consts::PI).sin())
    };
    ui.busy |= on && since < 0.46;
    ui.g.push_move(scaled(s, r.mid().0, r.mid().1));
    let hit = icon_sets::round_button(ui, i, if on { &icons::HEART_FULL } else { &icons::HEART }, r, size, t(if on { "Remove from Liked Songs" } else { "Add to Liked Songs" }), on);
    ui.g.pop_move();
    hit
}

/// The heart in cinema: on a tile of its own, `k` times as big.
pub fn big_heart(ui: &mut Ui, i: u64, r: Rect, k: f32, on: bool) -> bool {
    let p = ui.p;
    let got = ui.press(i, r);
    let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
    if p.glass {
        ui.quiet(r, 12.0 * k, h, 1.0);
    } else {
        // Like the tab above it.
        ui.g.fill(r, 12.0 * k, crate::lyric_view::ground(&p));
        ui.g.fill(r, 12.0 * k, p.hover.fade(0.7 * h));
        ui.g.edge(r, 12.0 * k, 1.0, Color::rgb(1.0, 1.0, 1.0).alpha(0.13));
    }
    ui.morph(i ^ 0x1C0, if on { &icons::HEART_FULL } else { &icons::HEART }, r, 16.0 * k, if on { p.accent } else { p.text });
    got.clicked
}

/// Words that lead somewhere: underlined under the pointer.
pub fn link(ui: &mut Ui, i: u64, text: &str, r: Rect, size: f32) -> bool {
    let p = ui.p;
    let f = Font::new(size, 500).of(Text::Details);
    let w = ui.g.measure(text, &f, 0.0).0.min(r.w);
    let b = rect(r.x, r.y, w, r.h);
    let got = ui.press(i, b);
    ui.g.text(text, r, &f, if got.hover { p.text } else { p.subtle });
    if got.hover && w > 0.0 {
        ui.g.fill(rect(b.x, b.y + size * 1.33, w, 1.0), 0.0, p.text.fade(0.8));
    }
    got.clicked
}

fn page_view(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let page = app.open.page.clone();
    let view = app.view().clone();
    if let Some(e) = app.open.error.clone() {
        ui.g.text(t("Couldn't open this page"), rect(r.x + 32.0, r.y + 60.0, r.w - 64.0, 40.0), &Font::heading(26.0), p.text);
        ui.g.text(&e, rect(r.x + 32.0, r.y + 104.0, 560.0, 60.0), &Font::new(14.0, 500).wrap(3), p.subtle);
        if ui.pill(id("page again"), t("Try again"), Some(&icons::AGAIN), rect(r.x + 32.0, r.y + 150.0, 136.0, 38.0), false) {
            app.load_view(true);
        }
        return;
    }
    // Until the page is there its shapes stand in for it, and then they fade into it.
    let waits = page.title.is_empty() && app.open.loading;
    let k = id(("skeleton", app.open.number));
    if waits && ui.is_new(k) {
        ui.launch(k, 0.3, 1.0, 160.0); // (from faint, so a page that's there at once doesn't flash it)
    }
    let stand = ui.glide(k, if waits { 1.0 } else { 0.0 }, if waits { 160.0 } else { 260.0 });
    if waits {
        ui.g.push_opacity(r, stand);
        skeleton::page(app, ui, r);
        ui.g.pop_layer();
        return;
    }
    let (songs, whole, seconds) = app.open.songs();
    let album = page.collection.as_ref().is_some_and(|c| c.kind.is_album()) && page.songs.iter().all(|s| s.local_path.is_none());
    let w = r.w - 52.0;
    let big = page.banner.is_some();
    let info = rect(r.x + 225.0, 0.0, r.w - 260.0, 0.0);
    let about = Font::new(13.0, 500).wrap(if big { 4 } else { 3 });
    let about_h = if page.description.is_empty() { 0.0 } else { ui.g.measure(&page.description, &about, info.w.min(620.0)).1 + 10.0 };
    let column = 56.0 + if page.subtitle.is_empty() { 0.0 } else { 30.0 } + about_h + 33.0;
    let high = column.max(176.0);
    let head = if big { 382.0 + about_h + 66.0 } else { 29.0 + high + 22.0 + 40.0 + 18.0 };
    let bare = view == View::Releases;
    let only = bare || page.songs.is_empty() && !page.sections.is_empty() && page.image.is_none(); // a page of tiles
    let head = if bare { 112.0 + about_h } else if only { if page.subtitle.is_empty() { 84.0 } else { 108.0 } } else { head };
    // (An artist's songs go on sideways; their heading opens them as a list.)
    let shelf = page.is_artist && !songs.is_empty();
    let songs_head = if shelf { 48.0 } else { 0.0 };
    let list_h = if shelf { 232.0 } else { songs.len() as f32 * ROW };
    let story = story_height(app, ui, &page, r.w - 72.0);
    let below: f32 = page.sections.iter().map(|s| section_height(s, w)).sum::<f32>() + story;
    let tall = head + songs_head + list_h + below + 30.0;
    let sid = Ui::scroll_id(("page", app.view_at, &view), false);
    let off = ui.scroll(sid, r, tall);
    ui.fade(sid, r);
    let top = r.y - off;
    let mine = if let View::Mine(m) = &view { Some(m.clone()) } else { None };

    if off < head {
        if only {
            ui.g.text(&page.title, rect(r.x + 32.0, top + 26.0, w, 56.0), &Font::heading(38.0), p.text);
            ui.g.text(t(&page.subtitle), rect(r.x + 34.0, top + 80.0, w, 24.0), &Font::new(16.0, 500), p.subtle);
            if bare {
                ui.g.text(&page.description, rect(r.x + 34.0, top + 112.0, w.min(620.0), about_h), &about, p.subtle);
            }
        } else if big {
            artist_head(app, ui, &page, r, top);
            if about_h > 0.0 {
                ui.g.text(&page.description, rect(r.x + 28.0, top + 382.0, info.w.min(720.0), about_h), &about, p.subtle);
            }
            page_buttons(app, ui, &page, &whole, &mine, r.x + 28.0, top + 382.0 + about_h + 4.0, r);
        } else {
            let c = rect(r.x + 25.0, top + 29.0, 176.0, 176.0);
            let there = if matches!(view, View::Liked | View::Downloads) { 1.0 } else {
                let url = page.image.as_deref().map(|u| app.tile_picture(u));
                cover_there(app, ui, url.as_deref(), c)
            };
            ui.g.shadow(c, 12.0, 30.0, 6.0, 0.45 * there);
            match view {
                View::Liked => liked_tile(ui, c, 12.0, &icons::HEART_FULL),
                View::Downloads => liked_tile(ui, c, 12.0, &icons::DOWNLOAD),
                _ => {
                    let url = page.image.as_deref().map(|u| app.tile_picture(u));
                    cover(app, ui, url.as_deref(), c, 12.0);
                    let mix = if let View::Mix(title) = &view { app.home.sections.iter().flat_map(|s| &s.items).find(|i| i.kind == TileKind::Mix && i.title == *title).map(|m| m.cover_text.clone()) } else { None };
                    if let Some(words) = mix.filter(|_| app.set.mix_names) {
                        mix_words(ui, &words, c);
                    }
                }
            }
            // The words stand on the cover's lower edge.
            let mut y = top + 29.0 + high - column;
            ui.g.text(&page.title, rect(info.x, y - 3.0, info.w, 60.0), &Font::heading(42.0), p.text);
            y += 56.0;
            if !page.subtitle.is_empty() {
                let to = songs.first().filter(|_| album).cloned();
                if link(ui, id("page by"), &page.subtitle, rect(info.x, y + 5.0, info.w, 24.0), 16.0) {
                    if let Some(s) = to {
                        app.open_artist(&s);
                    }
                }
                y += 30.0;
            }
            if about_h > 0.0 {
                ui.g.text(&page.description, rect(info.x, y - 4.0, info.w.min(620.0), about_h), &about, p.subtle);
                y += about_h;
            }
            y += 6.0;
            let total = seconds;
            let long = if total >= 3600.0 { tf("{0}h {1}m", &[&(total as u64 / 3600), &(total as u64 / 60 % 60)]) } else { tf("{0}m", &[&((total / 60.0).round() as u64)]) };
            let count = match app.open.progress {
                Some((a, b)) if app.open.loading => tf("loading songs… {0} of {1}", &[&a, &b]),
                _ => if page.songs.len() == 1 { t("1 track").into() } else { tf("{0} tracks", &[&page.songs.len()]) },
            };
            let mut bx = info.x;
            for (icon, words) in [(None, page.year.clone()), (Some(&icons::NOTE), count), (Some(&icons::CLOCK), if total > 0.0 { long } else { String::new() })] {
                if words.is_empty() {
                    continue;
                }
                bx += ui.badge(&words, icon, bx, y, 1.0) + 6.0;
            }
            page_buttons(app, ui, &page, &whole, &mine, r.x + 25.0, top + 29.0 + high + 22.0, r);
        }
    }
    let mut y = top + head;
    if songs_head > 0.0 {
        let title = if page.songs_title.is_empty() { t("Songs") } else { t(&page.songs_title) };
        let used = heading(ui, title, r.x + 32.0, y + 6.0, w, 24.0);
        if let Some(all) = &page.all_songs_id {
            if heading_link(ui, id("all songs"), used, r.x + 32.0, y + 6.0) {
                app.go(View::Songs(all.clone(), page.title.clone()));
            }
        }
        y += songs_head;
    }
    ui.slide(id(("page list", &view)), (r.x, top), p.raised, false);
    if shelf && y < r.bottom() && y + list_h > r.y && song_shelf(app, ui, id(("artist songs", &view)), &songs, Some(&page.title), r.x + 32.0, y, r) {
        app.more_songs(500);
    }
    let first = ((r.y - y) / ROW).max(0.0) as usize;
    let last = if shelf { 0 } else { (((r.bottom() - y) / ROW).ceil().max(0.0) as usize).min(songs.len()) };
    for n in first..last {
        let b = rect(r.x + 17.0, y + n as f32 * ROW, r.w - 44.0, ROW);
        song_row(app, ui, &songs[n], n, b, "page", album, mine.as_deref(), || whole.to_vec());
    }
    if songs.is_empty() && !only && page.sections.is_empty() && !app.open.loading {
        let none = tf("No song here matches “{0}”.", &[&app.open.filter.text.trim()]);
        let words = if !app.open.filter.text.is_empty() { none.as_str() } else if mine.is_some() { t("This playlist is empty. Right-click any song to add it.") } else { t("Nothing here yet.") };
        ui.g.text(words, rect(r.x + 32.0, y + 12.0, w, 24.0), &Font::new(14.0, 500), p.subtle);
    }
    y += list_h;
    for (i, s) in page.sections.iter().enumerate() {
        let h = section_height(s, w);
        if ui.sees(&rect(r.x, y, r.w, h)) {
            if section(app, ui, s, id(("page", &view, i)), r.x + 32.0, y, w, r) {
                app.more_tiles(false, i);
            }
        }
        y += h;
    }
    if story > 0.0 && ui.sees(&rect(r.x, y, r.w, story)) {
        about_artist(app, ui, &page, rect(r.x + 32.0, y, r.w - 72.0, story));
    }
    ui.slide_end();
    ui.unfade();
    // Scrolled down: a slim bar keeps the name and the play button at hand.
    let stuck = ui.glide(id("stuck"), if off > head - 60.0 && !songs.is_empty() && !only { 1.0 } else { 0.0 }, 240.0);
    let back = slim_color(app, ui);
    if stuck > 0.0 {
        let b = rect(r.x, r.y - 12.0 * (1.0 - stuck), r.w, 64.0);
        ui.g.fill(b, 0.0, back.alpha(stuck));
        ui.g.fill_fade(rect(b.x, b.bottom(), b.w, 20.0), 0.0, (0.0, b.bottom()), (0.0, b.bottom() + 20.0), &[(0.0, back.alpha(stuck)), (1.0, back.alpha(0.0))]);
        let face = rect(b.x + 24.0, b.y + 12.0, 40.0, 40.0);
        ui.g.push_opacity(b, stuck);
        if stuck > 0.5 {
            ui.wall(b);
            let got = ui.press(id("stuck top"), rect(b.x, b.y, b.w - 130.0, b.h));
            if got.hover {
                ui.tip(id("stuck top"), rect(b.x + 60.0, b.y, 120.0, b.h), t("Back to the top"));
            }
            if got.clicked {
                ui.scroll_to(sid, 0.0, false);
            }
        }
        match (app.view(), &page.image) {
            (View::Liked, _) => liked_tile(ui, face, 9.0, &icons::HEART_FULL),
            (_, Some(u)) => {
                let url = app.tile_picture(u);
                cover(app, ui, Some(&url), face, 9.0);
            }
            _ => ui.note(face, 9.0, 14.0),
        }
        let line = if page.is_artist { page.subtitle.clone() } else if page.songs.len() == 1 { t("1 track").into() } else { tf("{0} tracks", &[&page.songs.len()]) };
        let words = rect(b.x + 77.0, b.y + 13.0, b.w - 77.0 - 140.0, 20.0);
        ui.g.text(&page.title, words, &Font::new(15.0, 700).of(Text::Songs), p.text);
        ui.g.text(&line, words.shift(0.0, 20.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
        let play = rect(b.right() - 26.0 - 38.0, b.y + 13.0, 38.0, 38.0);
        if ui.icon_button(id("stuck shuffle"), &icons::SHUFFLE, rect(play.x - 44.0, b.y + 14.0, 36.0, 36.0), 15.0, t("Shuffle play"), false) {
            app.play_all(whole.to_vec(), true);
        }
        let got = ui.press(id("stuck play"), play);
        let h = ui.glide(id("stuck play"), if got.hover { 1.0 } else { 0.0 }, 180.0);
        ui.g.circle(play.mid().0, play.mid().1, 19.0 + h * 0.9, p.play);
        crate::marks::play_pause(ui, play.mid(), 15.0, 0.0, p.on_accent);
        if got.clicked {
            app.play_all(whole.to_vec(), false);
        }
        ui.g.pop_layer();
    }
    // (It starts under the bar.)
    ui.scrollbar(sid, rect(r.x, r.y + 64.0 * stuck, r.w, r.h - 64.0 * stuck));
    if stand > 0.002 {
        ui.g.push_opacity(r, stand);
        skeleton::page(app, ui, r);
        ui.g.pop_layer();
    }
}

/// The slim bar's color: the page's, deep (or pale) enough for its words. Solid, so no song shows through it.
fn slim_color(app: &mut App, ui: &mut Ui) -> Color {
    let p = ui.p;
    let to = if app.set.halftone() {
        if p.light { p.accent.mix(Color::rgb(1.0, 1.0, 1.0), 0.93) } else { p.accent.mix(Color::rgb(0.0, 0.0, 0.0), 0.91) }
    } else {
        let from = app.plain_back().map(|c| c.0).or_else(|| app.mood().map(|m| m.a)).unwrap_or(Color::hex(0xFF26262C));
        let (h, s, l) = look::to_hsl(from);
        if p.light { look::from_hsl(h, s * 0.6, 0.95) } else { look::from_hsl(h, s * 0.75, (l * 0.6).clamp(0.08, 0.19)) }
    };
    let k = id("slim color");
    Color::rgb(ui.glide(k ^ 1, to.r, 500.0), ui.glide(k ^ 2, to.g, 500.0), ui.glide(k ^ 3, to.b, 500.0))
}

const BIO: Font = Font { line: 22.0, ..Font::new(14.0, 500) }.wrap(0);

fn story_height(app: &App, ui: &mut Ui, page: &Page, w: f32) -> f32 {
    if page.bio.is_empty() && page.numbers.is_empty() {
        return 0.0;
    }
    let room = (w - 52.0 - if page.image.is_some() { 178.0 } else { 0.0 }).min(820.0);
    let whole = if page.bio.is_empty() { 0.0 } else { ui.g.measure(&page.bio, &BIO, room).1 };
    let bio = if app.bio_open { whole } else { whole.min(110.0) };
    let inside = if page.numbers.is_empty() { 0.0 } else { 66.0 } + bio + if page.bio.is_empty() { 0.0 } else { 34.0 };
    30.0 + 34.0 + 14.0 + 48.0 + inside.max(if page.image.is_some() { 150.0 } else { 0.0 }) + 10.0
}

/// "About": the artist's photo, numbers and story.
fn about_artist(app: &mut App, ui: &mut Ui, page: &Page, r: Rect) {
    let p = ui.p;
    heading(ui, t("About"), r.x, r.y + 30.0, r.w, 24.0);
    let c = rect(r.x, r.y + 78.0, r.w, r.h - 88.0);
    ui.plate(c, 16.0, p.card);
    let mut x = c.x + 26.0;
    if let Some(u) = &page.image {
        cover(app, ui, Some(u), rect(x, c.y + 24.0, 150.0, 150.0), 75.0);
        x += 178.0;
    }
    let mut y = c.y + 24.0;
    let mut nx = x;
    for (n, what) in &page.numbers {
        let a = ui.g.text(n, rect(nx, y, 300.0, 36.0), &Font { display: true, ..Font::new(26.0, 700) }, p.text).0;
        let b = ui.g.text(t(what), rect(nx, y + 35.0, 300.0, 18.0), &Font::new(12.5, 500), p.subtle).0;
        nx += a.max(b) + 34.0;
    }
    if !page.numbers.is_empty() {
        y += 66.0;
    }
    if page.bio.is_empty() {
        return;
    }
    let room = (c.right() - 26.0 - x).min(820.0);
    let whole = ui.g.measure(&page.bio, &BIO, room).1;
    let long = whole > 112.0;
    let f = if app.bio_open { BIO } else { BIO.wrap(5) };
    let h = ui.g.text(&page.bio, rect(x, y, room, if app.bio_open { whole + 4.0 } else { 112.0 }), &f, p.text).1;
    y += h + 8.0;
    if long {
        let words = t(if app.bio_open { "Read less" } else { "Read more" });
        let w = ui.g.measure(words, &Font::new(13.0, 600), 0.0).0 + 22.0;
        let b = rect(x - 11.0, y, w, 28.0);
        let got = ui.press(id("bio"), b);
        if got.hover {
            ui.g.fill(b, 9.0, p.hover);
        }
        ui.g.text_mid(words, b, &Font::new(13.0, 600).center(), p.text);
        if got.clicked {
            app.bio_open = !app.bio_open;
        }
        x += w;
    }
    if page.bio_from_wikipedia {
        ui.g.text_mid(t("From Wikipedia"), rect(x, y, 200.0, 28.0), &Font::new(12.0, 500), p.faint);
    }
}

fn artist_head(app: &mut App, ui: &mut Ui, page: &Page, r: Rect, top: f32) {
    let p = ui.p;
    let b = rect(r.x, top, r.w, 396.0);
    if let Some((img, o)) = page.banner.as_deref().and_then(|u| app.images.get(&ui.g, u, r.w)) {
        ui.g.push_fade(b, false, 0.0, 240.0);
        ui.g.image(&img, b, 0.0, o);
        ui.g.pop_layer();
        ui.busy |= o < 1.0;
    }
    // The name fills the page's width, whatever its length.
    let f = skeleton::artist_font(&page.title);
    let w = r.w - 54.0;
    let h = ui.g.measure(&page.title, &f, w).1;
    let floor = top + 396.0 - 18.0;
    let y = floor - 25.0 - h;
    let halo = if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::rgb(0.0, 0.0, 0.0) };
    let words = page.title.clone();
    let area = rect(r.x + 26.0, y, w, h + 4.0);
    ui.g.blurred(id((&words, "halo")), area.inset(-20.0), 9.0, 0.5, |g| {
        g.text(&words, area, &f, halo);
    });
    ui.g.text(&page.title, area, &f, p.text);
    ui.g.text(&page.subtitle, rect(r.x + 30.0, floor - 21.0, r.w - 60.0, 24.0), &Font::new(16.0, 600), p.text);
}

fn page_buttons(app: &mut App, ui: &mut Ui, page: &Page, songs: &[Song], mine: &Option<String>, x: f32, y: f32, r: Rect) {
    let mut x = x;
    if !songs.is_empty() {
        let words = t("Play all");
        let w = ui.pill_width(words, true) + 10.0;
        if ui.pill(id("play all"), words, Some(&icons::PLAY), rect(x, y, w, 40.0), true) {
            app.play_all(songs.to_vec(), false);
        }
        x += w + 8.0;
        if ui.glass_button(id("shuffle all"), &icons::SHUFFLE, rect(x, y + 1.0, 44.0, 38.0), t("Shuffle play"), false) {
            app.play_all(songs.to_vec(), true);
        }
        x += 52.0;
        if songs.iter().any(|s| s.local_path.is_none()) && *app.view() != View::Downloads {
            use crate::downloads::State;
            let state = app.downloads.state(songs);
            let tip = match state {
                State::None => "Download all, to play offline",
                State::Busy => "Downloading. Click to pause",
                State::Paused => "Paused. Click to go on",
                State::All => "Downloaded. Click to remove the downloads",
            };
            let k = id("download all");
            let plain = rect(x, y + 1.0, 44.0, 38.0);
            let w = ui.ask_width(k, t("Remove?"), 44.0);
            let b = rect(x, plain.y, w, plain.h);
            if ui.asks(k) {
                if ui.asking(k, t("Remove?"), b, plain) {
                    app.remove_downloads(songs);
                }
            } else {
                if ui.glass_button(k, &icons::BLANK, b, t(tip), state == State::All) {
                    match state {
                        State::None => app.download(songs.to_vec(), Some(page.title.clone()).filter(|n| !n.is_empty())),
                        State::Busy => app.pause_downloads(),
                        State::Paused => app.resume_downloads(),
                        State::All => ui.ask(k),
                    }
                }
                let going = match state { State::Busy => crate::marks::Going::Yes, State::Paused => crate::marks::Going::Paused, _ => crate::marks::Going::No };
                let c = if state == State::All { ui.p.accent } else { ui.p.text };
                crate::marks::download(ui, id("download mark"), b.mid(), 26.0, 12, going, None, false, c);
            }
            x += w - 44.0;
            x += 52.0;
        }
    }
    if page.radio.is_some() {
        let words = t("Mix");
        let w = ui.pill_width(words, true);
        if ui.pill(id("artist mix"), words, Some(&icons::SPARK), rect(x, y, w, 40.0), false) {
            app.artist_mix();
        }
        x += w + 8.0;
    }
    if let Some(c) = page.collection.as_ref().filter(|_| page.is_artist) {
        let on = app.follows(&c.id);
        let tip = t(if on { "You follow them, so you'll hear about new music. Click to stop" } else { "Follow: hear about it when they release something new" });
        if ui.glass_button(id("follow"), if on { &icons::BELL_ON } else { &icons::BELL }, rect(x, y + 1.0, 44.0, 38.0), tip, on) {
            app.toggle_follow();
        }
        x += 52.0;
    }
    if let Some(c) = page.collection.as_ref().filter(|_| !page.is_artist) {
        let kept = app.is_kept(&c.id);
        if ui.glass_button(id("keep"), if kept { &icons::CHECK } else { &icons::ADD }, rect(x, y + 1.0, 44.0, 38.0), t(if kept { "In your Library" } else { "Add to Library" }), kept) {
            app.toggle_kept();
        }
        x += 52.0;
    }
    if let Some(m) = mine {
        if ui.glass_button(id("edit"), &icons::EDIT, rect(x, y + 1.0, 44.0, 38.0), t("Edit"), false) {
            app.edit_playlist(Some(m.clone()), vec![]);
        }
        x += 52.0;
    }
    // At the other end: finding a song, the order, and the rest.
    let right = r.right() - 35.0;
    if !songs.is_empty() && ui.glass_button(id("page more"), &icons::MORE, rect(right - 44.0, y + 1.0, 44.0, 38.0), t("More"), false) {
        let items = app.page_menu(songs.to_vec());
        app.show_menu((right - 200.0, y + 46.0), items);
    }
    if page.songs.len() > 1 && !page.is_artist {
        let (sort, down) = (app.open.sort, app.open.sort_down);
        let album = page.collection.as_ref().is_some_and(|c| c.kind.is_album());
        if ui.glass_button(id("page sort"), &icons::SORT, rect(right - 96.0, y + 1.0, 44.0, 38.0), t("Sort"), sort != 0 || down) {
            let own = match app.view() {
                _ if album => "Album order",
                View::Liked | View::Downloads => "Newest first",
                View::Mine(_) => "Playlist order",
                _ if page.collection.is_some() => "Playlist order",
                _ => "As listed",
            };
            let mut all = vec![(0u8, own)];
            if mine.is_some() {
                all.push((5, "Newest first"));
            }
            all.extend([(1, "Title"), (2, "Artist")]);
            if !album {
                all.push((3, "Album"));
            }
            all.push((4, "Length"));
            // Picking it again turns it round.
            let items = all.into_iter().map(|(i, name)| {
                let words = if sort == i { format!("{} {}", t(name), if down { "↑" } else { "↓" }) } else { t(name).into() };
                Item::Do(if sort == i { &icons::CHECK } else { &icons::SORT }, words, Box::new(move |a: &mut App| (a.open.sort, a.open.sort_down) = (i, sort == i && !down)))
            }).collect();
            app.show_menu((right - 252.0, y + 46.0), items);
        }
        let w = (right - 105.0 - x - 20.0).min(234.0);
        if w > 120.0 {
            let mut e = std::mem::take(&mut app.open.filter);
            ui.input_quiet(id("page filter"), rect(right - 105.0 - w, y + 1.0, w, 38.0), &mut e, t(if album { "Find in album" } else { "Find a song" }), 13.5, Some(&icons::SEARCH));
            app.open.filter = e;
        }
    }
}

// ---------------------------------------------------------------- the player bar

/// Play and pause, in a circle.
/// How big the circle behind play is, against the button.
pub fn circle(s: &Settings) -> f32 {
    (s.play_circle.clamp(CIRCLES.0, CIRCLES.1) / 100.0) as f32
}
/// Play without its circle, like the buttons next to it.
pub fn plain_play(s: &Settings) -> bool {
    s.play_look == "plain" || s.play_look != "circle" && !s.halftone()
}

pub const CIRCLES: (f64, f64, f64) = (55.0, 120.0, 5.0);

pub fn play_button(app: &mut App, ui: &mut Ui, i: u64, b: Rect, size: f32) {
    let p = ui.p;
    let (x, y) = b.mid();
    let got = ui.press(i, b);
    // How much of the button its circle takes. The sign on it stays as it is.
    let part = ui.glide(i ^ 6, circle(&app.set), 160.0);
    let plain = ui.glide(i ^ 7, if plain_play(&app.set) { 1.0 } else { 0.0 }, 220.0);
    // (Cinema's buttons are large and bright.)
    let (around, bright) = (b, b.w > 50.0);
    let b = rect(x - b.w / 2.0 * part, y - b.h / 2.0 * part, b.w * part, b.h * part);
    let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 180.0);
    let d = ui.glide(i ^ 1, if got.down && got.hover { 1.0 } else { 0.0 }, if got.down { 90.0 } else { 320.0 });
    ui.g.push_move(scaled((1.0 + 0.06 * h) * (1.0 - (5.0 / b.w).clamp(0.006, 0.1) * d), x, y));
    if plain > 0.5 {
        ui.light(i, around.inset(around.w * 0.06), around.w * 0.44, got.hover);
    }
    let there = 1.0 - plain;
    ui.g.circle(x, y, b.w / 2.0 * (0.7 + 0.3 * there), p.play.fade(there));
    // A soft highlight on top, like light catching glass.
    let white = Color::rgb(1.0, 1.0, 1.0);
    ui.g.fill_fade(b, b.w / 2.0, (0.0, b.y), (0.0, b.bottom()), &[(0.0, white.alpha(0.2 * h * there)), (0.7, white.alpha(0.0))]);
    // While a song loads it's grayed out and shows pause already; the gray fades away once it plays.
    let coming = app.now_loading();
    let gray = ui.glide(i ^ 4, if coming { 1.0 } else { 0.0 }, if coming { 120.0 } else { 500.0 });
    ui.g.circle(x, y, b.w / 2.0, Color::hex(0xFF77777D).fade(gray * there));
    let t = ui.glide(i ^ 2, if app.playing() || coming { 1.0 } else { 0.0 }, 320.0);
    let alone = if bright { p.text } else { p.subtle.mix(p.text, h) }.fade(1.0 - 0.55 * gray);
    // (It's made of two halves. In a color that's see-through they'd show where they overlap, so all of it is.)
    let c = p.on_accent.mix(alone, plain);
    ui.g.push_opacity(around, c.a);
    crate::marks::play_pause(ui, (x, y), size * (1.0 + 0.3 * plain), t, c.alpha(1.0));
    ui.g.pop_layer();
    ui.g.pop_move();
    if got.clicked {
        app.toggle_play();
    }
}

/// The song's line: drag it to another moment. Returns the moment shown.
pub fn seek_line(app: &mut App, ui: &mut Ui, r: Rect, key: &str) -> f64 {
    seek_line_of(app, ui, r, key, 4.0)
}

/// The same, this thick.
pub fn seek_line_of(app: &mut App, ui: &mut Ui, r: Rect, key: &str, thick: f32) -> f64 {
    if app.set.bar_wave {
        // (In cinema there's room for it to be higher.)
        let more = if key == "cinema" { 9.0 } else if key == "bar" { 2.0 } else { 0.0 };
        return crate::shape::line(app, ui, rect(r.x, r.y - more, r.w, r.h + 2.0 * more), key);
    }
    let at = app.position();
    let length = app.now_length().max(0.001);
    let (dragged, dropped) = ui.slider_of(id((key, "seek")), r, (at / length) as f32, thick);
    if let (Some(v), true) = (dragged, dropped) {
        app.seek(v as f64 * length);
    }
    dragged.map_or(at, |v| v as f64 * length)
}

/// `k` is how big it is.
pub fn volume(app: &mut App, ui: &mut Ui, x: f32, y: f32, w: f32, k: f32, key: &str) {
    let v = app.now_volume();
    let icon = if v <= 0.001 { &icons::MUTED } else if v < 0.5 { &icons::VOLUME_LOW } else { &icons::VOLUME };
    let i = id((key, "mute"));
    // Next to those buttons, it's in their size and color.
    let (size, c) = if key == "bar" {
        let tone = Inks::of(&app.set.player_icons, &ui.p, &ui.cover).at(5, 6);
        (14.0 * k * app.set.player_icons.large(), if tone.rest == ui.p.subtle { tone.rest } else { tone.rest.mix(tone.over, ui.lit(i)) })
    } else {
        (14.0 * k, ui.p.subtle)
    };
    if ui.icon_button_in(i, icon, rect(x, y - 14.0 * k, 28.0 * k, 28.0 * k), size, t("Mute / unmute"), c, 14.0 * k) {
        let was = ui.scrolls.get(&(i ^ 9)).map_or(0.5, |s| s.at as f64);
        if v > 0.001 {
            ui.scrolls.insert(i ^ 9, crate::ui::Scroll { at: v as f32, ..Default::default() });
        }
        app.set_volume(if v > 0.001 { 0.0 } else { was.max(0.05) });
    }
    if let (Some(v), _) = ui.slider(id((key, "volume")), rect(x + 32.0 * k, y - 8.0, w, 16.0), v as f32) {
        app.set_volume(v as f64);
    }
}

/// The small pill at the top: a circle while something is being done, which turns into a check mark.
pub fn notice(app: &mut App, ui: &mut Ui) {
    use crate::marks::{Said, Sign};
    if app.notice.is_none() && !app.pill.shown(ui.now) {
        return;
    }
    let said = app.notice.as_ref().map(|n| Said {
        text: n.text.clone(),
        sign: match n.tone { Tone::Busy => Sign::Busy, Tone::Done => Sign::Done, Tone::Bad => Sign::Error, Tone::Plain => Sign::Info },
        part: n.part,
        number: n.number,
    });
    // The background's own color, deep enough for white words.
    let color = if app.notice.as_ref().is_some_and(|n| n.tone == Tone::Bad) {
        Color::hex(0xFFD42F37)
    } else if app.set.halftone() {
        ui.dark.accent.mix(Color::rgb(0.0, 0.0, 0.0), 0.74)
    } else {
        let from = app.plain_back().map(|c| c.0).or_else(|| app.mood().map(|m| m.a)).unwrap_or(Color::hex(0xFF24242B));
        let (h, s, l) = look::to_hsl(from);
        look::from_hsl(h, s * 0.8, (l * 0.8).clamp(0.13, 0.27))
    };
    let mut pill = std::mem::take(&mut app.pill);
    let at = pill.draw(ui, said, color);
    app.pill = pill;
    let (Some(b), Some((number, clicks, tip))) = (at, app.notice.as_ref().map(|n| (n.number, n.click.is_some(), n.tip))) else { return };
    let got = if clicks { ui.press(id(("notice", number)), b) } else { Default::default() };
    if got.hover && !tip.is_empty() {
        ui.tip(id(("notice", number)), b, t(tip));
    }
    if got.clicked {
        if let Some(f) = app.notice.take().and_then(|n| n.click) {
            f(app);
        }
    }
}

// ---------------------------------------------------------------- stats for nerds

fn stats(app: &mut App, ui: &mut Ui) {
    let p = ui.p;
    app.frames.0 += 1;
    let since = app.frames.1.elapsed().as_secs_f32();
    if since >= 0.5 {
        app.frames = (0, std::time::Instant::now(), app.frames.0 as f32 / since);
    }
    let lines = app.stats_lines();
    let (f, vf) = (Font::new(12.0, 600), Font { line: 19.0, ..Font::new(12.0, 600) }.wrap(0));
    let name_w = lines.iter().map(|l| ui.g.measure(&l.0, &f, 0.0).0).fold(82.0, f32::max) + 12.0;
    let room = 430.0 - 30.0 - name_w;
    let highs: Vec<f32> = lines.iter().map(|l| ui.g.measure(&l.1, &vf, room).1.max(19.0)).collect();
    let h = 12.0 + 27.0 + highs.iter().sum::<f32>() + 14.0;
    let r = rect(ui.w - 430.0 - 22.0, TITLE + 14.0, 430.0, h);
    ui.wall(r);
    ui.g.fill(r, 14.0, if p.light { Color::hex(0xF5FAFAFC) } else { Color::hex(0xF2131413) });
    ui.g.edge(r, 14.0, 1.0, p.divider);
    ui.g.text(t("Stats for nerds"), rect(r.x + 16.0, r.y + 12.0, 200.0, 20.0), &Font::new(13.5, 700), p.text);
    if ui.icon_button(id("stats close"), &icons::CLOSE, rect(r.right() - 34.0, r.y + 10.0, 24.0, 24.0), 9.0, "", false) {
        app.set.show_stats = false;
        app.save_settings();
    }
    let mut y = r.y + 39.0;
    for ((name, value), h) in lines.iter().zip(highs) {
        ui.g.text(name, rect(r.x + 16.0, y + 1.5, name_w, 19.0), &f, p.subtle);
        ui.g.text(value, rect(r.x + 16.0 + name_w, y, room, h), &vf, p.text);
        y += h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, album: &str) -> Song {
        std::sync::Arc::new(crate::model::Track { title: title.into(), artist: artist.into(), album: album.into(), ..Default::default() })
    }

    /// An album of your songs that was taken out stays out, whichever songs of it come later, and takes no other one with it.
    #[test]
    fn a_hidden_album_stays_hidden() {
        let mut songs = vec![song("Burn", "¥$, Kanye West, Ty Dolla $ign", "VULTURES 1"), song("Carnival", "Kanye West", "VULTURES 1 (Deluxe)"), song("Hello", "Somebody Else", "Vultures 1")];
        let all = albums_of(songs.clone());
        assert_eq!(all.len(), 2, "two albums that only share a name");
        let hidden = vec![all.iter().find(|a| a.songs.len() == 2).unwrap().away()];
        songs.push(song("Paperwork", "Ty Dolla $ign, Kanye West", "VULTURES 1"));
        songs.push(song("Paperwork 2", "Ty Dolla $ign", "VULTURES 1"));
        let left: Vec<String> = albums_of(songs).into_iter().filter(|a| !a.is_away(&hidden)).map(|a| a.artist()).collect();
        assert_eq!(left, ["Somebody Else"]);
        // Nobody on it has a name with letters in it.
        let odd = albums_of(vec![song("A", "¥$", "Odd")]);
        assert!(odd[0].is_away(&[odd[0].away()]) && !odd[0].is_away(&["odd|somebody".into()]));
    }
}
