// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The queue in the side panel: what was played, what's playing, what comes next. When something changes place, whether
//! a song ended or one was dropped, every row travels there on its own from where it was last seen, like the lyrics do.

use crate::app::App;
use crate::gfx::*;
use crate::icons;
use crate::lang::t;
use crate::lyric_view::{JUMP, STAGGER, way_left};
use crate::model::Song;
use crate::screens::song_cover;
use crate::skeleton::ROW;
use crate::ui::{Id, Ui, id};
use std::collections::HashMap;

const CARD: f32 = 68.0;
/// How far the list fades out at the top. "Now playing" rests below that, `LEAD` further from the last played song: so
/// it's never faded there, and that song can't be seen above it.
const FADE: f32 = 18.0;
const LEAD: f32 = 10.0;
/// How many shapes stand in for songs that are still being found.
const GHOSTS: usize = 7;
/// How long it stays scrolled away from the playing song with nobody using it.
const IDLE: f64 = 1.5;

/// How a row looks: how far down the panel, how much it's the playing song's card (0..1), and how strong.
#[derive(Clone, Copy, Default)]
struct Pose {
    y: f32,
    card: f32,
    shown: f32,
}

#[derive(Default)]
pub struct QueueView {
    frame: u64,
    /// What was in it, and what was playing.
    order: u64,
    playing: u64,
    /// Where everything was last drawn, and how far the list was scrolled then.
    seen: HashMap<Id, Pose>,
    off: f32,
    /// On their way: what's still missing of where they go, and when they set off.
    trips: HashMap<Id, (Pose, f64)>,
    synced: f32,
    /// When somebody last scrolled it.
    scrolled: Option<f64>,
    /// On its way back: where it set off from, and when.
    back: Option<(f32, f64)>,
    held: bool,
    /// The one that was let go of: it stays over the others until it's there.
    dropped: Option<Id>,
}

struct Row {
    key: Id,
    /// Who it was before, if it's new under this name: the next song becomes the playing one, and that one a played one.
    before: [Id; 2],
    y: f32,
    card: f32,
    shown: f32,
}

impl QueueView {
    /// Where a row is now.
    fn pose(&self, r: &Row, off: f32, now: f64) -> Pose {
        let (d, left) = self.trips.get(&r.key).map_or((Pose::default(), 0.0), |t| (t.0, way_left(now - t.1)));
        Pose { y: r.y - off + d.y * left, card: r.card + d.card * left, shown: r.shown + d.shown * left }
    }

    /// Everything sets off from where it was last seen to where it belongs now, one shortly after the other.
    fn set_off(&mut self, rows: &[Row], off: f32, high: f32, now: f64) {
        let mut trips: Vec<(usize, Pose)> = vec![];
        for (n, r) in rows.iter().enumerate() {
            let to = r.y - off;
            let Some(was) = [r.key, r.before[0], r.before[1]].iter().find_map(|k| self.seen.get(k)) else {
                // New here: it fades in.
                trips.push((n, Pose { y: 0.0, card: 0.0, shown: -r.shown }));
                continue;
            };
            let mut y = was.y - to;
            if y.abs() > high * 1.1 {
                y = y.signum() * 60.0; // from far away: only the last bit of the way
            }
            trips.push((n, Pose { y, card: was.card - r.card, shown: was.shown - r.shown }));
        }
        // Those in sight follow each other: from the top when they go up, from the bottom when they go down.
        let sight = |n: usize, d: &Pose| {
            let y = rows[n].y - off;
            d.y.abs() > 0.5 && (y.min(y + d.y) < high && y.max(y + d.y) > -CARD)
        };
        // (The playing song leaves together with its card, unless it's only just getting there.)
        let card = id(("queue part", "card"));
        let mut turns = vec![0i32; rows.len()];
        let mut turn = -1;
        for (n, d) in &trips {
            let with_card = *n > 0 && rows[n - 1].key == card && d.card == 0.0 && sight(n - 1, &trips[n - 1].1);
            if sight(*n, d) && !with_card {
                turn += 1;
            }
            turns[*n] = turn.max(0);
        }
        let last = turn.max(0);
        self.trips = trips.into_iter().filter(|(_, d)| d.y.abs() > 0.1 || d.card != 0.0 || d.shown.abs() > 0.01).map(|(n, d)| {
            let rank = if d.y >= 0.0 { turns[n] } else { last - turns[n] };
            (rows[n].key, (d, now + rank.min(16) as f64 * STAGGER))
        }).collect();
    }
}

