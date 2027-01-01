// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Yield in small, the way it looks with some settings: the tour and the settings show with it what they do. It's drawn
//! from the parts the real one has (its buttons, its logo, its colors and sizes), and plays songs that don't exist.

use crate::glass::{self, Set, Shape};
use crate::app::{App, Settings};
use crate::gfx::*;
use crate::lang::t;
use crate::ui::{Ui, ease_out, id};
use crate::{bar, icons, logo, look, presets, screens, sidebar};
use std::f32::consts::PI;

/// How large it's thought to be.
pub const SIZE: (f32, f32) = (880.0, 556.0);

/// What plays: a song, who made it, which of Yield's covers it has, and that cover's two hues.
type Song = (&'static str, &'static str, usize, f32, f32);
const SONGS: [Song; 4] = [
    ("Slow Tide", "Mira Vale", 0, 212.0, 268.0),
    ("Low Sun", "Mira Vale", 7, 14.0, 40.0),
    ("Paper Lanterns", "June Harbor", 2, 318.0, 262.0),
    ("Glass Garden", "North Pier", 5, 158.0, 196.0),
];
/// How long each of them plays: just long enough to see what a cover does to the colors.
const LONG: f32 = 3.6;

/// Draws it in `r`, which has its shape, `time` seconds after it came. Every one of them needs its own `key`.
pub fn draw(app: &mut App, ui: &mut Ui, r: Rect, s: &Settings, time: f32, key: &str) {
    let k = r.w / SIZE.0;
    ui.g.shadow(r, 16.0 * k, 34.0, 16.0, if ui.p.light { 0.22 } else { 0.5 });
    window(app, ui, r, (SIZE.1, 18.0 * k, true), s, time, key);
    let c = ui.p.text.alpha(0.13);
    ui.g.edge(r, 18.0 * k, 1.0, c);
}

