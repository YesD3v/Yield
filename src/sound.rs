// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Speed and effects at hand: in the tile that grows out of the player bar, and in cinema.

use crate::app::{App, Settings};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::ui::{Id, Ui, id};

pub const STYLES: [(&str, &str); 4] = [("normal", "Normal"), ("slowed", "Slowed"), ("slowedreverb", "Slowed + reverb"), ("nightcore", "Nightcore")];
pub const ROOMS: [(&str, &str); 3] = [("room", "A room"), ("hall", "A hall"), ("space", "Huge")];

/// Which of the usual edits this is, or "own".
pub fn style(s: &Settings) -> &'static str {
    let plain = s.semitones == 0.0 && !s.orbit && s.scene.is_empty();
    match (s.speed, s.reverb) {
        (v, 0.0) if plain && v == 1.0 => "normal",
        (v, 0.0) if plain && s.pitch_follows && v == 0.85 => "slowed",
        (v, e) if plain && s.pitch_follows && v == 0.85 && e == 35.0 => "slowedreverb",
        (v, 0.0) if plain && s.pitch_follows && v == 1.25 => "nightcore",
        _ => "own",
    }
}

pub fn set_style(s: &mut Settings, to: &str) {
    (s.speed, s.pitch_follows, s.reverb, s.semitones, s.orbit) = match to {
        "slowed" => (0.85, true, 0.0, 0.0, false),
        "slowedreverb" => (0.85, true, 35.0, 0.0, false),
        "nightcore" => (1.25, true, 0.0, 0.0, false),
        _ => (1.0, false, 0.0, 0.0, false),
    };
    s.scene.clear();
}

pub fn changed(s: &Settings) -> bool {
    s.speed != 1.0 || s.pitch_follows || s.semitones != 0.0 || s.reverb != 0.0 || s.orbit || !s.scene.is_empty()
}

/// A few choices in a grid of equal fields; the mark glides to what's picked. Returns the new one.
pub fn picks(ui: &mut Ui, k: Id, r: Rect, across: usize, at: &str, all: &[(&'static str, &'static str)]) -> Option<&'static str> {
    let p = ui.p;
    let down = all.len().div_ceil(across);
    let (w, h) = ((r.w - 6.0) / across as f32, (r.h - 6.0) / down as f32);
    let field = |n: usize| rect(r.x + 3.0 + (n % across) as f32 * w, r.y + 3.0 + (n / across) as f32 * h, w, h);
    ui.g.fill(r, 12.0, p.raised);
    let on = all.iter().position(|c| c.0 == at);
    // (A style of one's own is none of them: the mark fades where it was.)
    let lit = ui.glide(k ^ 4, if on.is_some() { 1.0 } else { 0.0 }, 200.0);
    let was = ui.sizes.get(&(k ^ 5)).copied().unwrap_or(0.0) as usize;
    let to = on.unwrap_or(was);
    ui.sizes.insert(k ^ 5, to as f32);
    let x = ui.glide(k ^ 1, (to % across) as f32, 260.0);
    let y = ui.glide(k ^ 2, (to / across) as f32, 260.0);
    ui.g.fill(rect(r.x + 3.0 + x * w, r.y + 3.0 + y * h, w, h), 9.0, p.accent.fade(lit));
    ui.slide(k ^ 8, (r.x, r.y), p.raised, false);
    let mut picked = None;
    for (n, (key, name)) in all.iter().enumerate() {
        let (c, i) = (field(n), id((k, n)));
        let got = ui.press(i, c);
        let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let me = ui.glide(i ^ 3, if Some(n) == on { 1.0 } else { 0.0 }, 200.0);
        ui.light(i, c, 9.0, got.hover && Some(n) != on);
        if got.clicked && Some(n) != on {
            picked = Some(*key);
        }
        ui.g.text_mid(t(name), c.inset(4.0), &Font::new(12.5, 600).center(), p.subtle.mix(p.text, h).mix(p.on_accent, me));
    }
    ui.slide_end();
    picked
}

const SLIDE: f32 = 53.0;
const SWITCH: f32 = 42.0;
const FIELDS: f32 = 70.0;

/// How wide the tile's inside is, and how many effects are next to each other in there.
const WIDE: f32 = 300.0;
const ACROSS: usize = 2;

