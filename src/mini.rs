// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What the miniplayer shows. A wide one has the cover on the left, a tall or square one has it on top; the buttons,
//! the times and the line being sung come in when there's room. (Its window is in win.rs.)

use crate::app::{App, Repeat, WindowAction};
use crate::gfx::*;
use crate::icons;
use crate::lang::t;
use crate::look::{self, palette};
use crate::screens;
use crate::ui::{Ui, id};

#[derive(Default)]
pub struct Mini {
    pub back: Option<(String, Image)>,
    /// The pointer is on it.
    pub over: bool,
    /// What's said in the middle of the cover, and until when.
    pub note: Option<(String, f64)>,
    pub cover: Rect,
}

pub fn draw(app: &mut App, ui: &mut Ui, m: &mut Mini) {
    let (w, h) = (ui.w, ui.h);
    let all = rect(0.0, 0.0, w, h);
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    let black = |a: f32| Color::rgb(0.0, 0.0, 0.0).alpha(a);
    let halftone = app.set.halftone();
    let accent = app.accent(false);
    ui.p = palette(halftone, false, accent);
    ui.dark = ui.p;
    let p = ui.p;

    if m.over {
        ui.g.live.push(all); // long words travel while the pointer is anywhere on it
    }
    // Its colors are the cover's.
    let (mut a, mut b) = app.mood().map_or((Color::hex(0xFF26262C), Color::hex(0xFF141418)), |m| (m.a, m.b));
    if halftone {
        (a, b) = (accent.mix(black(1.0), 0.78), Color::hex(0xFF070807));
    }
    if app.set.mini_back == "plain" {
        (a, b) = (Color::hex(0xFF121215), Color::hex(0xFF121215));
    }
    ui.g.clear(b);
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (w, h), &[(0.0, a), (1.0, b)]);
    if app.set.mini_back == "cover" {
        let url = if app.mood().is_some() { app.mood_shown.clone() } else { app.backdrop_url().unwrap_or_default() };
        if m.back.as_ref().is_none_or(|b| b.0 != url) {
            m.back = app.mood().and_then(|x| ui.g.upload(&x.blur)).map(|i| (url, i));
        }
        if let Some((_, i)) = &m.back {
            let side = w.max(h) + 40.0;
            ui.g.image_smooth(i, rect(-20.0, -20.0, side, side), 0.85);
            ui.g.fill(all, 0.0, black(0.45));
        }
    }
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (0.0, h), &[(0.0, black(0.0)), (0.3, black(0.0)), (1.0, black(0.5))]);

    let wide = w > h * 1.25;
    let pad = if w.min(h) < 200.0 { 10.0 } else { 16.0 };
    let has_line = app.set.mini_lyrics;
    let (title, artist, line, controls, times, sung) = if wide {
        ((h / 8.0).clamp(13.0, 22.0), (h / 11.0).clamp(11.0, 16.0), (h / 10.0).clamp(11.5, 17.0), h >= if has_line { 182.0 } else { 150.0 } && w >= 360.0, h >= if has_line { 208.0 } else { 120.0 }, h >= 110.0)
    } else {
        ((w / 17.0).clamp(12.0, 24.0), (w / 24.0).clamp(11.0, 16.0), (w / 21.0).clamp(11.5, 19.0), w >= 250.0 && h >= 300.0, h >= 260.0, h >= 230.0)
    };
    let sung = sung && has_line && app.lines().iter().any(|l| l.time.is_some());
    let line_h = line * if wide { 1.45 } else { 2.6 };
    let top_gap = if wide { 0.0 } else if w < 260.0 { 8.0 } else { 14.0 };
    let info_h = top_gap + title * 1.33 + 2.0 + artist * 1.33 + if sung { 8.0 + line_h } else { 0.0 } + 26.0 + if times { 17.0 } else { 0.0 } + if controls { 48.0 } else { 0.0 };
    let (cover_room, info) = if wide {
        let c = rect(pad, pad, h - 2.0 * pad, h - 2.0 * pad);
        let x = c.right() + pad;
        (c, rect(x, pad + (h - 2.0 * pad - info_h) / 2.0, w - x - pad, info_h))
    } else {
        (rect(pad, pad, w - 2.0 * pad, h - 2.0 * pad - info_h), rect(pad, h - pad - info_h, w - 2.0 * pad, info_h))
    };
    let side = cover_room.w.min(cover_room.h);
    m.cover = Rect::default();
    if side >= 36.0 {
        let c = cover_room.center(side, side);
        m.cover = c;
        ui.g.shadow(c, 8.0, 24.0, 4.0, 0.45);
        match app.current.clone() {
            Some(s) => screens::song_cover(app, ui, &s, c, 8.0),
            None => ui.note(c, 8.0, 28.0),
        }
    }
    let middle = u8::from(!wide);
    let mut y = info.y + top_gap;
    let song = app.current.clone();
    let name = song.as_ref().map_or(t("Nothing playing").to_string(), |s| s.title.clone());
    ui.g.text(&name, rect(info.x, y, info.w, title * 1.4), &Font { align: middle, ..Font::new(title, 700) }, p.text);
    y += title * 1.33 + 2.0;
    if let Some(s) = &song {
        ui.g.text(&s.artist, rect(info.x, y, info.w, artist * 1.4), &Font { align: middle, ..Font::new(artist, 500) }, white(0.8));
    }
    y += artist * 1.33;
    if sung {
        y += 8.0;
        let at = app.position() - app.lyrics_shift();
        let now = app.lines().iter().rposition(|l| l.time.is_some_and(|t| t <= at));
        let words = now.map(|i| &app.lines()[i]).filter(|l| !l.is_break).map(|l| l.text.clone()).unwrap_or_default();
        let k = id("mini line");
        let n = now.unwrap_or(9999) as f32;
        if ui.glide(k ^ 1, n, 1.0) != n {
            ui.launch(k, 0.0, 1.0, 320.0);
        }
        let v = ui.glide(k, 1.0, 320.0);
        let f = Font { align: middle, ..Font::new(line, 600) };
        let f = if wide { f } else { f.wrap(2) };
        ui.g.text(&words, rect(info.x, y + 7.0 * (1.0 - v), info.w, line_h), &f, p.text.fade(v));
        y += line_h;
    }
    // The buttons can go away while the pointer is somewhere else.
    let shown = ui.glide(id("mini buttons"), if m.over || !app.set.mini_quiet { 1.0 } else { 0.0 }, 320.0);
    if shown > 0.0 {
        if shown < 1.0 {
            ui.g.push_opacity(all, shown);
        }
        y += 10.0;
        let at = screens::seek_line(app, ui, rect(info.x, y, info.w, 16.0), "mini");
        y += 16.0;
        if times {
            let f = Font::new(11.0, 500);
            ui.g.text(&crate::model::clock(at), rect(info.x, y + 2.0, 60.0, 15.0), &f, white(0.7));
            ui.g.text(&crate::model::clock(app.length), rect(info.right() - 60.0, y + 2.0, 60.0, 15.0), &f.right(), white(0.7));
            y += 17.0;
        }
        if controls {
            buttons(app, ui, rect(info.x, y + 6.0, info.w, 42.0));
        }
        if shown < 1.0 {
            ui.g.pop_layer();
        }
    }
    // The corner buttons, under the pointer.
    let here = ui.glide(id("mini corner"), if m.over { 1.0 } else { 0.0 }, 160.0);
    if here > 0.0 {
        for (n, (icon, tip)) in [(&icons::FULL_SCREEN, "Open full player"), (&icons::CLOSE, "Close miniplayer (music keeps playing)")].into_iter().enumerate() {
            let r = rect(w - 6.0 - 60.0 + 32.0 * n as f32, 6.0, 28.0, 28.0);
            ui.g.circle(r.mid().0, r.mid().1, 14.0, black(0.35 * here));
            if ui.icon_button_in(id(("mini corner", n)), icon, r, 12.0 - n as f32, t(tip), white(here), 14.0) {
                app.mini = false;
                if n == 0 {
                    app.actions.push(WindowAction::Show);
                }
            }
        }
    }
    if let Some((words, until)) = m.note.clone() {
        let o = ui.glide(id("mini note"), if ui.now < until { 1.0 } else { 0.0 }, 220.0);
        if o > 0.0 {
            let f = Font::new(12.5, 600);
            let n = ui.g.measure(&words, &f, 0.0).0 + 24.0;
            let c = if side >= 36.0 { m.cover } else { all };
            let b = c.center(n, 30.0);
            ui.g.fill(b, 14.0, black(0.78 * o));
            ui.g.text_mid(&words, b, &f.center(), white(o));
            ui.busy = true;
        } else if ui.now > until + 0.5 {
            m.note = None;
        }
    }
    app.images.tidy();
}