/// The same as a window that fills `r`, whatever shape that has: how many points high it's thought to be, how round it is,
/// and whether the player is there.
pub fn window(app: &mut App, ui: &mut Ui, r: Rect, (tall, round, player): (f32, f32, bool), s: &Settings, time: f32, key: &str) {
    let real = std::mem::replace(&mut app.set, Settings { list_dynamic: false, list_dots: s.mix_dots, ..s.clone() });
    let was = (ui.p, ui.cover, ui.three, std::mem::replace(&mut ui.mouse, (-1.0, -1.0)), std::mem::replace(&mut ui.off, true));
    let worn = ui.g.wear(&std::rc::Rc::new(crate::fonts::dress(&s.text_looks, &s.own_fonts)));
    let light = app.is_light();
    let time = time.max(0.0);
    let (n, part) = ((time / LONG) as usize, time % LONG);
    // One song's colors glide into the next one's.
    let (song, before) = (SONGS[n % SONGS.len()], SONGS[if n == 0 { 0 } else { (n - 1) % SONGS.len() }]);
    let u = ease_out(part / 0.7);
    let strong = |hue: f32| look::from_hsl(hue, 0.72, 0.5);
    let colors = |(.., a, b): (&str, &str, usize, f32, f32)| [a, b].map(|h| look::accent_from_cover(Some((strong(h), 1.0)), light));
    let (from, to) = (colors(before), colors(song));
    ui.cover = [from[0].mix(to[0], u), from[1].mix(to[1], u)];
    let accent = if s.look_color_mode == "theme" { look::accent_from_choice(look::parse_color(&s.look_color).unwrap_or(ui.cover[0]), light) } else { ui.cover[0] };
    ui.p = look::palette(s.halftone(), light, accent);
    ui.three = logo::three(accent, light);
    let p = ui.p;
    let glass = std::mem::take(&mut ui.glass);
    ui.glass.set = p.glass.then(|| Set::of(s));
    let round = ui.glass.set.map_or(16.0, |g| g.round);
    // (The mixes go straight to the new song's color: every one on the way there would be a picture of its own.)
    let hue = look::to_hsl(if s.look_color_mode == "theme" { accent } else { to[0] }).0.round();

    let k = r.h / tall;
    let (wide, tall) = (r.w / k, tall);
    ui.g.push_move(moved(r.x, r.y));
    ui.g.push_move(scaled(k, 0.0, 0.0));
    let all = rect(0.0, 0.0, wide, tall);
    ui.g.push_round(all, round / k, 1.0);
    if p.glass {
        behind(app, ui, all, (before, song, u), time);
    } else {
        ui.g.fill(all, 0.0, p.window);
    }

    // The title bar.
    logo::draw_now(app, ui, (40.0, 23.0));
    let y = 23.0;
    let x = wide - 30.0;
    ui.g.line((x - 4.0, y - 4.0), (x + 4.0, y + 4.0), 1.3, p.subtle);
    ui.g.line((x - 4.0, y + 4.0), (x + 4.0, y - 4.0), 1.3, p.subtle);
    ui.g.edge(rect(x - 42.0, y - 4.0, 8.0, 8.0), 2.0, 1.3, p.subtle);
    ui.g.line((x - 80.0, y), (x - 72.0, y), 1.3, p.subtle);

    // The sidebar, the page and the player, as big as they're set.
    let open = ui.glide(id((key, "open")), if s.sidebar_collapsed { 0.0 } else { 1.0 }, 340.0);
    let closed = ui.glide(id((key, "closed")), sidebar::Size::of(s).closed, 200.0);
    let side = closed + (sidebar::OPEN - closed) * open;
    let high = ui.glide(id((key, "high")), bar::high(s), 200.0);
    let below = if player { tall - high - 16.0 } else { tall - 8.0 };
    let left = rect(8.0, screens::TITLE, side - 8.0, below - screens::TITLE);
    if p.glass {
        glass::pane(ui, Shape::Box(left, round), p.panel);
        glass::rim(ui, Shape::Box(left, round));
    }
    sidebar::still(app, ui, left, open, key);
    page(app, ui, rect(8.0 + side, screens::TITLE, wide - side - 16.0, below - screens::TITLE), s, hue, time);
    if player {
        let b = rect(8.0, tall - high - 8.0, wide - 16.0, high);
        if p.glass {
            glass::pane(ui, Shape::Box(b, round), p.bar);
            glass::rim(ui, Shape::Box(b, round));
        } else {
            ui.g.fill(b.inset(1.0), 15.0, p.bar);
            ui.pane_edge(b, 16.0);
        }
        playing(app, ui, b, time);
    }

    ui.g.pop_layer();
    ui.g.pop_move();
    ui.g.pop_move();
    (ui.p, ui.cover, ui.three, ui.mouse, ui.off) = was;
    ui.glass = glass;
    ui.g.wear(&worn);
    app.set = real;
}

/// What plays `time` seconds after it came, on a player bar in `b`.
pub fn playing(app: &mut App, ui: &mut Ui, b: Rect, time: f32) {
    let (n, u) = ((time / LONG) as usize, ease_out(time % LONG / 0.7));
    let (song, before) = (SONGS[n % SONGS.len()], SONGS[if n == 0 { 0 } else { (n - 1) % SONGS.len() }]);
    let url = |s: (&str, &str, usize, f32, f32)| format!("wave:{}:{}|", s.2, s.3);
    bar::still(app, ui, b, (song.0, song.1, &url(before), &url(song)), u, 0.24 + 0.09 * time / LONG % 0.6);
}

/// One of the songs, as one that could be played.
pub fn song(n: usize) -> crate::model::Song {
    let (title, artist, style, hue, _) = SONGS[n % SONGS.len()];
    let album = ["Tidewater", "Tidewater", "Quiet Streets", "Glasshouse"][n % SONGS.len()];
    crate::model::Track { title: title.into(), artist: artist.into(), album: album.into(), duration: 214.0, image_url: Some(format!("wave:{style}:{hue}|")), ..Default::default() }.into()
}