/// How much of the rows that only matter sometimes is there: which room, how long a turn takes, and how much of an effect.
fn extra(app: &App, ui: &mut Ui) -> [f32; 3] {
    let there = [("sound room", app.set.reverb > 0.0), ("sound turn", app.set.orbit), ("sound place", !app.set.scene.is_empty())];
    there.map(|(what, on)| ui.glide(id(what), f32::from(u8::from(on)), 260.0))
}

pub fn tall(app: &App, ui: &mut Ui) -> f32 {
    let [room, turn, much] = extra(app, ui);
    FIELDS + 8.0 + 4.0 * SLIDE + 2.0 * SWITCH + room * 46.0 + turn * SLIDE + 40.0 + crate::places::high(WIDE, ACROSS) + 6.0 + much * SLIDE + 8.0
}

/// All of it, one under the other. `key` says where, so each place's controls are their own.
pub fn rows(app: &mut App, ui: &mut Ui, key: &str, x: f32, mut y: f32, w: f32) {
    let mut s = app.set.clone();
    let mut hit = false;
    let [room, turn, much] = extra(app, ui);
    if let Some(to) = picks(ui, id((key, "style")), rect(x, y, w, FIELDS), 2, style(&s), &STYLES) {
        set_style(&mut s, to);
        hit = true;
    }
    y += FIELDS + 8.0;
    hit |= slide(ui, id((key, "speed")), "Speed", (x, y, w), &mut s.speed, (0.5, 2.0, 0.05), |v| format!("{}×", (v * 100.0).round() / 100.0));
    y += SLIDE;
    hit |= switch(ui, id((key, "follows")), "Pitch follows the speed", (x, y, w), &mut s.pitch_follows);
    y += SWITCH;
    hit |= slide(ui, id((key, "pitch")), "Pitch", (x, y, w), &mut s.semitones, (-12.0, 12.0, 1.0), |v| if v == 0.0 { "0".into() } else { format!("{v:+.0}") });
    y += SLIDE;
    hit |= slide(ui, id((key, "reverb")), "Reverb", (x, y, w), &mut s.reverb, (0.0, 100.0, 1.0), |v| if v == 0.0 { t("Off").into() } else { format!("{v:.0}%") });
    y += SLIDE;
    if room > 0.01 {
        unfold(ui, rect(x, y, w, 46.0), room, |ui| {
            if let Some(to) = picks(ui, id((key, "room")), rect(x, y + 2.0, w, 36.0), 3, &s.room, &ROOMS) {
                s.room = to.into();
                hit = true;
            }
        });
        y += 46.0 * room;
    }
    hit |= switch(ui, id((key, "orbit")), "8D audio", (x, y, w), &mut s.orbit);
    y += SWITCH;
    if turn > 0.01 {
        unfold(ui, rect(x, y, w, SLIDE), turn, |ui| {
            hit |= slide(ui, id((key, "turn")), "Rotation time", (x, y, w), &mut s.orbit_seconds, (3.0, 30.0, 1.0), |v| tf("{0} s", &[&format!("{v:.0}")]));
        });
        y += SLIDE * turn;
    }
    hit |= slide(ui, id((key, "bass")), "Bass booster", (x, y, w), &mut s.bass, (0.0, 100.0, 5.0), |v| if v == 0.0 { t("Off").into() } else { format!("{v:.0}%") });
    y += SLIDE;
    ui.g.text(t("Effects"), rect(x, y + 10.0, w, 18.0), &Font::new(13.0, 500), ui.p.text);
    y += 40.0;
    let high = crate::places::high(WIDE, ACROSS);
    if let Some(to) = crate::places::grid(app, ui, key, rect(x, y, w, high), ACROSS, &s.scene) {
        s.scene = to.into();
        hit = true;
    }
    y += high + 6.0;
    if much > 0.01 {
        unfold(ui, rect(x, y, w, SLIDE), much, |ui| {
            hit |= slide(ui, id((key, "much")), "How much of the effect", (x, y, w), &mut s.scene_much, (10.0, 100.0, 5.0), |v| format!("{v:.0}%"));
        });
    }
    if hit {
        app.set = s;
        app.apply_sound();
    }
}

