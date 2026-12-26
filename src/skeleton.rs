// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What a page looks like while it's on its way: every shape stands where the real one comes. (The places are those of
//! `screens`: a page that's laid out differently there is to be changed here too.)

use crate::app::{App, View};
use crate::gfx::*;
use crate::lang::t;
use crate::links::{self, Link};
use crate::ui::Ui;

pub const ROW: f32 = 52.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Artist,
    /// Songs under a cover; an album's have no covers of their own.
    Songs { album: bool },
    /// Rows of tiles under a title, or (`all`) every tile of one row.
    Tiles { all: bool },
}

fn kind(v: &View) -> Kind {
    match v {
        View::Artist(_) | View::NamedArtist(_) => Kind::Artist,
        View::Album(_) | View::Named(..) => Kind::Songs { album: true },
        View::Browse(id, ..) => Kind::Tiles { all: !id.starts_with("FEmusic") },
        View::Link(url) => match links::parse(url) {
            Some(Link::Channel(_)) => Kind::Artist,
            Some(Link::Album(_)) => Kind::Songs { album: true },
            Some(Link::Spotify { kind, .. } | Link::Deezer { kind, .. } | Link::Apple { kind, .. }) => Kind::Songs { album: kind == "album" },
            _ => Kind::Songs { album: false },
        },
        _ => Kind::Songs { album: false },
    }
}

/// How an artist's name is written over their picture.
pub fn artist_font(name: &str) -> Font {
    let size = match name.chars().count() { 0..=9 => 88.0, 10..=13 => 74.0, 14..=18 => 60.0, 19..=26 => 46.0, _ => 36.0 };
    Font { stretch: 1.14, ..Font { display: true, ..Font::new(size, 900) } }.wrap(2)
}

/// Widths that differ from row to row, so they don't look stamped out.
fn some(n: usize, most: f32) -> f32 {
    most * [0.72, 0.5, 0.94, 0.62, 0.83, 0.44, 1.0, 0.57][n % 8]
}

