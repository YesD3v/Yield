// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The menu of the tray icon: the playing song on top, what can be opened, and Quit. (Its window is in win.rs.)
//! In Halftone it's gray; in Liquid glass it has the background's colors, the cover's or the ones set.

use crate::app::{App, Overlay, WindowAction};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::t;
use crate::look::palette;
use crate::model::clock;
use crate::screens;
use crate::ui::{Key, Ui, id};

pub const WIDTH: f32 = 304.0;
/// Around the menu, for its shadow.
pub const MARGIN: f32 = 24.0;
const ROUND: f32 = 16.0;
const ROW: f32 = 36.0;
const PAD: f32 = 14.0;

#[derive(Default)]
pub struct Tray {
    back: Option<(String, Image)>,
    /// The row picked with the arrow keys.
    pick: Option<usize>,
    /// Something was picked: it goes away.
    pub done: bool,
}

const ITEMS: [(&Icon, &str); 3] = [(&icons::OPEN, "Open Yield"), (&icons::MINI, "Miniplayer"), (&icons::SETTINGS, "Settings")];

fn player_height(app: &App) -> f32 {
    if app.current.is_some() { PAD + 56.0 + 12.0 + 16.0 + 16.0 + 8.0 + 42.0 + 14.0 } else { PAD + 44.0 + 12.0 }
}

pub fn height(app: &App) -> f32 {
    player_height(app) + 1.0 + 6.0 + ITEMS.len() as f32 * ROW + 6.0 + 1.0 + 8.0 + 38.0 + 9.0
}

fn ground(app: &mut App, ui: &mut Ui, m: &mut Tray) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    let light = ui.p.light;
    if app.set.halftone() {
        return ui.g.fill(all, 0.0, Color::hex(if light { 0xFFF6F6F7 } else { 0xFF18181A }));
    }
    let soft = |c: Color, by: f32| if light { c.mix(Color::hex(0xFFFFFFFF), by) } else { c };
    if let Some((a, b)) = app.plain_back() {
        ui.g.fill(all, 0.0, b);
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, soft(a, 0.58)), (1.0, soft(b, 0.74))]);
    } else {
        let (a, b, c) = app.mood().map_or((Color::hex(0xFF26262C), Color::hex(0xFF141418), Color::hex(0xFF1C1C21)), |m| (m.a, m.b, m.c));
        ui.g.fill(all, 0.0, b);
        let url = app.mood_shown.clone();
        if m.back.as_ref().is_none_or(|b| b.0 != url) {
            if let Some(i) = app.mood().and_then(|x| ui.g.upload(&x.blur)) {
                m.back = Some((url, i));
                ui.launch(id("tray back"), 0.0, 1.0, 600.0);
            }
        }
        let v = ui.glide(id("tray back"), 1.0, 600.0);
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, a), (1.0, b)]);
        if let Some((_, i)) = &m.back {
            let side = ui.h.max(ui.w) + 80.0;
            ui.g.image_smooth(i, rect(-40.0, -40.0, side, side), v);
        }
        let tint = app.set.backdrop_tint as f32 / 100.0;
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, ui.h), &[(0.0, a.alpha(tint)), (0.5, c.alpha(tint)), (1.0, b.alpha(tint))]);
    }
    if light {
        ui.g.fill(all, 0.0, Color::hex(0xFFFCFCFE).alpha(0.62));
    } else {
        ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.36));
    }
}