fn label(ui: &mut Ui, text: &str, x: f32, y: f32) {
    let c = ui.p.faint;
    ui.g.text(&t(text).to_uppercase(), rect(x, y, 260.0, 16.0), &Font::new(11.0, 700), c);
}

pub fn draw(app: &mut App, ui: &mut Ui, v: &mut QueueView, r: Rect) {
    let p = ui.p;
    let now = ui.now;
    let coming = app.coming(400);
    let played: Vec<Song> = app.history.iter().rev().cloned().collect();
    let current = app.current.clone();

    // Everything in it, from the top: each under a name that stays with it while others come and go.
    let mut rows: Vec<Row> = Vec::with_capacity(played.len() + coming.len() + 4);
    let mut y = 8.0;
    let past = if played.is_empty() { 0.0 } else { 34.0 + played.len() as f32 * ROW };
    let mut times: HashMap<String, usize> = HashMap::new();
    let part = |name: &str, y: f32| Row { key: id(("queue part", name)), before: [0; 2], y, card: 0.0, shown: 1.0 };
    rows.push(part("past", y));
    for (n, s) in played.iter().enumerate() {
        let time = times.entry(s.key()).or_default();
        *time += 1;
        rows.push(Row { key: id(("past", s.key(), *time)) & !0xF, before: [id(("now", s.key())), 0], y: y + 34.0 + n as f32 * ROW, card: 0.0, shown: 0.55 });
    }
    y += if past > 0.0 { past + LEAD } else { 2.0 };
    let now_at = rows.len();
    rows.push(part("now", y));
    rows.push(part("card", y + 34.0));
    if let Some(s) = &current {
        rows.push(Row { key: id(("now", s.key())), before: [id(("first", s.key())), id(("latest", s.key()))], y: y + 34.0, card: 1.0, shown: 1.0 });
    }
    y += 34.0 + CARD;
    let next_at = rows.len();
    rows.push(part("next", y));
    let list = y + 44.0;
    // (The same song can come more than once. Counted from the end, so the others keep their names when the first is played.)
    let mut times: HashMap<String, usize> = HashMap::new();
    let names: Vec<Id> = coming.iter().rev().map(|c| {
        let time = times.entry(c.0.key()).or_default();
        *time += 1;
        id(("next", c.0.key(), *time)) & !0xF
    }).collect();
    for (n, (c, k)) in coming.iter().zip(names.iter().rev()).enumerate() {
        rows.push(Row { key: *k, before: [id(("now", c.0.key())), 0], y: list + n as f32 * ROW, card: 0.0, shown: 1.0 });
    }
    // Songs like the playing one are on their way: their shapes are there already.
    let finding = app.finding.is_some() && coming.is_empty();
    let ghosts = ui.glide(id("queue ghosts"), if finding { 1.0 } else { 0.0 }, if finding { 260.0 } else { 420.0 });
    let tall = list + coming.len().max(if finding { GHOSTS } else { 1 }) as f32 * ROW + 16.0;
    // Where it rests: "Now playing" at the top, with nothing of the last played song's cover showing above it.
    let home = if past > 0.0 { past + 8.0 } else { 0.0 };

    // It stays on the playing song. Scrolled away, it glides back there once nobody uses it for a moment.
    let sid = Ui::scroll_id("queue", false);
    let first = ui.frame() - v.frame > 1;
    v.frame = ui.frame();
    let to = ui.scrolls.get(&sid).map_or(0.0, |s| s.to);
    if first {
        (v.scrolled, v.back) = (None, None);
    } else if (to - v.synced).abs() > 0.5 {
        (v.scrolled, v.back) = (Some(now), None);
    }
    let held = app.drag_queue.filter(|h| h.0 < coming.len());
    if v.scrolled.is_some() && (held.is_some() || app.menu.is_some() || ui.is_down && r.has(ui.down_at.0, ui.down_at.1)) {
        (v.scrolled, v.back) = (Some(now), None);
    }
    let rest = v.scrolled.map_or(f64::MAX, |s| if ui.inside(&r) { (now - s).min(ui.rest()) } else { now - s });
    let playing = id((current.as_ref().map(|s| s.key()), played.len()));
    let order = id(rows.iter().map(|r| r.key).collect::<Vec<_>>());
    // (Another song while it's on its way back: the rows travel the rest of it.)
    let follow = first || v.playing != playing && (v.scrolled.is_none() || v.back.is_some());
    if follow {
        let s = ui.scrolls.entry(sid).or_default();
        (s.max, s.at, s.to) = (tall, home, home);
        (v.scrolled, v.back) = (None, None);
    } else if v.scrolled.is_some() && v.back.is_none() {
        if (to - home).abs() < 0.5 {
            v.scrolled = None;
        } else if rest >= IDLE {
            v.back = Some((ui.scrolls[&sid].at, now));
        } else {
            ui.later(IDLE - rest + 0.01);
        }
    }
    if let Some((from, start)) = v.back {
        // It sets off gently and lands gently; a longer way takes a little longer.
        let t = (((now - start) / (0.65 + ((from - home).abs() as f64 / 2000.0).min(0.45))) as f32).clamp(0.0, 1.0);
        let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
        let at = from + (home - from) * e;
        let s = ui.scrolls.entry(sid).or_default();
        (s.max, s.at, s.to) = (tall, at, at);
        ui.busy = true;
        if t >= 1.0 {
            (v.scrolled, v.back) = (None, None);
        }
    }
    let off = ui.scroll(sid, r, tall.max(r.h + home));
    ui.fade_ends(sid, r, (FADE, 34.0));
    v.synced = ui.scrolls[&sid].to;
    if first {
        v.trips.clear();
    } else if follow || v.order != order || v.held && held.is_none() {
        if !follow {
            // (What it was scrolled by meanwhile isn't a way to travel.)
            let by = v.off - off;
            v.seen.values_mut().for_each(|s| s.y += by);
        }
        v.set_off(&rows, off, r.h, now);
    }
    (v.order, v.playing, v.off, v.held) = (order, playing, off, held.is_some());
    v.trips.retain(|_, t| now - t.1 < JUMP);
    v.dropped = v.dropped.filter(|d| held.is_none() && v.trips.contains_key(d));
    ui.busy |= !v.trips.is_empty();
    v.seen.clear();

    let (x, w) = (r.x + 10.0, r.w - 20.0);
    let place = |v: &mut QueueView, n: usize| {
        let pose = v.pose(&rows[n], off, now);
        v.seen.insert(rows[n].key, pose);
        pose
    };
    let fill = p.raised;
    ui.slide(id("queue list"), (x, r.y - off), fill, false);
    let top = place(v, 0);
    if past > 0.0 {
        label(ui, "Recently played", x + 6.0, r.y + top.y + 10.0);
        for (n, s) in played.iter().enumerate() {
            let at = place(v, 1 + n);
            v.seen.insert(id(("latest", s.key())), at);
            let b = rect(x, r.y + at.y, w, ROW);
            if ui.sees(&b) && row(app, ui, s, rows[1 + n].key, b, at, 0.0) {
                app.play_list_one(s.clone());
            }
        }
    }
    let at = place(v, now_at);
    label(ui, "Now playing", x + 6.0, r.y + at.y + 12.0);
    let card = place(v, now_at + 1);
    let card = rect(x, r.y + card.y, w, CARD);
    if current.is_some() {
        ui.g.fill(card, 12.0, p.raised);
    }
    let at = place(v, next_at);
    let y = r.y + at.y;
    label(ui, if finding || app.comes_picked() { "Songs you might like" } else { "Up next" }, x + 6.0, y + 20.0);
    if !coming.is_empty() {
        if ui.icon_button(id("queue save"), &icons::PLAYLIST, rect(x + w - 60.0, y + 12.0, 28.0, 28.0), 13.0, t("Save the queue as a playlist"), false) {
            let all = app.current.iter().cloned().chain(coming.iter().map(|c| c.0.clone())).collect();
            app.edit_playlist(None, all);
        }
        if ui.icon_button(id("queue clear"), &icons::REMOVE, rect(x + w - 30.0, y + 12.0, 28.0, 28.0), 13.0, t("Clear the queue"), false) {
            app.clear_queue();
        }
    } else if !finding {
        ui.g.text(t("Nothing queued. Right-click a song to play it next or add it to the queue."), rect(x + 6.0, y + 46.0, w - 12.0, 40.0), &Font::new(12.0, 500).wrap(3), p.faint);
    }
    if held.is_some() && ui.is_down {
        // Near the top or the bottom, the list goes on by itself.
        let (up, down) = (r.y + 56.0 - ui.mouse.1, ui.mouse.1 - r.bottom() + 56.0);
        let by = if up > 0.0 { -up } else { down.max(0.0) };
        ui.nudge(sid, by.clamp(-90.0, 90.0) * 9.0 * ui.dt);
    }
    let list = r.y + list - off;
    if ghosts > 0.01 {
        let area = rect(x, list, w, GHOSTS as f32 * ROW);
        ui.g.push_opacity(area, ghosts);
        for n in 0..GHOSTS {
            let b = rect(x, list + n as f32 * ROW, w, ROW);
            if ui.sees(&b) {
                ui.g.push_opacity(b, 1.0 - n as f32 / GHOSTS as f32 * 0.8);
                crate::skeleton::queued(ui, b, n);
                ui.g.pop_layer();
            }
        }
        ui.g.pop_layer();
        // What was found comes in where its shape was.
        if !coming.is_empty() {
            ui.g.push_opacity(rect(r.x, r.y - 40.0, r.w, r.h + 80.0), 1.0 - ghosts);
        }
    }
    let target = held.map(|(_, grab)| (((ui.mouse.1 - grab - list) / ROW).round().max(0.0) as usize).min(coming.len() - 1));
    let mut lifted = None;
    let mut landing = None;
    for (n, (s, queued, at)) in coming.iter().enumerate() {
        let i = next_at + 1 + n;
        let k = rows[i].key;
        let mut pose = place(v, i);
        // While one is dragged, the others make room for it.
        let mut aside = 0.0;
        if let (Some((from, _)), Some(target)) = (held, target) {
            if n == from {
                lifted = Some((s, k));
                continue; // drawn last, over the others
            }
            aside = if from < n && n <= target { -ROW } else if target <= n && n < from { ROW } else { 0.0 };
        }
        let moved = ui.glide(k ^ 4, aside, 200.0);
        if held.is_some() {
            pose.y += moved;
            v.seen.insert(k, pose);
        }
        let first = id(("first", s.key()));
        v.seen.entry(first).or_insert(pose);
        let b = rect(x, r.y + pose.y, w, ROW);
        if !ui.sees(&b) {
            continue;
        }
        if v.dropped == Some(k) {
            landing = Some((s, k, b, pose, v.trips.get(&k).map_or(0.0, |t| way_left(now - t.1))));
            continue;
        }
        let over = ui.inside(&b) && held.is_none();
        if row(app, ui, s, k ^ 1, b, pose, 0.0) && held.is_none() {
            app.play_coming(*queued, *at);
        }
        if held.is_none() && ui.holds(k ^ 1) && (ui.mouse.1 - ui.down_at.1).abs() > 5.0 {
            app.drag_queue = Some((n, ui.down_at.1 - b.y));
            ui.busy = true;
        }
        if over && ui.icon_button(k ^ 2, &icons::CLOSE, rect(b.right() - 34.0, b.y + 12.0, 28.0, 28.0), 11.0, t("Take it out of the queue"), false) {
            app.take_out(*queued, *at);
        }
    }
    // The playing song, over the ones passing by.
    if let Some(s) = &current {
        let at = place(v, now_at + 2);
        words(app, ui, s, rect(x, r.y + at.y, w, ROW + (CARD - ROW) * at.card), at);
        crate::waves::playing(app, ui, rect(card.right() - 36.0, card.y, 28.0, card.h), p.accent.fade(at.card));
        if ui.hit(id("now card"), card).right {
            let items = app.song_menu(s, None);
            app.show_menu(ui.mouse, items);
        }
    }
    if let (Some((s, k)), Some((_, grab))) = (lifted, held) {
        let b = rect(x, (ui.mouse.1 - grab).clamp(r.y, r.bottom() - ROW), w, ROW);
        let pose = Pose { y: b.y - r.y, card: 0.0, shown: 1.0 };
        v.seen.insert(k, pose); // (let go of, it travels from here)
        row(app, ui, s, k ^ 1, b, pose, 1.0);
        if !ui.is_down {
            v.dropped = Some(k);
        }
    }
    if ghosts > 0.01 && !coming.is_empty() {
        ui.g.pop_layer();
    }
    if let Some((s, k, b, pose, left)) = landing {
        row(app, ui, s, k ^ 1, b, pose, left);
    }
    ui.slide_end();
    if !ui.is_down {
        app.drag_queue = None;
        if let (Some((from, _)), Some(to)) = (held, target) {
            app.move_coming(from, to);
        }
    }
    if held.is_some() {
        ui.busy = true;
    }
    ui.unfade();
    ui.scrollbar(sid, r);
}

