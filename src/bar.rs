// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The player bar at the bottom, in the size and with the line people gave it, and the page in Settings where that's set.

use crate::app::{App, Overlay, Settings};
use crate::gfx::*;
use crate::icon_sets::{self, IconLook, Inks, Look, round_button};
use crate::icons;
use crate::lang::{t, tf};
use crate::model::clock;
use crate::screens::{CIRCLES, circle, heart_now, plain_play, play_button, seek_line_of, song_cover, volume};
use crate::settings::Rows;
use crate::ui::{Cursor, Scroll, Ui, id};

/// How high it is as it comes.
const HIGH: f32 = 80.0;
/// How narrow its inside gets in the smallest window: everything in it has room there as it comes, but not much more.
const LEAST: f32 = 935.0;
/// How big it can be, in percent, and how thick its line.
pub const SIZES: (f64, f64, f64) = (70.0, 150.0, 5.0);
pub const LINES: (f64, f64, f64) = (2.0, 14.0, 1.0);

pub fn high(s: &Settings) -> f32 {
    (HIGH * (s.bar_size.clamp(SIZES.0, SIZES.1) / 100.0) as f32).round()
}

// ---------------------------------------------------------------- play, and what's around it

/// How big shuffle, back, play, on and repeat are, and how far apart.
#[derive(Clone, Copy)]
pub struct Keys {
    small: f32,
    icon: f32,
    step: f32,
    step_icon: f32,
    big: f32,
    play: f32,
    gaps: (f32, f32),
    thick: f32,
    /// The words' color for back and on, not the quieter one.
    bright: bool,
}

impl Keys {
    pub fn usual(k: f32) -> Keys {
        if k > 1.0 {
            let s = k / 1.5;
            return Keys { small: 44.0 * s, icon: 18.0 * s, step: 52.0 * s, step_icon: 22.0 * s, big: 64.0 * s, play: 24.0 * s, gaps: (14.0 * s, 18.0 * s), thick: 1.0, bright: true };
        }
        Keys { small: 36.0, icon: 16.0, step: 36.0, step_icon: 17.0, big: 42.0, play: 17.0, gaps: (8.0, 12.0), thick: 1.0, bright: false }
    }

    /// The bar's: `k` is how big the bar is, and `room` how much larger than that the circles can get. (The icons in them
    /// have room to grow on.)
    fn bar(look: &IconLook, k: f32, room: f32) -> Keys {
        let (large, circle) = (look.large(), look.large().min(room));
        let round = circle.max(1.0) * k;
        let u = Keys::usual(1.0);
        Keys {
            small: u.small * round, icon: u.icon * k * large, step: u.step * round, step_icon: u.step_icon * k * large,
            big: u.big * k * circle, play: u.play * k * large.min(circle * 1.25), gaps: (u.gaps.0 * k, u.gaps.1 * k), thick: look.thick(), bright: false,
        }
    }

    /// From play's middle to the next one's, and to the one after that.
    fn places(&self) -> (f32, f32) {
        let one = self.big / 2.0 + self.gaps.1 + self.step / 2.0;
        (one, one + self.step / 2.0 + self.gaps.0 + self.small / 2.0)
    }

    fn wide(&self) -> f32 {
        self.places().1 * 2.0 + self.small
    }
}

/// A round button whose sign moves by itself (see `turns`). Its color goes over to the accent's when it's on.
pub fn turning(ui: &mut Ui, i: crate::ui::Id, r: Rect, tip: &str, on: bool, draw: impl FnOnce(&mut Ui, crate::ui::Id, Color)) -> bool {
    let lit = ui.glide(i ^ 0x2A, if on { 1.0 } else { 0.0 }, 300.0);
    ui.button_with(i, r, tip, r.h / 2.0, |ui, h| {
        let p = ui.p;
        draw(ui, i ^ 0x1C0, p.subtle.mix(p.text, h).mix(p.accent, lit));
    })
}