/// `solid`: how much of it can be seen, while it comes and goes.
pub fn draw(app: &mut App, ui: &mut Ui, m: &mut Tray, solid: f32) {
    ui.g.wear(&app.dress());
    let light = app.is_light();
    let halftone = app.set.halftone();
    // Gray in Halftone, whatever the cover's color.
    let accent = if halftone { Color::hex(if light { 0xFF3A3A3E } else { 0xFFD9D9DC }) } else { app.accent(light) };
    ui.p = palette(halftone, light, accent);
    ui.dark = palette(halftone, false, accent);
    let all = rect(0.0, 0.0, ui.w, ui.h);
    ui.g.shadow(all.inset(2.0), ROUND, 26.0, 5.0, 0.5 * solid);
    ui.g.push_round(all, ROUND, solid);
    ground(app, ui, m);
    let p = ui.p;
    let (w, x) = (ui.w, PAD);
    // It rises into place.
    if ui.is_new(id("tray in")) {
        ui.launch(id("tray in"), 1.0, 0.0, 320.0);
    }
    let rise = ui.glide(id("tray in"), 0.0, 320.0);
    ui.g.push_move(moved(0.0, 12.0 * rise));

    player(app, ui, rect(x, PAD, w - 2.0 * PAD, player_height(app) - PAD));

    let mut y = player_height(app);
    ui.g.fill(rect(x, y, w - 2.0 * x, 1.0), 0.0, p.divider);
    y += 7.0;
    for k in std::mem::take(&mut ui.keys) {
        let last = ITEMS.len();
        match k.key {
            Key::Down => m.pick = Some(m.pick.map_or(0, |n| (n + 1) % (last + 1))),
            Key::Up => m.pick = Some(m.pick.map_or(last, |n| (n + last) % (last + 1))),
            Key::Enter => {
                if let Some(n) = m.pick {
                    choose(app, m, n);
                }
            }
            _ => {}
        }
    }
    ui.slide(id("tray rows"), (0.0, 0.0), p.hover, false);
    for (n, (icon, words)) in ITEMS.into_iter().enumerate() {
        let b = rect(7.0, y, w - 14.0, ROW);
        let k = id(("tray", n));
        let got = ui.press(k, b);
        if got.hover {
            m.pick = None;
        }
        let lit = got.hover || m.pick == Some(n);
        if lit {
            ui.g.live.push(b);
        }
        ui.light(k, b, 9.0, lit);
        let on = n == 1 && app.mini;
        let h = ui.glide(k ^ 1, if lit || on { 1.0 } else { 0.0 }, 140.0);
        let c = p.subtle.mix(p.text, h);
        ui.g.icon(icon, rect(b.x + 8.0, b.y, 20.0, b.h), 14.0, if on { p.accent } else { c });
        ui.g.text_mid(t(words), rect(b.x + 40.0, b.y, b.w - 70.0, b.h), &Font::new(13.5, 600), c);
        if on {
            ui.g.icon(&icons::CHECK, rect(b.right() - 30.0, b.y, 20.0, b.h), 12.0, p.accent);
        }
        if got.clicked {
            choose(app, m, n);
        }
        y += ROW;
    }
    ui.slide_end();
    y += 6.0;
    ui.g.fill(rect(x, y, w - 2.0 * x, 1.0), 0.0, p.divider);
    y += 9.0;

    // Quit: red, and filled under the pointer.
    let b = rect(9.0, y, w - 18.0, 38.0);
    let k = id("tray quit");
    let got = ui.press(k, b);
    if got.hover {
        m.pick = None;
    }
    let h = ui.glide(k, if got.hover || m.pick == Some(ITEMS.len()) { 1.0 } else { 0.0 }, 160.0);
    let d = ui.glide(k ^ 1, if got.down && got.hover { 1.0 } else { 0.0 }, 120.0);
    let red = Color::hex(0xFFD42F37);
    let ink = Color::hex(if light { 0xFFC5221F } else { 0xFFFF8A8A }).mix(Color::rgb(1.0, 1.0, 1.0), h);
    ui.g.push_move(scaled(1.0 - 0.02 * d, b.mid().0, b.mid().1));
    ui.g.fill(b, 10.0, red.alpha(0.16 + 0.84 * h));
    let f = Font::new(13.5, 700);
    let words = t("Quit");
    let wide = ui.g.measure(words, &f, 0.0).0 + 24.0;
    let left = b.mid().0 - wide / 2.0;
    ui.g.icon(&icons::CLOSE, rect(left, b.y, 16.0, b.h), 12.0, ink);
    ui.g.text_mid(words, rect(left + 24.0, b.y, wide, b.h), &f, ink);
    ui.g.pop_move();
    if got.clicked {
        choose(app, m, ITEMS.len());
    }
    ui.g.pop_move();
    ui.g.edge(all, ROUND, 1.0, p.divider);
    ui.g.pop_layer();
    app.images.tidy();
}

fn choose(app: &mut App, m: &mut Tray, n: usize) {
    m.done = true;
    match n {
        0 => app.actions.push(WindowAction::Show),
        1 => app.mini = !app.mini,
        2 => {
            (app.overlay, app.cinema, app.settings_page) = (Overlay::Settings, false, "you".into());
            app.actions.push(WindowAction::Show);
        }
        _ => app.actions.push(WindowAction::Quit),
    }
}

/// The playing song, its line and the media keys, as in the player bar.
fn player(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let Some(s) = app.current.clone() else {
        ui.note(rect(r.x, r.y, 44.0, 44.0), 9.0, 15.0);
        ui.g.text_mid(t("Nothing playing"), rect(r.x + 58.0, r.y, r.w - 58.0, 44.0), &Font::new(14.0, 600), p.subtle);
        return;
    };
    let c = rect(r.x, r.y, 56.0, 56.0);
    ui.g.shadow(c, 10.0, 18.0, 4.0, 0.35);
    screens::song_cover(app, ui, &s, c, 10.0);
    // A new song's words come in from the side.
    let k = (id(("tray words", s.key())) % 9973) as f32;
    if ui.glide(id("tray song"), k, 1.0) != k {
        ui.launch(id("tray swap"), 1.0, 0.0, 420.0);
    }
    let v = ui.glide(id("tray swap"), 0.0, 420.0);
    let left = c.right() + 13.0;
    let room = r.right() - left - 36.0;
    let mark = if s.is_explicit == Some(true) { 19.0 } else { 0.0 };
    let used = ui.g.text(&s.title, rect(left + 14.0 * v, r.y + 9.0, room - mark, 20.0), &Font::new(14.5, 700).of(Text::Songs), p.text.fade(1.0 - v)).0;
    if mark > 0.0 {
        ui.explicit_mark(left + used + 6.0, r.y + 13.0);
    }
    ui.g.text(&s.artist, rect(left + 14.0 * v, r.y + 31.0, room, 18.0), &Font::new(12.5, 500).of(Text::Details), p.subtle.fade(1.0 - v));
    ui.hit(id("tray words"), rect(r.x, r.y, r.w - 36.0, 56.0)); // (so they travel under the pointer, if they're long)
    let liked = app.is_liked(&s);
    if screens::heart(ui, id("tray heart"), rect(r.right() - 32.0, r.y + 11.0, 34.0, 34.0), liked, 15.0) {
        app.toggle_like(&s);
    }
    let y = r.y + 68.0;
    let at = screens::seek_line(app, ui, rect(r.x, y, r.w, 16.0), "tray");
    let f = Font::new(11.0, 500);
    ui.g.text(&clock(at), rect(r.x, y + 16.0, 60.0, 15.0), &f, p.subtle);
    ui.g.text(&clock(app.length), rect(r.right() - 60.0, y + 16.0, 60.0, 15.0), &f.right(), p.subtle);
    crate::bar::transport(app, ui, (r.mid().0, y + 16.0 + 16.0 + 8.0 + 21.0), &crate::bar::Keys::usual(1.0), "tray");
}