fn row(app: &mut App, ui: &mut Ui, s: &Song, k: u64, b: Rect, at: Pose, lifted: f32) -> bool {
    let p = ui.p;
    let got = ui.press(k, b);
    let h = ui.glide(k, if got.hover || lifted > 0.5 { 1.0 } else { 0.0 }, 180.0);
    if lifted > 0.0 {
        // (Let go of, it settles: its shadow and its ground fade on the last bit of the way.)
        let o = (lifted * 4.0).min(1.0);
        ui.g.shadow(b, 8.0, 20.0, 5.0, 0.35 * o);
        ui.g.fill(b, 8.0, p.floor.fade(o));
        ui.g.fill(b, 8.0, p.hover.fade(h * 0.8 * o));
    } else {
        ui.light(k, b, 8.0, got.hover);
    }
    let dim = if app.is_away(s) { at.shown.min(0.36) } else if crate::ai::silent(s) { at.shown.min(0.42) } else { at.shown };
    words(app, ui, s, b, Pose { shown: dim + (1.0 - dim) * h, ..at });
    if got.right {
        let items = app.song_menu(s, None);
        app.show_menu(ui.mouse, items);
    }
    got.clicked
}

/// A song's cover and words: in a row, in the playing song's card, or on the way from one to the other.
fn words(app: &mut App, ui: &mut Ui, s: &Song, b: Rect, at: Pose) {
    let p = ui.p;
    let (c, o) = (at.card.clamp(0.0, 1.0), at.shown.clamp(0.0, 1.0));
    if o <= 0.005 {
        return;
    }
    if o < 1.0 {
        ui.g.push_opacity(rect(b.x, b.y, b.w, CARD), o);
    }
    let side = 40.0 + 12.0 * c;
    song_cover(app, ui, s, rect(b.x + 6.0 + 2.0 * c, b.y + 6.0 + 2.0 * c, side, side), 6.0 + 2.0 * c);
    let left = b.x + 56.0 + 16.0 * c;
    let mut x = left;
    if app.is_pick(s) && c < 0.5 {
        ui.g.icon(&icons::SPARKLE, rect(x - 1.0, b.y + 9.0, 11.0, 18.0), 7.2, p.accent.fade(1.0 - 2.0 * c));
        x += 15.0 * (1.0 - 2.0 * c);
    }
    let size = 13.0 + (c * 4.0).round() / 4.0;
    ui.g.text(&s.title, rect(x, b.y + 8.0 + 6.0 * c, b.right() - x - 38.0, 20.0), &Font::new(size, 700).of(Text::Songs), p.text.mix(p.accent, c));
    ui.g.text(&s.artist, rect(left, b.y + 27.0 + 9.0 * c, b.right() - left - 40.0, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
    if o < 1.0 {
        ui.g.pop_layer();
    }
}