pub fn page(app: &App, ui: &mut Ui, r: Rect) {
    let view = app.view();
    let known = match view {
        View::NamedArtist(n) | View::Named(n, _) | View::Browse(_, _, n) => n.as_str(),
        _ => app.open.name.as_str(),
    };
    let w = r.w - 52.0;
    match kind(view) {
        Kind::Artist => {
            // The picture, fading down.
            let b = rect(r.x, r.y, r.w, 396.0);
            ui.g.push_fade(b, false, 0.0, 240.0);
            ui.ghost(b, 0.0);
            ui.g.pop_layer();
            let name = if known.is_empty() { "An artist" } else { known };
            let f = artist_font(name);
            let (tw, th) = ui.g.measure(name, &f, r.w - 54.0);
            let lines = (th / (f.size * 1.33)).round().max(1.0);
            let (floor, each) = (r.y + 378.0, th / lines);
            for l in 0..lines as usize {
                // (Its last line is hardly ever full.)
                let part = if l > 0 { 0.6 } else { 1.0 };
                ui.ghost(rect(r.x + 28.0, floor - 25.0 - th + l as f32 * each + each * 0.24, tw.min(r.w - 54.0) * part, f.size * 0.74), 12.0);
            }
            ui.ghost(rect(r.x + 30.0, floor - 15.0, 168.0, 13.0), 6.0);
            let y = r.y + 386.0;
            let mut x = r.x + 28.0;
            let play = ui.pill_width(t("Play all"), true) + 10.0;
            let mix = ui.pill_width(t("Mix"), true);
            for (bw, full) in [(play, true), (44.0, false), (44.0, false), (mix, true), (44.0, false)] {
                button(ui, x, y, bw, full);
                x += bw + 8.0;
            }
            button(ui, r.right() - 79.0, y, 44.0, false);
            let y = r.y + 448.0;
            ui.ghost(rect(r.x + 32.0, y + 13.0, 128.0, 20.0), 7.0);
            shelf(ui, r.x + 32.0, y + 48.0, r);
            let mut y = y + 48.0 + 232.0;
            while y < r.bottom() {
                y += section(ui, r.x + 32.0, y, w, false, r);
            }
        }
        Kind::Songs { album } => {
            ui.ghost(rect(r.x + 25.0, r.y + 29.0, 176.0, 176.0), 12.0);
            let x = r.x + 225.0;
            let room = r.w - 260.0;
            let tw = if known.is_empty() { 320.0 } else { ui.g.measure(known, &Font::heading(42.0), 0.0).0 };
            // (An album has a few lines about it above its year.)
            let about = if album { ui.g.measure("A\nA\nA", &Font::new(13.0, 500).wrap(3), 620.0).1 + 10.0 } else { 0.0 };
            let high = (119.0 + about).max(176.0);
            let y = r.y + 29.0 + high - 119.0 - about;
            ui.ghost(rect(x, y + 8.0, tw.clamp(90.0, room), 36.0), 10.0);
            ui.ghost(rect(x, y + 66.0, 150.0, 14.0), 6.0);
            for l in 0..if album { 3 } else { 0 } {
                let line = (about - 10.0) / 3.0;
                ui.ghost(rect(x, y + 82.0 + (l as f32 + 0.5) * line - 5.0, room.min(620.0) * [0.94, 0.98, 0.9][l], 10.0), 5.0);
            }
            let mut cx = x;
            for cw in if album { [58.0, 92.0, 70.0] } else { [98.0, 80.0, 0.0] } {
                ui.ghost(rect(cx, y + 92.0 + about, cw, 27.0), 10.0);
                cx += cw + 6.0;
            }
            let y = r.y + 51.0 + high;
            let mut bx = r.x + 25.0;
            for (n, bw) in [ui.pill_width(t("Play all"), true) + 10.0, 44.0, 44.0, 44.0].into_iter().enumerate() {
                button(ui, bx, y, bw, n == 0);
                bx += bw + 8.0;
            }
            let right = r.right() - 35.0;
            button(ui, right - 44.0, y, 44.0, false);
            button(ui, right - 96.0, y, 44.0, false);
            let find = (right - 105.0 - bx - 20.0).min(234.0);
            if find > 120.0 {
                button(ui, right - 105.0 - find, y, find, false);
            }
            let y = r.y + 109.0 + high;
            for n in 0..((r.bottom() - y) / ROW).ceil().max(0.0) as usize {
                song(ui, rect(r.x + 17.0, y + n as f32 * ROW, r.w - 44.0, ROW), n, album);
            }
        }
        Kind::Tiles { all } => {
            // (A row's own page is named after the artist: the name that's known is the row's.)
            let tw = if known.is_empty() || all { 280.0 } else { ui.g.measure(known, &Font::heading(38.0), 0.0).0 };
            ui.ghost(rect(r.x + 32.0, r.y + 35.0, tw.clamp(90.0, w), 34.0), 10.0);
            let mut y = r.y + 84.0;
            if all {
                let sw = ui.g.measure(t(known), &Font::new(16.0, 500), 0.0).0;
                ui.ghost(rect(r.x + 34.0, r.y + 85.0, sw.max(40.0), 14.0), 6.0);
                y += 24.0 + 26.0 + 8.0;
                let each = (((w + 12.0) / 188.0) as usize).max(1);
                while y < r.bottom() {
                    tiles(ui, r.x + 32.0, y + 8.0, each, r);
                    y += 235.0;
                }
            }
            while y < r.bottom() {
                y += section(ui, r.x + 32.0, y, w, false, r);
            }
        }
    }
}

fn button(ui: &mut Ui, x: f32, y: f32, w: f32, full: bool) {
    let r = if full { rect(x, y, w, 40.0) } else { rect(x, y + 1.0, w, 38.0) };
    ui.ghost(r, 12.0);
}

/// A song in the queue that's still being found.
pub fn queued(ui: &mut Ui, r: Rect, n: usize) {
    ui.ghost(rect(r.x + 6.0, r.y + 6.0, 40.0, 40.0), 6.0);
    ui.ghost(rect(r.x + 56.0, r.y + 11.0, some(n, (r.w - 110.0).max(60.0)), 11.0), 5.5);
    ui.ghost(rect(r.x + 56.0, r.y + 30.0, some(n + 3, (r.w - 170.0).max(40.0)), 9.0), 4.5);
}