/// Something that takes its room bit by bit.
fn unfold(ui: &mut Ui, r: Rect, part: f32, draw: impl FnOnce(&mut Ui)) {
    let wide = rect(r.x - 8.0, r.y, r.w + 16.0, r.h * part);
    ui.clip(wide);
    ui.g.push_opacity(wide, part);
    draw(ui);
    ui.g.pop_layer();
    ui.unclip();
}

fn slide(ui: &mut Ui, k: Id, name: &str, (x, y, w): (f32, f32, f32), v: &mut f64, (from, to, step): (f64, f64, f64), said: impl Fn(f64) -> String) -> bool {
    let p = ui.p;
    let mut hit = false;
    // (The slider first: what's said next to its name is already the new value.)
    let (got, _) = ui.slider(k, rect(x, y + 26.0, w, 18.0), ((*v - from) / (to - from)) as f32);
    if let Some(g) = got {
        let new = (((from + g as f64 * (to - from)) / step).round() * step).clamp(from, to);
        hit = (new - *v).abs() > step / 4.0;
        *v = new;
    }
    ui.g.text(t(name), rect(x, y + 6.0, w - 64.0, 18.0), &Font::new(13.0, 500), p.text);
    ui.g.text(&said(*v), rect(x + w - 60.0, y + 6.0, 60.0, 18.0), &Font::new(13.0, 700).right(), p.text);
    hit
}

fn switch(ui: &mut Ui, k: Id, name: &str, (x, y, w): (f32, f32, f32), on: &mut bool) -> bool {
    let p = ui.p;
    ui.g.text_mid(t(name), rect(x, y + 8.0, w - 52.0, 24.0), &Font::new(13.0, 500), p.text);
    let hit = ui.toggle(k, x + w - 40.0, y + 8.0, *on);
    if hit {
        *on = !*on;
    }
    hit
}

/// Back to how songs were made, when they aren't. `right` is where it ends.
pub fn reset(app: &mut App, ui: &mut Ui, key: &str, right: f32, y: f32) {
    let shown = ui.glide(id((key, "reset shown")), if changed(&app.set) { 1.0 } else { 0.0 }, 180.0);
    if shown < 0.01 {
        return;
    }
    let w = ui.small_width(t("Reset"), true);
    let r = rect(right + 12.0 - w, y, w, 28.0);
    ui.g.push_opacity(r, shown);
    if ui.icon_words(id((key, "reset")), &icons::UNDO, t("Reset"), r) {
        set_style(&mut app.set, "normal");
        app.apply_sound();
    }
    ui.g.pop_layer();
}

const HEAD: f32 = 50.0;

/// How large the tile over the player bar is.
pub fn size(app: &App, ui: &mut Ui, most: f32) -> (f32, f32) {
    (336.0, (HEAD + tall(app, ui)).min(most))
}

/// What's in the tile over the player bar. `r` is all of it, `now` the part that's there while it grows.
pub fn tile(app: &mut App, ui: &mut Ui, r: Rect, now: Rect, part: f32) {
    let shown = ((part - 0.4) / 0.6).clamp(0.0, 1.0);
    if app.sound_open {
        ui.wall(now);
        ui.hit(id("sound tile"), now);
    }
    if shown <= 0.0 {
        return;
    }
    let p = ui.p;
    ui.clip(now);
    ui.g.push_opacity(now, shown);
    ui.g.push_move(moved(0.0, 14.0 * (1.0 - shown)));
    let was = std::mem::replace(&mut ui.off, !app.sound_open);
    let (x, w) = (r.x + 20.0, r.w - 36.0);
    ui.g.text_mid(t("Speed and effects"), rect(x, r.y + 13.0, w - 96.0, 28.0), &Font::new(15.0, 700), p.text);
    reset(app, ui, "tile", x + w, r.y + 13.0);
    let view = rect(r.x, r.y + HEAD, r.w, r.h - HEAD);
    let (sid, tall) = (Ui::scroll_id("sound tile", false), tall(app, ui));
    ui.clip(view);
    let off = ui.scroll(sid, view, tall);
    ui.fade(sid, view);
    rows(app, ui, "tile", x, view.y - off, w);
    ui.unfade();
    ui.scrollbar(sid, view);
    ui.unclip();
    ui.off = was;
    ui.g.pop_move();
    ui.g.pop_layer();
    ui.unclip();
}