/// Liquid Glass's background: the covers of two songs as a blur, `u` of the way from one to the other, tinted and lit the
/// way that's set. (See `screens::background`, for the real one.)
fn behind(app: &mut App, ui: &mut Ui, all: Rect, (before, song, u): (Song, Song, f32), time: f32) {
    let (s, light) = (app.set.clone(), ui.p.light);
    let (from, to) = ((before.3, before.4), (song.3, song.4));
    let (white, black) = (Color::rgb(1.0, 1.0, 1.0), |a: f32| Color::rgb(0.0, 0.0, 0.0).alpha(a));
    if let Some((mut a, mut b)) = app.plain_back() {
        if light {
            (a, b) = (a.mix(white, 0.58), b.mix(white, 0.74));
        }
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (all.w, all.h), &[(0.0, a), (1.0, b)]);
        let d = (100.0 - s.backdrop_brightness as f32) / 100.0;
        return ui.g.fill(all, 0.0, if light { Color::hex(0xFFFCFCFE).alpha(0.25 * (1.0 - d)) } else { black(0.4 * d) });
    }
    let mix = |f: fn(f32, f32) -> Color| f(from.0, from.1).mix(f(to.0, to.1), u);
    let raw = [mix(|a, _| look::from_hsl(a, 0.62, 0.55)), mix(|a, b| look::from_hsl(a, 0.6, 0.45).mix(look::from_hsl(b, 0.6, 0.45), 0.5)), mix(|_, b| look::from_hsl(b, 0.6, 0.32))];
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (all.w, all.h), &[(0.0, raw[0]), (0.5, raw[1]), (1.0, raw[2])]);
    if s.backdrop_motion {
        // The covers of these songs, turning like the real ones, and as smoothly as that's set.
        let fps = s.backdrop_motion_fps.clamp(5.0, 120.0);
        let hung = crate::space::hung((all.w, all.h), (time as f64 * fps).floor() / fps + 8.0);
        for (song, o) in [(before, if u < 1.0 { 1.0 } else { 0.0 }), (song, u)] {
            for (soft, seen, much) in hung.iter().filter(|_| o > 0.0) {
                let url = format!("{}:wave:{}:{}:0", if *soft { "soft" } else { "blur" }, song.2, song.3);
                if let Some((i, there)) = app.images.get(&ui.g, &url, 32.0) {
                    ui.g.image_in_space(&i, seen, *soft, much * o * there);
                }
            }
        }
    }
    let tint = (s.backdrop_tint / 100.0) as f32 * if s.backdrop_motion { 0.4 } else { 1.0 };
    let deep = [mix(|a, _| look::from_hsl(a, 0.72, 0.4)), mix(|a, b| look::from_hsl(a, 0.7, 0.32).mix(look::from_hsl(b, 0.7, 0.3), 0.5)), mix(|_, b| look::from_hsl(b, 0.7, 0.22))];
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (all.w, all.h), &[(0.0, deep[0].alpha(tint)), (0.5, deep[1].alpha(tint)), (1.0, deep[2].alpha(tint))]);
    let bright = s.backdrop_brightness as f32;
    if light {
        return ui.g.fill(all, 0.0, Color::hex(0xFFFCFCFE).alpha((0.6 + (bright - 50.0) / 50.0 * 0.3).clamp(0.3, 0.9)));
    }
    let d = ((100.0 - bright) / 50.0).clamp(0.0, 1.0);
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (0.0, all.h), &[(0.0, black(0.08 * d)), (0.5, black(0.18 * d)), (1.0, black(0.42 * d))]);
    if bright < 50.0 {
        ui.g.fill(all, 0.0, black((50.0 - bright) / 50.0 * 0.65));
    }
}