/// A song's row: see `screens::song_row`.
fn song(ui: &mut Ui, r: Rect, n: usize, album: bool) {
    ui.ghost(rect(r.x + 20.0, r.y + 21.0, 12.0, 10.0), 3.0);
    let mut x = r.x + 44.0;
    if !album {
        ui.ghost(rect(x + 8.0, r.y + 6.0, 40.0, 40.0), 0.0);
        x += 48.0;
    }
    let right = r.right() - 8.0;
    let flex = right - 136.0 - x;
    let (tw, aw) = if album { (flex, 0.0) } else { (flex * 5.0 / 8.0, flex * 3.0 / 8.0) };
    let room = tw - 28.0;
    ui.ghost(rect(x + 12.0, r.y + 11.0, some(n, 230.0).min(room), 11.0), 5.0);
    ui.ghost(rect(x + 12.0, r.y + 31.0, some(n + 3, 120.0).min(room), 9.0), 4.0);
    if aw > 60.0 {
        ui.ghost(rect(x + tw, r.y + 22.0, some(n + 5, 150.0).min(aw - 16.0), 10.0), 5.0);
    }
    ui.ghost(rect(right - 116.0, r.y + 18.0, 16.0, 16.0), 8.0);
    ui.ghost(rect(right - 70.0, r.y + 21.0, 30.0, 10.0), 5.0);
}

/// Songs in columns of four: see `screens::song_shelf`.
pub fn shelf(ui: &mut Ui, x: f32, y: f32, edge: Rect) {
    let wide = crate::screens::column(x, edge);
    for n in 0..20 {
        let b = rect(x - 8.0 + (n / 4) as f32 * wide, y + (n % 4) as f32 * 58.0, wide - 8.0, 56.0);
        if b.x >= edge.right() {
            break;
        }
        ui.ghost(rect(b.x + 11.0, b.y + 23.0, 12.0, 10.0), 3.0);
        ui.ghost(rect(b.x + 38.0, b.y + 5.0, 46.0, 46.0), 9.0);
        ui.ghost(rect(b.x + 96.0, b.y + 14.0, some(n, 170.0).min(b.w - 112.0), 11.0), 5.0);
        ui.ghost(rect(b.x + 96.0, b.y + 33.0, some(n + 3, 130.0).min(b.w - 112.0), 9.0), 4.0);
    }
}

fn tiles(ui: &mut Ui, x: f32, y: f32, n: usize, edge: Rect) {
    for i in 0..n {
        let c = rect(x + i as f32 * 188.0, y, 168.0, 168.0);
        if c.x >= edge.right() {
            break;
        }
        ui.ghost(c, 12.0);
        ui.ghost(rect(c.x + 2.0, c.bottom() + 14.0, some(i, 150.0), 12.0), 6.0);
        ui.ghost(rect(c.x + 2.0, c.bottom() + 35.0, some(i + 3, 100.0), 10.0), 5.0);
    }
}

/// A heading and its row of tiles: see `screens::section`. Returns how high it is.
pub fn section(ui: &mut Ui, x: f32, top: f32, w: f32, about: bool, edge: Rect) -> f32 {
    let mut y = top + 26.0;
    ui.ghost(rect(x, y + 7.0, 190.0, 20.0), 7.0);
    y += 34.0;
    if about {
        ui.ghost(rect(x, y + 3.0, 170.0, 10.0), 5.0);
        y += 18.0;
    }
    y += 16.0;
    tiles(ui, x, y, (w / 188.0) as usize + 2, edge);
    y - 8.0 + 235.0 - top
}

/// Explore's first album, with the others behind it: see `screens::spotlight`.
pub fn spotlight(ui: &mut Ui, x: f32, top: f32, w: f32) {
    let floor = top + 248.0;
    for (n, cw) in [66.0, 92.0, 78.0].into_iter().enumerate() {
        ui.ghost(rect(x + [0.0, 72.0, 170.0][n], floor - 134.0, cw, 27.0), 10.0);
    }
    ui.ghost(rect(x, floor - 90.0, 400.0f32.min(w - 20.0), 50.0), 12.0);
    ui.ghost(rect(x + 1.0, floor - 20.0, 150.0, 15.0), 7.0);
    button(ui, x, floor + 17.0, 136.0, false);
    button(ui, x + 144.0, floor + 17.0, 44.0, false);
    if w > 620.0 {
        let (side, dx, ty) = (236.0, x + w - 16.0 - 236.0 * 1.335, top + 35.0);
        ui.ghost(rect(dx, ty, side, side), 17.0);
        // What looks out behind it: only its free part, or it would shine through.
        for (from, scale, beyond) in [(1.0, 0.83, 0.19), (1.19, 0.68, 0.335)] {
            let (a, b, s) = (dx + side * from + 6.0, dx + side * (1.0 + beyond), side * scale);
            ui.ghost(rect(a, ty + (side - s) / 2.0, b - a, s), 10.0);
        }
    }
}