/// Shuffle, back, play, on and repeat, around `x`.
pub fn transport(app: &mut App, ui: &mut Ui, (x, y): (f32, f32), k: &Keys, key: &str) {
    let p = ui.p;
    let at = |cx: f32, s: f32| rect(cx - s / 2.0, y - s / 2.0, s, s);
    let (one, two) = k.places();
    let b = at(x - two, k.small);
    let (small, step) = ((k.icon, k.thick), (k.step_icon, k.thick));
    ui.slide(id((key, "transport")), (x, y), p.hover, true);
    let (on, smart) = (app.now_shuffle(), app.now_smart());
    if turning(ui, id((key, "shuffle")), b, t(if app.now_smart() { "Smart shuffle: songs like these are mixed in. Click to stop shuffling" } else if app.now_shuffle() && app.set.taste.smart_shuffle { "Shuffle is on. Click again for smart shuffle, which mixes in songs like these" } else { "Shuffle (songs you haven't heard lately come first)" }), app.now_shuffle(), |ui, i, c| crate::turns::shuffle(ui, i, b, small, (on, smart), c)) {
        app.toggle_shuffle();
    }
    let jump = |ui: &mut Ui, i: u64, icon: &icons::Icon, cx: f32, tip: &str| {
        if k.bright { ui.icon_button_in(i, icon, at(cx, k.step), k.step_icon, tip, p.text, k.step / 2.0) } else { round_button(ui, i, icon, at(cx, k.step), step, tip, false) }
    };
    if jump(ui, id((key, "back")), &icons::PREVIOUS, x - one, t("Previous")) {
        app.previous();
    }
    play_button(app, ui, id((key, "play")), at(x, k.big), k.play);
    if jump(ui, id((key, "on")), &icons::NEXT, x + one, t("Next")) {
        app.skip(true);
    }
    let (b, how) = (at(x + two, k.small), app.now_repeat() as u8);
    if turning(ui, id((key, "repeat")), b, t("Repeat"), how > 0, |ui, i, c| crate::turns::repeat(ui, i, b, small, how, c)) {
        app.cycle_repeat();
    }
    ui.slide_end();
}

// ---------------------------------------------------------------- the bar

/// The buttons at its right end. (The volume comes last, in any case.)
pub const RIGHT: &[&str] = &["Lyrics", "Queue", "Cinema", "Mini", "Sound", "Devices", "Volume"];
const MOVES: &[&str] = &["Lyrics", "Queue", "Cinema", "Mini", "Sound", "Devices"];