/// Home, with what moves on it.
fn page(app: &mut App, ui: &mut Ui, r: Rect, s: &Settings, hue: f32, time: f32) {
    let p = ui.p;
    let inner = r.inset(1.0);
    let round = ui.glass.set.map_or(16.0, |g| g.round);
    if p.glass { glass::pane(ui, Shape::Box(r, round), p.main) } else { ui.g.fill(inner, 15.0, p.main) }
    ui.g.push_round(inner, round - 1.0, 1.0);
    if !p.glass {
        let deep = if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::rgb(0.0, 0.0, 0.0) };
        ui.g.fill_fade(inner, 0.0, (r.x + r.w * 0.2, r.y), (r.x, r.y + r.h * 0.8), &[(0.0, p.accent.mix(deep, 0.68)), (1.0, p.main)]);
    }
    let x = r.x + 26.0;
    let f = Font { stretch: 1.3, ..Font::heading(50.0) };
    let my = ui.g.text(t("My"), rect(x - 2.0, r.y + 14.0, r.w, 70.0), &f, p.text).0;
    ui.g.text(t("Mix"), rect(x + my + 12.0, r.y + 14.0, (r.w - my).max(1.0), 70.0), &f, p.accent);
    let (cx, cy) = (x + 24.0, r.y + 113.0);
    ui.g.circle(cx, cy, 30.0 + 2.0 * (time * 7.0).sin().max(0.0), p.accent.alpha(0.16));
    ui.g.circle(cx, cy, 24.0, p.accent);
    ui.g.icon(&icons::PLAY, rect(cx - 24.0, cy - 24.0, 48.0, 48.0), 18.0, p.on_accent);
    sound(ui, rect(cx + 34.0, cy - 34.0, r.right() - cx - 40.0, 68.0), &s.home_visual, time);
    // Two rows of covers: the mixes in the color of the song, if they're set to.
    let names = ["Late trains", "Evenings", "Focus", "Harbor Lights", "Undertow", "Slow Tide", "Low Sun"];
    let (size, gap) = (118.0, 15.0);
    let mut y = r.y + 166.0;
    for row in 0..2 {
        for i in 0..((r.w - 26.0) / (size + gap)).ceil() as usize {
            let own = [212.0, 14.0, 268.0, 158.0, 38.0, 318.0, 190.0][(i + 3 * row) % 7];
            let c = rect(x + i as f32 * (size + gap), y, size, size);
            let look = format!("wave:{}:{}|", (i + 3 * row) % 8, if s.mix_dynamic && row == 0 { hue } else { own });
            presets::cover(app, ui, &look, c, 10.0);
            ui.g.text(names[(i + 3 * row) % 7], rect(c.x + 1.0, c.bottom() + 8.0, size, 20.0), &Font::new(13.0, 600).of(Text::Songs), p.text);
        }
        y += size + 46.0;
    }
    ui.g.pop_layer();
    if p.glass { glass::rim(ui, Shape::Box(r, round)) } else { ui.pane_edge(r, 16.0) }
}

/// What moves next to My Mix, in the three ways there are.
fn sound(ui: &mut Ui, r: Rect, kind: &str, time: f32) {
    let p = ui.p;
    let cy = r.mid().1;
    let at = |u: f32| (0.30 + 0.70 * ((u * 9.0 - time * 2.6).sin() * (u * 23.0 + time * 3.4).sin()).abs()) * (1.0 - 0.75 * u);
    match kind {
        "bars" => for i in 0..(r.w / 9.0) as usize {
            let u = i as f32 * 9.0 / r.w;
            let h = (r.h * at(u)).max(4.0);
            ui.g.fill(rect(r.x + 8.0 + i as f32 * 9.0, cy - h / 2.0, 4.6, h), 2.3, p.accent.mix(p.text, u * 0.6).fade(1.0 - 0.6 * u));
        },
        "dots" => for i in 0..(r.w / 11.0) as usize {
            let u = i as f32 * 11.0 / r.w;
            for j in -3i32..=3 {
                let on = (at(u) * 3.6 - j.abs() as f32 + 0.6).clamp(0.0, 1.0);
                ui.g.circle(r.x + 12.0 + i as f32 * 11.0, cy + j as f32 * 10.0, 1.3 + 2.0 * on, p.accent.mix(p.text, u * 0.6).fade((0.13 + 0.87 * on) * (1.0 - 0.6 * u)));
            }
        },
        _ => for k in (0..3).rev() {
            let f = k as f32;
            let n = (r.w / 7.0) as usize;
            let points: Vec<(f32, f32)> = (0..=n).map(|i| {
                let u = i as f32 / n as f32;
                let swing = (u * (8.0 + 2.0 * f) - time * (3.4 - 0.4 * f) + f * 1.3).sin() * 0.74 + (u * 19.0 - time * 4.6 + f * 2.0).sin() * 0.26;
                (r.x + u * r.w, cy + swing * r.h * 0.44 * (PI * u.powf(0.7)).sin() * (0.75 + 0.25 * (time * 5.0).sin()))
            }).collect();
            ui.g.polyline(&points, if k == 0 { 2.8 } else { 1.8 }, p.accent.mix(p.text, 0.22 * f).fade(1.0 - 0.32 * f), None);
        },
    }
}