fn buttons(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let soft = Color::rgb(1.0, 1.0, 1.0).alpha(0.9);
    let (x, y) = r.mid();
    if let Some(s) = app.current.clone() {
        let liked = app.is_liked(&s);
        if screens::heart(ui, id("mini heart"), rect(r.x - 6.0, y - 18.0, 36.0, 36.0), liked, 16.0) {
            app.toggle_like(&s);
        }
    }
    let at = |cx: f32, s: f32| rect(cx - s / 2.0, y - s / 2.0, s, s);
    if ui.icon_button_in(id("mini back"), &icons::PREVIOUS, at(x - 49.0, 36.0), 16.0, t("Previous"), soft, 18.0) {
        app.previous();
    }
    screens::play_button(app, ui, id("mini play"), at(x, 42.0), 17.0);
    if ui.icon_button_in(id("mini on"), &icons::NEXT, at(x + 49.0, 36.0), 16.0, t("Next"), soft, 18.0) {
        app.skip(true);
    }
    let icon = if app.repeat == Repeat::One { &icons::REPEAT_ONE } else { &icons::REPEAT };
    let c = if app.repeat == Repeat::Off { look::Palette::default_soft() } else { p.accent };
    if ui.icon_button_in(id("mini repeat"), icon, at(r.right() - 12.0, 36.0), 14.0, t("Repeat"), c, 18.0) {
        app.cycle_repeat();
    }
}