/// The ones that are wanted, in their order. `dragged`: as it would be, while one of them is moved in Settings.
fn right(set: &Settings, others: bool, dragged: Option<&Vec<&'static str>>) -> Vec<&'static str> {
    let all = dragged.filter(|d| d.iter().all(|k| MOVES.contains(k))).cloned().unwrap_or_else(|| crate::sidebar::in_order(&set.bar_order, MOVES));
    all.into_iter().filter(|k| !set.bar_hidden.iter().any(|h| h == k) && (*k != "Devices" || others)).collect()
}

/// The bar as one large progress bar: a double-click goes to a moment, and with the second click held it can be dragged
/// there. (A single one does nothing: it's too easy to click there by accident.) Returns the moment shown.
fn fills(app: &mut App, ui: &mut Ui, r: Rect) -> f64 {
    let i = id("bar fills");
    let got = ui.hit(i, r);
    let length = app.now_length().max(0.001);
    let at = |x: f32| ((x - r.x) / r.w).clamp(0.0, 1.0);
    let mut moment = app.position();
    if got.double || got.down && ui.scrolls.contains_key(&i) {
        // (Where it was clicked, if the button is up again already.)
        let v = at(if got.down { ui.mouse.0 } else { ui.down_at.0 });
        ui.scrolls.insert(i, Scroll { at: v, ..Default::default() });
    }
    let held = got.down && ui.scrolls.contains_key(&i);
    if held {
        ui.cursor = Cursor::Sideways;
        moment = ui.scrolls[&i].at as f64 * length;
    } else if let Some(s) = ui.scrolls.remove(&i) {
        moment = s.at as f64 * length;
        app.seek(moment);
    }
    let h = ui.glide(i, if held { 1.0 } else if got.hover { 0.5 } else { 0.0 }, 180.0);
    lay(ui, r, (moment / length).clamp(0.0, 1.0) as f32, h);
    if app.playing() {
        // It moves on by half a point of the screen at a time.
        ui.later((length / (r.w * ui.g.scale * 2.0) as f64).clamp(0.03, 0.5));
    }
    moment
}

/// How far the song is, all over the bar. `h` is how much it's being looked at.
fn lay(ui: &mut Ui, r: Rect, part: f32, h: f32) {
    let p = ui.p;
    let x = r.x + r.w * part;
    let strong = if p.light { 0.24 } else { 0.27 } + 0.08 * h;
    ui.g.push_round(r.inset(1.0), 15.0, 1.0);
    ui.g.fill_fade(rect(r.x, r.y, x - r.x, r.h), 0.0, (r.x, 0.0), (x.max(r.x + 1.0), 0.0), &[(0.0, p.accent.fade(strong * 0.35)), (1.0, p.accent.fade(strong))]);
    let edge = 2.0 + 1.5 * h;
    ui.g.fill(rect(x - edge / 2.0, r.y, edge, r.h), 0.0, p.accent.fade(0.6 + 0.4 * h));
    ui.g.pop_layer();
}

/// The bar the way it's set as a picture, with a song that doesn't exist (and the cover before it, on its way out):
/// nothing in it can be pressed. `part` is how far the song is.
pub fn still(app: &mut App, ui: &mut Ui, r: Rect, (title, who, before, cover): (&str, &str, &str, &str), came: f32, part: f32) {
    let p = ui.p;
    let (mid, k) = (r.mid().1, (r.h / HIGH).min(1.25));
    let words = 1.0 + (k - 1.0) * 0.7;
    let whole = app.set.bar_fills;
    if whole {
        lay(ui, r, part, 0.0);
    }
    let side = 56.0 * k;
    let c = rect(r.x + 11.0, mid - side / 2.0, side, side);
    crate::presets::cover(app, ui, before, c, 10.0 * k);
    ui.g.push_opacity(c, came);
    crate::presets::cover(app, ui, cover, c, 10.0 * k);
    ui.g.pop_layer();
    let line = 20.0 * words;
    let x = c.right() + 14.0 * k;
    ui.g.text(title, rect(x, mid - line, 150.0 * k, line), &Font::new(14.0 * words, 700).of(Text::Player), p.text.fade(came));
    ui.g.text(who, rect(x, mid + 2.0 * words, 150.0 * k, line), &Font::new(12.0 * words, 500).of(Text::Player), p.subtle.fade(came));

    let (cx, w, look) = (r.mid().0, 300.0 * k, app.set.control_icons.clone());
    let thick = app.set.bar_line.clamp(LINES.0, LINES.1) as f32;
    let (gap, line) = (6.0 * k, (16.0 * k).max(thick + 8.0));
    let keys = Keys::bar(&look, k, 1.1);
    let y = if whole { mid } else { mid - (keys.big + gap + line) / 2.0 - k + keys.big / 2.0 };
    let (one, two) = keys.places();
    for (x, icon, size) in [(-two, &icons::SHUFFLE, keys.icon), (-one, &icons::PREVIOUS, keys.step_icon), (one, &icons::NEXT, keys.step_icon), (two, &icons::REPEAT, keys.icon)] {
        icon_sets::yields(ui, icon, rect(cx + x - 20.0, y - 20.0, 40.0, 40.0), size, p.subtle, 0.0, keys.thick);
    }
    let part = ui.glide(id("still play"), circle(&app.set), 160.0);
    let plain = ui.glide(id("still plain"), if plain_play(&app.set) { 1.0 } else { 0.0 }, 220.0);
    ui.g.circle(cx, y, keys.big / 2.0 * part, p.play.fade(1.0 - plain));
    ui.g.icon(&icons::PAUSE, rect(cx - 20.0, y - 20.0, 40.0, 40.0), keys.play * (1.0 + 0.3 * plain), p.on_accent.mix(p.subtle, plain));
    if !whole {
        let b = rect(cx - w / 2.0, y + keys.big / 2.0 + gap + line / 2.0 - thick / 2.0, w, thick);
        if app.set.bar_wave {
            crate::shape::still(ui, rect(b.x, b.mid().1 - line / 2.0 - 2.0, b.w, line + 4.0), part);
        } else {
            ui.g.fill(b, thick / 2.0, p.rail);
            ui.g.fill(rect(b.x, b.y, b.w * part, b.h), thick / 2.0, p.accent);
        }
    }

    let look = &app.set.player_icons;
    let (size, thick, inks) = (15.0 * k * look.large(), look.thick(), Inks::of(look, &p, &ui.cover));
    let shown = right(&app.set, false, None);
    let mut x = r.right() - 14.0 - (40.0 * shown.len() as f32 - 2.0) * k;
    for (n, key) in shown.into_iter().enumerate() {
        let (b, ink) = (rect(x, mid - 16.0 * k, 38.0 * k, 32.0 * k), inks.at(n, 6));
        if n == 0 {
            ui.g.fill(b, 9.0, ink.back);
        }
        let icon = icon_sets::now(app, key);
        icon_sets::draw_now(app, ui, icon, b, size, if n == 0 { ink.on } else { ink.rest }, 0.0, thick);
        x += 40.0 * k;
    }
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let inner = rect(r.x + 11.0, r.y, r.w - 29.0, r.h);
    let (high, mid) = (r.h / HIGH, r.mid().1);
    // Everything in it is as much larger as the bar is, as far as there's room next to each other. Words a little less.
    let k = high.min((inner.w / LEAST).max(1.0));
    let words = 1.0 + (k - 1.0) * 0.7;
    let whole = app.set.bar_fills.then(|| fills(app, ui, r));
    let look = app.set.control_icons.clone();
    let part = inner.w / 10.0;
    let (left, middle) = ((part * 3.0).max(220.0 * k), part * 4.0);
    if let Some(s) = app.now_song() {
        let side = 56.0 * k;
        let c = rect(inner.x, mid - side / 2.0, side, side);
        song_cover(app, ui, &s, c, 10.0 * k);
        let i = id("bar cover");
        let got = ui.press(i, c);
        if got.clicked {
            app.cinema = true;
        }
        if got.right {
            let items = app.song_menu(&s, None);
            app.show_menu(ui.mouse, items);
        }
        let x = c.right() + 14.0 * k;
        let room = (left - 120.0 * k).min(260.0 * k);
        let (mark, ai) = ui.marks(&s);
        // (Only while that's wanted, and only when it's true.)
        let whole = crate::local::lossless(&s);
        let plain = mark;
        let mark = mark + if whole.is_some() { crate::ui::LOSSLESS + 6.0 } else { 0.0 };
        // A new song's words come in from the side.
        let key = id(("bar words", s.key()));
        let fresh = ui.glide(id("bar song"), (key % 9973) as f32, 1.0) != (key % 9973) as f32;
        if fresh {
            ui.launch(id("bar swap"), 1.0, 0.0, 420.0);
        }
        let v = ui.glide(id("bar swap"), 0.0, 420.0);
        let f = Font::new(14.0 * words, 700).of(Text::Player);
        let line = 20.0 * words;
        let tw = ui.g.measure(&s.title, &f, 0.0).0.min(room - mark);
        let tb = rect(x + 14.0 * v, mid - line, room - mark, line);
        let got = ui.press(id("bar title"), rect(tb.x, tb.y, tw, line));
        ui.g.text(&s.title, tb, &f, p.text.fade(1.0 - v));
        if got.hover {
            ui.g.fill(rect(tb.x, tb.y + 18.5 * words, tw, 1.0), 0.0, p.text);
        }
        if got.clicked {
            app.open_album(&s);
        }
        if plain > 0.0 {
            ui.draw_marks(&s, ai, tb.x + tw + 6.0, tb.y + line / 2.0 - 6.5);
        }
        if let Some(w) = whole {
            let own = crate::sound::changed(&app.set) || app.set.fx().eq_works() || app.set.bass > 0.0;
            ui.lossless_mark(tb.x + tw + plain + 6.0, tb.y + line / 2.0 - 6.5, &s.key(), &w.words(), own);
        }
        // Whose it is, when another device is controlled.
        let mut ahead = 0.0;
        if let Some((who, system)) = app.far_device() {
            let f = Font::new(12.0 * words, 600).of(Text::Player);
            let side = 13.0 * words;
            let wide = ui.g.measure(&who, &f, 0.0).0.min(room * 0.5);
            let y = mid + 2.0 * words;
            ui.g.icon(crate::far::icon_of(&system), rect(x, y + (line - side) / 2.0, side, side), side, p.accent);
            ui.g.text_mid(&who, rect(x + side + 4.0, y, wide, line), &f, p.accent);
            ahead = side + 4.0 + wide + 10.0;
        }
        // Everyone on it, with their photos.
        let aw = ahead + crate::artists::line(app, ui, "bar", &s, rect(x + ahead + 14.0 * v, mid + 2.0 * words, room - ahead, line), 12.0 * words, 1.0 - v);
        let liked = app.is_liked(&s);
        let round = 36.0 * k;
        if heart_now(ui, id("bar heart"), rect(x + (tw + mark).max(aw) + 10.0 * k, mid - round / 2.0, round, round), liked, (16.0 * k * look.large(), look.thick())) {
            app.toggle_like(&s);
        }
    } else if let Some((who, system)) = app.far_device() {
        // Controlled, and quiet.
        let side = 56.0 * k;
        let c = rect(inner.x, mid - side / 2.0, side, side);
        ui.g.fill(c, 10.0 * k, p.raised);
        ui.g.icon(crate::far::icon_of(&system), c, 24.0 * k, p.accent);
        let x = c.right() + 14.0 * k;
        ui.g.text_mid(&who, rect(x, mid - 20.0 * words, left - 90.0 * k, 20.0 * words), &Font::new(14.0 * words, 700).of(Text::Player), p.text);
        ui.g.text_mid(t("Nothing is playing there"), rect(x, mid + 1.0, left - 90.0 * k, 20.0 * words), &Font::new(12.0 * words, 500).of(Text::Player), p.subtle);
    }
    let mut cx = inner.x + left + (inner.w - left - (part * 3.0).max(240.0 * k)) / 2.0;
    // lyrics, queue, cinema, miniplayer, speed and effects, other devices if there are any, the volume
    let others = !app.sync_remotes().is_empty();
    let shown = right(&app.set, others, app.drag_order.as_ref());
    let quiet = app.set.bar_hidden.iter().any(|h| h == "Volume");
    let loud = if inner.w < 1150.0 * k { 60.0 } else { 92.0 } * k;
    let buttons = inner.right() - 6.0 - if quiet { 0.0 } else { loud + 42.0 * k } - shown.len() as f32 * 40.0 * k;
    if whole.is_some() {
        // (With the times next to the keys they need more room than the line does.)
        cx = cx.min(buttons - 70.0 * k - Keys::bar(&look, k, 1.0).wide() / 2.0);
    }
    let w = middle.min(640.0 * k.max(1.0)).min((buttons - 24.0 - cx) * 2.0);
    let f = Font::new(11.0 * words, 500).of(Text::Player);
    let clocks = |ui: &mut Ui, shown: f64, length: f64, half: f32, y: f32| {
        ui.g.text_mid(&clock(shown), rect(cx - half - 48.0 * k, y - 8.0, 48.0 * k, 16.0), &f.right(), p.subtle);
        ui.g.text_mid(&clock(length), rect(cx + half, y - 8.0, 48.0 * k, 16.0), &f, p.subtle);
    };
    // How much larger play can get, next to the others and above the line.
    let usual = Keys::bar(&IconLook::default(), k, 1.0);
    let most = |high: f32, wide: f32| (high / usual.big).min(wide / usual.wide()).max(1.0);
    if let Some(shown) = whole {
        let keys = Keys::bar(&look, k, most(r.h - 12.0, w - 130.0 * k));
        clocks(ui, shown, app.now_length(), keys.wide() / 2.0 + 10.0 * k, mid);
        transport(app, ui, (cx, mid), &keys, "bar");
    } else {
        let thick = app.set.bar_line.clamp(LINES.0, LINES.1) as f32;
        let (gap, line) = (6.0 * k, (16.0 * k).max(thick + 8.0));
        let keys = Keys::bar(&look, k, most(r.h - 6.0 - gap - line, w));
        let circle = keys.big.max(usual.big);
        let top = mid - (circle + gap + line) / 2.0 - k;
        transport(app, ui, (cx, top + circle / 2.0), &keys, "bar");
        let y = top + circle + gap + line / 2.0;
        let shown = seek_line_of(app, ui, rect(cx - w / 2.0 + 44.0 * k, y - line / 2.0, w - 88.0 * k, line), "bar", thick);
        clocks(ui, shown, app.now_length(), w / 2.0 - 36.0 * k, y);
    }

    if !quiet {
        volume(app, ui, inner.right() - 6.0 - loud - 32.0 * k, mid, loud, k, "bar");
    }
    let mut x = buttons;
    let gone = app.lyrics_offline();
    let none = app.no_lyrics() && !gone;
    ui.slide(id("bar right"), (x, r.y), p.raised, true);
    let look = &app.set.player_icons;
    let (size, thick) = (15.0 * k * look.large(), look.thick());
    let inks = Inks::of(&app.set.player_icons, &p, &ui.cover);
    for (n, key) in shown.into_iter().enumerate() {
        let b = rect(x, mid - 16.0 * k, 38.0 * k, 32.0 * k);
        x += 40.0 * k;
        let far = app.far_device().filter(|_| key == "Devices");
        let (tip, on) = match key {
            "Lyrics" => (t(if gone { "No internet" } else if none { "This song has no lyrics" } else { "Lyrics" }).to_string(), app.set.show_lyrics && !app.set.show_queue),
            "Queue" => (t("Queue").into(), app.set.show_queue),
            "Cinema" => (t("Cinema: full-window cover and lyrics (Esc to leave)").into(), app.cinema),
            "Mini" => (t("Open miniplayer").into(), app.mini),
            "Sound" => (t("Speed and effects").into(), app.sound_open),
            _ => (far.as_ref().map_or_else(|| t("Control another device").to_string(), |d| tf("You're controlling {0}", &[&d.0])), far.is_some()),
        };
        let i = id(("bar", key));
        let lit = ui.glide(i ^ 2, if on { 1.0 } else { 0.0 }, 220.0);
        let ink = inks.at(n, 6);
        ui.g.fill(b, 9.0, ink.back.fade(lit));
        let icon = match key {
            "Lyrics" if gone => Look::Icon(&icons::OFFLINE),
            "Devices" => Look::Icon(far.as_ref().map_or(&icons::COMPUTER, |d| crate::far::icon_of(&d.1))),
            _ => icon_sets::now(app, key),
        };
        let press = |app: &mut App, ui: &mut Ui| icon_sets::button(app, ui, i, icon, b, (size, thick), &tip, ink, on, key == "Lyrics" && none);
        if !if key == "Queue" { crate::fly::button(app, ui, b, press) } else { press(app, ui) } {
            continue;
        }
        match key {
            "Lyrics" => {
                app.set.show_lyrics = !(app.set.show_lyrics && !app.set.show_queue);
                app.set.show_queue = false;
            }
            "Queue" => {
                app.set.show_queue = !app.set.show_queue;
                if app.set.show_queue {
                    app.set.show_lyrics = false;
                }
            }
            "Cinema" => app.cinema = true,
            "Mini" => app.mini = !app.mini,
            "Sound" => app.sound_open = !app.sound_open,
            _ => {
                // Who's controlled: this PC, or another device of yours.
                let items = app.far_menu();
                let high = 34.0 * items.len() as f32 + 14.0;
                app.show_menu((b.x, b.y - 10.0 - high), items);
            }
        }
        app.save_settings();
    }
    ui.slide_end();
}

// ---------------------------------------------------------------- its page in Settings

/// Whether that page is open and there's a bar to be seen with it.
pub fn on_show(app: &App) -> bool {
    app.overlay == Overlay::Settings && app.settings_page == "bar" && app.now_song().as_ref().is_some_and(|s| !app.is_away(s))
}

/// While its page is open the bar stays clear behind the settings, where it is and as big as it is.
pub fn show(app: &mut App, ui: &mut Ui, shade: f32) {
    if !on_show(app) {
        return;
    }
    let high = high(&app.set);
    let r = rect(8.0, ui.h - high - 8.0, ui.w - 16.0, high);
    let p = ui.p;
    let was = std::mem::replace(&mut ui.off, true);
    ui.g.push_opacity(r, shade);
    ui.g.fill(r.inset(1.0), 15.0, p.bar);
    ui.pane_edge(r, 16.0);
    draw(app, ui, r);
    ui.g.pop_layer();
    ui.off = was;
}

/// Where the settings go so they don't cover it: `r` is where they'd be.
pub fn make_room(app: &App, ui: &mut Ui, r: Rect) -> Rect {
    let t = ui.glide(id("settings above bar"), if on_show(app) { 1.0 } else { 0.0 }, 300.0);
    let floor = ui.h - high(&app.set) - 24.0;
    let h = r.h.min(floor - 16.0);
    let y = r.y.min(floor - h);
    rect(r.x, r.y + (y - r.y) * t, r.w, r.h + (h - r.h) * t)
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    let mut hit = false;
    r.card(ui);
    hit |= r.slide(ui, &icons::FULL_SCREEN, "Bar size", "Everything in it grows and shrinks along", &mut s.bar_size, SIZES, |v| format!("{v:.0}%"));
    hit |= r.switch(ui, &icons::TASKBAR, "Use the whole bar as progress bar", "Double-click it to skip to a moment. Hold the second click to drag it there", &mut s.bar_fills);
    hit |= r.choice(ui, &icons::PLAY, "Play button", if s.play_look == "auto" { "Automatic has a circle on Halftone, and none on Liquid Glass" } else { "" }, &mut s.play_look, &[("auto", "Automatic"), ("circle", "Circle"), ("plain", "No circle")]);
    let round = !plain_play(&s);
    hit |= r.only(ui, round).slide(ui, &icons::DOTS, "Play button circle", "How large the circle behind the play icon is", &mut s.play_circle, CIRCLES, |v| format!("{v:.0}%"));
    let lined = !s.bar_fills;
    hit |= r.only(ui, lined).switch(ui, &icons::WAVEFORM, "Waveform progress bar", "Shows where the song is loud and where it's quiet", &mut s.bar_wave);
    let lined = lined && !s.bar_wave;
    hit |= r.only(ui, lined).slide(ui, &icons::EQUALIZER, "Progress bar thickness", "", &mut s.bar_line, LINES, |v| format!("{v:.0}"));

    r.card(ui);
    if r.button(ui, &icons::GRID, "Player buttons", "How big and how thick they are is set on the page Icons", (None, "Open")) {
        app.settings_page = "icons".into();
    }

    r.label(ui, "Buttons at the bottom right");
    r.card(ui);
    let of = crate::sidebar::Arrange { movable: MOVES, first: None, last: "Volume", always: false, thick: s.player_icons.thick() };
    hit |= crate::sidebar::arrange(app, ui, rect(r.x(), r.y() + 4.0, r.w(), of.high()), &of, (&mut s.bar_order, &mut s.bar_hidden));
    r.go(of.high() + 8.0);

    r.card(ui);
    let came = Settings::default();
    let changed = (s.bar_size, s.bar_line, s.bar_fills, s.bar_wave, s.play_circle, &s.play_look) != (came.bar_size, came.bar_line, came.bar_fills, came.bar_wave, came.play_circle, &came.play_look) || !s.bar_hidden.is_empty() || crate::sidebar::in_order(&s.bar_order, MOVES) != MOVES;
    if r.only(ui, changed).sure(ui, &icons::UNDO, "Reset to default", "Everything here goes back to how it came", (Some(&icons::UNDO), "Reset"), "Sure?") {
        (s.bar_order, s.bar_hidden) = Default::default();
        (s.bar_size, s.bar_line, s.bar_fills, s.bar_wave, s.play_circle, s.play_look) = (came.bar_size, came.bar_line, came.bar_fills, came.bar_wave, came.play_circle, came.play_look);
        hit = true;
    }
    if hit {
        app.set = s;
        app.learn_shapes();
        app.save_settings();
    }
}

/// Play and the ones around it as they look now, on a bit of the bar.
pub fn strip(app: &mut App, ui: &mut Ui, r: Rect) {
    let (look, p) = (app.set.control_icons.clone(), ui.p);
    ui.g.fill(r, 0.0, p.bar);
    let was = std::mem::replace(&mut ui.off, true);
    let keys = Keys::bar(&look, 1.0, 1.24);
    // (All of it is in the middle, the heart too.)
    let cx = r.mid().0 - 26.0;
    transport(app, ui, (cx, r.mid().1), &keys, "strip");
    let x = cx + keys.wide() / 2.0 + 16.0;
    let liked = app.now_song().is_some_and(|s| app.is_liked(&s));
    heart_now(ui, id("strip heart"), rect(x, r.mid().1 - 18.0, 36.0, 36.0), liked, (16.0 * look.large(), look.thick()));
    ui.off = was;
}
