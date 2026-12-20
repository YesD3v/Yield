// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The lyrics, in the side panel and in cinema: the sung line is sharp and bright, the others are blurred and dimmed
//! by distance, each word fills in as it's sung, and when the next line starts every line travels there on its own.

use crate::app::{App, Item, LyricsLook, WindowAction};
use crate::gfx::*;
use crate::model::Song;
use crate::icons;
use crate::lang::{t, tf};
use crate::lyrics::Line;
use crate::screens;
use crate::ui::{Cursor, Ui, id};
use std::time::Instant;

pub const JUMP: f64 = 0.78;
pub const STAGGER: f64 = 0.045;

struct Row {
    y: f32,
    h: f32,
    /// (x, y, which word, of the second voice)
    words: Vec<(f32, f32, usize, bool)>,
    note_y: f32,
}

#[derive(Default)]
pub struct LyricView {
    key: u64,
    rows: Vec<Row>,
    tall: f32,
    active: Option<usize>,
    focus: Option<usize>,
    off: f32,
    /// Where each line set off from, and when.
    jumps: Vec<(f32, f64)>,
    synced: f32,
    placed: bool,
    /// In cinema: whether the song stands in the middle, and the cover that's shown, with the one it took over from.
    middle: bool,
    /// Since when there have been no lyrics, and when it was last drawn.
    missing: Option<f64>,
    drawn: u64,
    cover: Option<Song>,
    cover_old: Option<Song>,
    cover_late: f64,
}

#[derive(Clone, Copy)]
struct Look {
    main: Font,
    back: Font,
    note: Font,
    gap: f32,
    blur: f32,
    anchor: f32,
    top: f32,
    bottom: f32,
    dot: f32,
    pause: f32,
}

fn look(l: &LyricsLook, cinema: bool) -> Look {
    let (main, back, note, gap) = if cinema { (40.0, 25.0, 22.0, 14.0) } else { (27.0, 18.0, 15.5, 9.0) };
    let k = l.size as f32 / 100.0;
    let font = |size: f32, weight: u16| Font { display: true, ..Font::new(size * k, weight) };
    Look {
        main: font(main, 800),
        back: font(back, 700),
        note: Font::new(note * k, 600).wrap(0),
        gap: gap * l.gap as f32 / 100.0,
        blur: l.blur as f32 / 100.0 * if cinema { 1.0 } else { 0.7 },
        anchor: if cinema { 0.4 } else { 0.3 },
        top: if cinema { 320.0 } else { 8.0 },
        bottom: if cinema { 420.0 } else { 240.0 },
        dot: if cinema { 16.0 } else { 11.0 },
        pause: if cinema { 56.0 } else { 40.0 },
    }
}

/// Quick to leave, soft to arrive: a critically damped spring that lands exactly at 1.
fn spring(t: f64) -> f64 {
    const K: f64 = 6.5;
    (1.0 - (1.0 + K * t) * (-K * t).exp()) / (1.0 - (1.0 + K) * (-K).exp())
}

/// How much of its way something still has in front of it (1..0), `secs` after it set off.
pub fn way_left(secs: f64) -> f32 {
    let t = secs / JUMP;
    if t <= 0.0 { 1.0 } else if t >= 1.0 { 0.0 } else { 1.0 - spring(t) as f32 }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl LyricView {
    fn shift(&self, i: usize, now: f64) -> f32 {
        let Some((from, start)) = self.jumps.get(i).copied() else { return 0.0 };
        from * way_left(now - start)
    }

    fn lay(&mut self, ui: &mut Ui, lines: &[Line], l: &Look, w: f32) {
        self.rows.clear();
        let mut y = l.top;
        let place = |ui: &mut Ui, words: &[crate::lyrics::Word], f: &Font, back: bool, y: &mut f32, out: &mut Vec<(f32, f32, usize, bool)>| {
            let high = ui.g.measure("Ag", f, 0.0).1;
            let mut x = 0.0;
            let mut i = 0;
            while i < words.len() {
                // Syllables without a space between them stay together.
                let mut end = i + 1;
                while end < words.len() && !words[end - 1].text.ends_with(' ') {
                    end += 1;
                }
                let sizes: Vec<f32> = words[i..end].iter().map(|w| ui.g.measure(&w.text, f, 0.0).0).collect();
                let wide: f32 = sizes.iter().sum();
                if x > 0.0 && x + wide - f.size * 0.25 > w {
                    x = 0.0;
                    *y += high;
                }
                for (k, s) in (i..end).zip(sizes) {
                    out.push((x, *y, k, back));
                    x += s;
                }
                i = end;
            }
            *y += high;
        };
        for line in lines {
            y += l.gap;
            let start = y;
            let mut words = Vec::new();
            let mut inner = 0.0;
            if line.is_break {
                inner = l.pause;
            } else {
                if line.back_first && !line.back.is_empty() {
                    place(ui, &line.back, &l.back, true, &mut inner, &mut words);
                    inner += 3.0;
                }
                if !line.words.is_empty() {
                    place(ui, &line.words, &l.main, false, &mut inner, &mut words);
                } else if line.text.is_empty() {
                    inner += l.main.size * 0.7; // between verses
                }
                if !line.back_first && !line.back.is_empty() {
                    inner += 3.0;
                    place(ui, &line.back, &l.back, true, &mut inner, &mut words);
                }
            }
            let note_y = inner + 4.0;
            if !line.translation.is_empty() {
                inner = note_y + ui.g.measure(&line.translation, &l.note, w).1;
            }
            self.rows.push(Row { y: start, h: inner, words, note_y });
            y += inner + l.gap;
        }
        self.tall = y + l.bottom;
    }

    fn draw(&mut self, app: &mut App, ui: &mut Ui, view: Rect, cinema: bool) {
        let l = look(if cinema { &app.set.cinema_lyrics } else { &app.set.side_lyrics }, cinema);
        let lines: Vec<Line> = app.lines().to_vec();
        if lines.is_empty() {
            self.key = 0;
            return;
        }
        let noted = lines.iter().filter(|l| !l.translation.is_empty()).count();
        let key = id((app.lyrics_number, app.lyrics_pick, lines.len(), view.w.to_bits(), l.main.size.to_bits(), l.gap.to_bits(), noted, ui.g.scale.to_bits()));
        if self.key != key {
            let same = self.rows.len() == lines.len() && self.key != 0;
            self.key = key;
            self.lay(ui, &lines, &l, view.w - 4.0);
            self.jumps = vec![(0.0, 0.0); lines.len()];
            self.placed = false;
            if !same {
                (self.active, self.focus, self.off) = (None, None, 0.0);
            }
        }
        let synced = lines.iter().any(|l| l.time.is_some());
        let pos = app.position() - app.lyrics_shift();
        let now = ui.now;
        if app.playing() && synced {
            ui.busy = true;
        }

        // Which line is being sung.
        let mut at = None;
        for (i, line) in lines.iter().enumerate() {
            match line.starts() {
                Some(s) if s <= pos + 0.1 => at = Some(i),
                Some(_) => break,
                None => {}
            }
        }
        let over = at.is_some_and(|i| lines[i].ends().is_some_and(|e| pos > e + 1.2));
        let active = if over { None } else { at };

        // The wheel: the view follows the hand, and goes back to the song two seconds later.
        let sid = Ui::scroll_id(("lyrics", cinema), false);
        let held = app.lyrics_scrolled.is_some() || !synced;
        if let Some(s) = ui.scrolls.get(&sid) {
            if (s.to - self.synced).abs() > 0.5 && self.placed {
                app.lyrics_scrolled = Some(Instant::now());
            }
        }
        let max = (self.tall - view.h).max(0.0);
        let goal = |i: usize, me: &LyricView| (me.rows[i].y - view.h * l.anchor).clamp(0.0, max);
        if !held {
            if let Some(i) = at {
                let to = goal(i, self);
                if !self.placed {
                    self.off = to;
                    self.placed = true;
                } else if self.focus != Some(i) || (to - self.off).abs() > 0.5 {
                    let by = to - self.off;
                    if by.abs() <= view.h * 1.1 {
                        // The view jumps there, and every line travels on its own, one shortly after the other.
                        for k in 0..self.rows.len() {
                            let rank = if by > 0.0 { k as i64 - (i as i64 - 1) } else { i as i64 + 1 - k as i64 };
                            self.jumps[k] = (self.shift(k, now) + by, now + rank.clamp(0, 9) as f64 * STAGGER);
                        }
                    } else {
                        self.jumps.iter_mut().for_each(|j| *j = (by.signum() * 60.0, now));
                    }
                    self.off = to;
                }
            }
            self.placed = true;
        }
        let s = ui.scrolls.entry(sid).or_default();
        if !held {
            (s.at, s.to) = (self.off, self.off);
        }
        let rolled = ui.scroll(sid, view, self.tall);
        if held || app.lyrics_scrolled.is_some() {
            self.off = rolled;
        }
        self.synced = ui.scrolls[&sid].to;
        (self.active, self.focus) = (active, at.or(self.focus));
        if self.jumps.iter().any(|j| now - j.1 < JUMP && j.0 != 0.0) {
            ui.busy = true;
        }

        let p = ui.p;
        let lit = if p.glass { if p.light { Color::hex(0xF0101014) } else { Color::rgb(1.0, 1.0, 1.0) } } else { p.accent };
        let ink = |a: f32| if p.light { Color::hex(0xFF101014).alpha(a) } else { Color::rgb(1.0, 1.0, 1.0).alpha(a) };
        let (dim, back_dim) = if p.light { (ink(0.34), ink(0.25)) } else if p.glass { (ink(0.37), ink(0.27)) } else { (ink(0.36), ink(0.25)) };
        let focus = self.focus;
        for (i, line) in lines.iter().enumerate() {
            let row = &self.rows[i];
            let y = view.y + row.y - self.off + self.shift(i, now);
            if y > view.bottom() + 60.0 || y + row.h < view.y - 60.0 {
                continue;
            }
            let on = active == Some(i);
            let d = focus.map_or(i, |f| i.abs_diff(f)) as f32;
            let (blur, shown) = if !synced {
                (0.0, 1.0)
            } else if app.lyrics_scrolled.is_some() {
                (0.0, if on { 1.0 } else { 0.9 })
            } else if focus.is_none() {
                (d.min(4.0) * 1.8, 1.0 - d.min(5.0) * 0.08)
            } else if on {
                (0.0, 1.0)
            } else if d == 0.0 {
                (1.5, 0.85)
            } else {
                ((3.4 + (d - 1.0) * 1.7).min(9.0), (0.92 - d * 0.11).max(0.42))
            };
            let k = id(("line", cinema, i));
            let blur = ui.glide(k, blur * l.blur, 420.0);
            let shown = ui.glide(k ^ 1, shown, 420.0);
            let grown = ui.glide(k ^ 2, if on || !synced { 1.0 } else { 0.0 }, 380.0);
            let left = ui.glide(k ^ 3, if on { 1.0 } else { 0.0 }, if on { 1.0 } else { 560.0 }); // the light fades out
            let scale = 0.96 + 0.04 * grown;
            let r = rect(view.x, y, view.w, row.h);
            let got = ui.hit(k ^ 4, r);
            if got.hover && line.time.is_some() {
                ui.cursor = Cursor::Hand;
            }
            if got.clicked {
                if let Some(t) = line.time {
                    app.seek((t + app.lyrics_shift()).max(0.0));
                }
            }
            ui.g.push_move(scaled(scale, view.x, y + row.h / 2.0));
            if line.is_break {
                let (start, end) = (line.time.unwrap_or(0.0), line.end);
                dots(ui, view.x + 2.0, y + row.h / 2.0, l.dot, if on { Some(((pos - start) as f32, (end - start) as f32)) } else { None }, p.text.fade(shown));
            } else if on || left > 0.01 || !synced {
                // Drawn live: the light moves across it.
                for (x, wy, n, second) in &row.words {
                    let w = if *second { &line.back[*n] } else { &line.words[*n] };
                    let (f, off) = if *second { (&l.back, back_dim) } else { (&l.main, dim) };
                    let part = if !synced { 1.0 } else if !on || !line.word_timed { 1.0 } else { ((pos - w.start) / w.length().max(0.05)).clamp(0.0, 1.0) as f32 };
                    let bright = if !synced { ink(0.85) } else if *second { lit.fade(0.85) } else { lit };
                    ui.g.text_swept(&w.text, view.x + x, y + wy, f, off.fade(shown), off.mix(bright, if synced { left } else { 1.0 }).fade(shown), part);
                }
            } else {
                let words = &row.words;
                let area = rect(view.x, y, view.w, row.h);
                let key = id((self.key, i, p.light, p.glass));
                ui.g.blurred(key, area, blur / 3.0, shown, |g| {
                    for (x, wy, n, second) in words {
                        let w = if *second { &line.back[*n] } else { &line.words[*n] };
                        g.text_swept(&w.text, area.x + x, area.y + wy, if *second { &l.back } else { &l.main }, if *second { back_dim } else { dim }, dim, 0.0);
                    }
                });
            }
            if !line.translation.is_empty() {
                ui.g.text(&line.translation, rect(view.x + 1.0, y + row.note_y, view.w - 6.0, 200.0), &l.note, p.subtle.fade(shown));
            }
            ui.g.pop_move();
        }
    }
}

/// A break: a soft light travels across three dots, and they shrink away just before the next line.
fn dots(ui: &mut Ui, x: f32, y: f32, size: f32, time: Option<(f32, f32)>, c: Color) {
    let (mut all, mut scale, mut front) = (1.0, 1.0, -9.0);
    if let Some((gone, long)) = time {
        front = (gone / (long - 0.6).max(0.1)).clamp(0.0, 1.0) * 3.0;
        let out = smooth((long - gone) / 0.6);
        all = smooth(gone / 0.35).min(out);
        scale = 0.6 + 0.4 * out;
    }
    for i in 0..3 {
        let d = front - (i as f32 + 0.5);
        let peak = (-d * d / (2.0 * 0.38 * 0.38)).exp();
        let light = peak.max(0.3 * smooth(front - i as f32));
        let gap = size * 1.64;
        ui.g.circle(x + (size / 2.0 + i as f32 * gap) * scale, y - 3.0 * light, size / 2.0 * (1.0 + 0.22 * peak) * scale, c.fade((0.28 + 0.72 * light) * all));
    }
}

fn waiting(ui: &mut Ui, x: f32, y: f32, size: f32) {
    let c = ui.p.subtle;
    for i in 0..3 {
        let w = ((ui.now * 5.2 - i as f64 * 0.7).sin() * 0.5 + 0.5) as f32;
        ui.g.circle(x + i as f32 * size * 1.8, y - 3.0 * w, size / 2.0, c.fade(0.35 + 0.65 * w));
    }
    ui.busy = true;
}

pub fn sources(app: &mut App) -> Vec<Item> {
    let pick = app.lyrics_pick;
    app.lyrics.iter().enumerate().map(|(i, l)| {
        let what = [t("word by word"), t("line by line"), t("not timed")][l.kind as usize];
        Item::Do(if i == pick { &icons::CHECK } else { &icons::LYRICS }, format!("{} · {what}", l.from), Box::new(move |a: &mut App| a.pick_lyrics(i)))
    }).collect()
}

pub fn side(app: &mut App, ui: &mut Ui, v: &mut LyricView, r: Rect) {
    let p = ui.p;
    let view = rect(r.x + 22.0, r.y + 8.0, r.w - 44.0, r.h - 8.0);
    if app.lyrics_busy {
        return waiting(ui, r.x + 30.0, r.y + 30.0, 9.0);
    }
    if app.lyrics_offline() {
        return ui.g.icon(&icons::OFFLINE, r, 76.0, p.faint);
    }
    if app.no_lyrics() {
        let f = Font { display: true, line: 54.0, ..Font::new(54.0, 900) }.center();
        ui.g.text(t("No"), rect(r.x, r.mid().1 - 74.0, r.w, 60.0), &f, p.ghost);
        ui.g.text(t("lyrics"), rect(r.x, r.mid().1 - 20.0, r.w, 60.0), &f, p.ghost);
        return;
    }
    v.draw(app, ui, view, false);
    // Under the pointer: nudging them, and where they come from.
    let shown = ui.glide(id("lyric tools"), if ui.inside(&r) { 1.0 } else { 0.0 }, 240.0);
    if shown > 0.01 && !app.lyrics.is_empty() {
        let from = app.lyrics[app.lyrics_pick].from.clone();
        let timed = app.lyrics[app.lyrics_pick].kind < 2;
        let f = Font::new(12.5, 600);
        let fw = ui.g.measure(&from, &f, 0.0).0 + 36.0;
        let w = fw + 8.0 + if timed { 124.0 } else { 0.0 };
        let b = rect(r.x + (r.w - w) / 2.0, r.bottom() - 52.0, w, 38.0);
        let back = if p.light { Color::hex(0xF7FDFDFE) } else { Color::hex(0xF21A1A20) };
        ui.g.push_opacity(b.inset(-4.0), shown);
        ui.wall(b);
        ui.g.fill(b, 13.0, back);
        ui.g.edge(b, 13.0, 1.0, p.divider);
        let mut x = b.x + 4.0;
        if timed {
            shift_buttons(app, ui, x, b.y + 5.0, "side");
            x += 124.0;
            ui.g.fill(rect(x - 3.0, b.y + 9.0, 1.0, 20.0), 0.0, p.divider);
        }
        let s = rect(x, b.y + 5.0, fw, 28.0);
        let got = ui.press(id("lyrics from"), s);
        if got.hover {
            ui.g.fill(s, 9.0, p.hover);
        }
        ui.g.text_mid(&from, rect(x + 9.0, s.y, fw, s.h), &f, p.text);
        ui.g.icon(&icons::DOWN, rect(s.right() - 22.0, s.y, 16.0, s.h), 9.0, p.subtle);
        if got.clicked {
            let items = sources(app);
            let n = items.len() as f32;
            app.show_menu((s.x - 60.0, b.y - 20.0 - n * 34.0), items);
        }
        ui.g.pop_layer();
    }
}

pub fn shift_buttons(app: &mut App, ui: &mut Ui, x: f32, y: f32, key: &str) {
    let p = ui.p;
    if ui.icon_button(id((key, "sooner")), &icons::MINIMIZE, rect(x, y, 28.0, 28.0), 12.0, t("The lyrics come late: show them sooner"), false) {
        app.shift_lyrics(-0.1);
    }
    let words = format!("{:+.1} s", app.lyrics_shift());
    let b = rect(x + 28.0, y, 60.0, 28.0);
    let got = ui.press(id((key, "shift")), b);
    ui.g.text_mid(&words, b, &Font::new(12.5, 600).center(), if got.hover { p.accent } else { p.text });
    if got.clicked {
        app.shift_lyrics(0.0);
    }
    if ui.icon_button(id((key, "later")), &icons::ADD, rect(x + 88.0, y, 28.0, 28.0), 12.0, t("The lyrics come early: show them later"), false) {
        app.shift_lyrics(0.1);
    }
}

/// The whole window becomes the song: the cover and the controls on the left, big lyrics on the right.
pub fn cinema(app: &mut App, ui: &mut Ui, v: &mut LyricView) {
    let p = ui.p;
    let all = rect(0.0, 0.0, ui.w, ui.h);
    let black = Color::rgb(0.0, 0.0, 0.0);
    ui.g.fill_fade(all, 0.0, (0.0, 0.0), (ui.w, 0.0), &[(0.0, black.alpha(0.2)), (1.0, black.alpha(0.35))]);
    let body = rect(56.0, 56.0, ui.w - 96.0, ui.h - 80.0);
    let left = body.w * 5.0 / 11.0;
    // In the middle without lyrics, once they've been missing for a moment: ones that come quickly don't move the song.
    const PATIENCE: f64 = 1.5;
    let opened = ui.frame() - v.drawn > 4;
    v.drawn = ui.frame();
    if opened {
        v.missing = None;
    }
    if app.lyrics_busy || app.no_lyrics() {
        // (Opened on a song that's known to have none, it's there at once.)
        let since = *v.missing.get_or_insert(if opened && !app.lyrics_busy { f64::MIN } else { ui.now });
        v.middle = v.middle && !opened || ui.now - since >= PATIENCE;
        if !v.middle {
            ui.later(PATIENCE - (ui.now - since) + 0.005);
        }
    } else {
        (v.missing, v.middle) = (None, false);
    }
    let aside = ui.drift(id("cinema aside"), if v.middle { 0.0 } else { 1.0 }, 780.0);
    let room = (left - 40.0).max(200.0);
    let k = (body.h / 676.0).min(room / 420.0).min(1.0);
    let cx = all.mid().0 + (body.x + (left - 40.0) / 2.0 - all.mid().0) * aside;
    let (w, h) = (420.0, 676.0);
    ui.g.push_move(moved(cx - w * k / 2.0, body.y + (body.h - h * k) / 2.0));
    // (Scaled as a whole when the window is small; the pointer is scaled along.)
    ui.g.push_move(scaled(k, 0.0, 0.0));
    let mouse = ui.mouse;
    let origin = (cx - w * k / 2.0, body.y + (body.h - h * k) / 2.0);
    song(app, ui, v, w, origin, k);
    ui.mouse = mouse;
    ui.g.pop_move();
    ui.g.pop_move();

    // New lyrics rise into view once they're there.
    // (Not before the song has moved over to the left.)
    let there = !app.lyrics_busy && !app.no_lyrics() && aside > 0.999;
    let shown = ui.glide(id("cinema words"), if there { 1.0 } else { 0.0 }, if there { 520.0 } else { 140.0 });
    if shown > 0.01 && there {
        let r = rect(body.x + left, body.y, body.w - left - 24.0, body.h);
        if shown < 1.0 {
            ui.g.push_opacity(r, shown);
            ui.g.push_move(moved(0.0, 28.0 * (1.0 - shown)));
        }
        ui.g.push_fade(r, false, (r.h * 0.08).min(56.0), (r.h * 0.16).min(130.0));
        ui.clip(r);
        v.draw(app, ui, r, true);
        ui.unclip();
        ui.g.pop_layer();
        if shown < 1.0 {
            ui.g.pop_move();
            ui.g.pop_layer();
        }
    }

    // The buttons and the pointer fade away when the mouse rests for a moment, unless it's on them.
    let (leave, look, buttons) = (rect(10.0, 6.0, 44.0, 34.0), rect(ui.w - 10.0 - 120.0 - 8.0 - 82.0, 6.0, 82.0, 34.0), rect(ui.w - 10.0 - 120.0, 6.0, 120.0, 34.0));
    let on = [leave, look, buttons].iter().any(|b| b.has(ui.mouse.0, ui.mouse.1)) || app.cinema_look;
    let show = on || !app.cinema || ui.rest() < 2.5;
    if show && !on {
        ui.later((2.52 - ui.rest()).max(0.02));
    }
    if !show {
        ui.cursor = crate::ui::Cursor::Hidden;
    }
    let chrome = ui.glide(id("cinema chrome"), if show { 1.0 } else { 0.0 }, if show { 180.0 } else { 450.0 });
    if chrome > 0.002 {
        ui.g.push_opacity(rect(0.0, 0.0, ui.w, 54.0), chrome);
        ui.g.fill(leave, 11.0, p.chip);
        if ui.icon_button_in(id("leave cinema"), &icons::DOWN, leave.inset(3.0), 12.0, t("Leave cinema (Esc)"), p.subtle, 8.0) {
            app.cinema = false;
        }
        ui.g.fill(buttons, 11.0, p.chip);
        screens::window_buttons(app, ui, buttons.right() - 3.0, 9.0);
        ui.g.fill(look, 11.0, p.chip);
        ui.slide(id("cinema tools"), (look.x, look.y), p.hover, true);
        let c = if app.cinema_look { p.accent } else { p.subtle };
        if ui.icon_button_in(id("cinema look"), &icons::EQUALIZER, rect(look.x + 3.0, 9.0, 38.0, 28.0), 12.0, t("Settings"), c, 8.0) {
            app.cinema_look = !app.cinema_look;
        }
        let (icon, tip) = if app.full_screen { (&icons::LEAVE_FULL_SCREEN, "Exit full screen (Esc)") } else { (&icons::FULL_SCREEN, "Full screen (F11)") };
        if ui.icon_button_in(id("cinema full"), icon, rect(look.x + 41.0, 9.0, 38.0, 28.0), 12.0, t(tip), p.subtle, 8.0) {
            app.actions.push(WindowAction::FullScreen);
        }
        ui.slide_end();
        ui.g.pop_layer();
    }
    if !app.cinema {
        app.cinema_look = false;
    }
    let v = ui.glide(id("cinema panel"), if app.cinema_look { 1.0 } else { 0.0 }, if app.cinema_look { 200.0 } else { 140.0 });
    if v > 0.01 {
        look_panel(app, ui, v);
    }
}

/// Cinema's settings, under their button: how the lyrics look, and speed and effects.
fn look_panel(app: &mut App, ui: &mut Ui, v: f32) {
    let p = ui.p;
    // It grows or shrinks to what's picked.
    let sound = ui.glide(id("cinema sound"), if app.cinema_sound { 1.0 } else { 0.0 }, 260.0);
    let tall = 60.0 + 317.0 * (1.0 - sound) + crate::sound::tall(app, ui) * sound;
    let r = rect(ui.w - 342.0, 54.0 - 8.0 * (1.0 - v), 330.0, tall.min(ui.h - 66.0));
    let k = id("cinema panel wall");
    if app.cinema_look {
        // A click anywhere else closes it.
        ui.wall(rect(0.0, 46.0, ui.w, ui.h));
        if ui.hit(k ^ 1, rect(0.0, 46.0, ui.w, ui.h)).clicked {
            app.cinema_look = false;
        }
        ui.wall(r);
        ui.hit(k, r);
    }
    ui.g.push_opacity(r.inset(-30.0), v);
    ui.g.shadow(r, 16.0, 30.0, 10.0, 0.35);
    ui.g.fill(r, 16.0, p.floor.alpha(0.86));
    ui.g.fill(r, 16.0, p.sheet);
    ui.pane_edge(r, 16.0);
    let (x, w) = (r.x + 18.0, r.w - 36.0);
    let (f, bold) = (Font::new(13.0, 500), Font::new(13.0, 700));
    let mut l = app.set.cinema_lyrics.clone();
    let now = if app.cinema_sound { "sound" } else { "lyrics" };
    if let Some(to) = crate::sound::picks(ui, id("cinema tabs"), rect(x, r.y + 14.0, w - 36.0, 36.0), 2, now, &[("lyrics", "Lyrics"), ("sound", "Speed and effects")]) {
        app.cinema_sound = to == "sound";
    }
    let mut hit = ui.icon_button_in(id("cinema reset"), &icons::UNDO, rect(x + w - 26.0, r.y + 16.0, 32.0, 32.0), 13.0, t("Reset"), p.subtle, 9.0);
    if hit && app.cinema_sound {
        crate::sound::set_style(&mut app.set, "normal");
        app.apply_sound();
        hit = false;
    } else if hit {
        l = Default::default();
    }
    let view = rect(r.x, r.y + 58.0, r.w, r.h - 60.0);
    if app.cinema_sound {
        let (sid, all) = (Ui::scroll_id("cinema sound", false), crate::sound::tall(app, ui));
        ui.clip(view);
        ui.g.push_opacity(view, sound);
        let off = ui.scroll(sid, view, all);
        crate::sound::rows(app, ui, "cinema", x, view.y + 4.0 - off, w);
        ui.scrollbar(sid, view);
        ui.g.pop_layer();
        ui.unclip();
        ui.g.pop_layer();
        return;
    }
    ui.clip(view);
    ui.g.push_opacity(view, 1.0 - sound);
    let mut y = r.y + 52.0;
    for (name, value, from, to, step) in [("Distance between lines", &mut l.gap, 20.0, 300.0, 5.0), ("Text size", &mut l.size, 60.0, 160.0, 1.0), ("Blur strength", &mut l.blur, 0.0, 200.0, 5.0)] {
        ui.g.text(t(name), rect(x, y + 12.0, w - 60.0, 18.0), &f, p.text);
        ui.g.text(&format!("{value:.0}%"), rect(x + w - 60.0, y + 12.0, 60.0, 18.0), &bold.right(), p.text);
        let (moved, done) = ui.slider(id(("cinema", name)), rect(x, y + 34.0, w, 18.0), ((*value - from) / (to - from)) as f32);
        if let Some(m) = moved {
            let new: f64 = ((from + m as f64 * (to - from)) / step).round() * step;
            hit |= new != *value;
            *value = new;
        }
        hit |= done;
        ui.g.fill(rect(x, y + 64.0, w, 1.0), 0.0, p.divider);
        y += 65.0;
    }
    if hit {
        app.set.cinema_lyrics = l;
        app.save_settings();
    }
    ui.g.text_mid(t("Translate"), rect(x, y + 12.0, 200.0, 24.0), &f, p.text);
    if ui.toggle(id("cinema translate"), x + w - 40.0, y + 12.0, app.set.translate_lyrics) {
        app.set.translate_lyrics = !app.set.translate_lyrics;
        app.save_settings();
        app.translate();
    }
    ui.g.fill(rect(x, y + 48.0, w, 1.0), 0.0, p.divider);
    y += 49.0;
    // This song's.
    let some = !app.lyrics.is_empty();
    let o = if some { 1.0 } else { 0.4 };
    ui.g.text_mid(t("Timing of this song"), rect(x, y + 9.0, 180.0, 28.0), &f, p.text.fade(o));
    ui.off = !some;
    shift_buttons(app, ui, x + w + 6.0 - 116.0, y + 9.0, "cinema panel");
    ui.off = false;
    ui.g.text_mid(t("Lyrics from"), rect(x, y + 42.0, 180.0, 28.0), &f, p.text.fade(o));
    if some {
        let from = app.lyrics[app.lyrics_pick.min(app.lyrics.len() - 1)].from.clone();
        let fw = ui.g.measure(&from, &bold, 0.0).0 + 36.0;
        let s = rect(x + w + 8.0 - fw, y + 42.0, fw, 28.0);
        let got = ui.press(id("cinema from"), s);
        ui.light(id("cinema from"), s, 9.0, got.hover);
        ui.g.text_mid(&from, rect(s.x + 9.0, s.y, fw, s.h), &bold, p.text);
        ui.g.icon(&icons::DOWN, rect(s.right() - 22.0, s.y, 16.0, s.h), 9.0, p.subtle);
        if got.clicked {
            let items = sources(app);
            app.show_menu((s.x, s.bottom() + 4.0), items);
        }
    }
    ui.g.pop_layer();
    ui.unclip();
    ui.g.pop_layer();
}

/// The song, drawn at the origin, 420 wide; `o` and `k` are where that is on the window and how big.
fn song(app: &mut App, ui: &mut Ui, v: &mut LyricView, w: f32, o: (f32, f32), k: f32) {
    // What can be clicked is told in the window's own points, so the controls are drawn there.
    let p = ui.p;
    let Some(s) = app.current.clone() else { return };
    let c = rect(0.0, 0.0, w, w);
    ui.g.shadow(c, 18.0, 60.0, 14.0, 0.55);
    // A new cover fades in over the old one, once it's there.
    if v.cover.as_ref().is_none_or(|x| x.key() != s.key()) {
        let url = crate::links::cover(&s);
        let ready = url.as_ref().is_none_or(|u| app.images.get(&ui.g, u, c.w, ui.now).is_some());
        if v.cover_late == 0.0 {
            v.cover_late = ui.now;
        }
        if ready || v.cover.is_none() || !app.cinema || ui.now - v.cover_late > 3.0 {
            v.cover_old = v.cover.replace(s.clone()).filter(|_| app.cinema);
            v.cover_late = 0.0;
            ui.launch(id("cinema cover"), 1.0, 0.0, 460.0);
        } else {
            ui.later(0.05);
        }
    }
    let shown = v.cover.clone().unwrap_or_else(|| s.clone());
    screens::song_cover(app, ui, &shown, c, 18.0);
    let old = ui.glide(id("cinema cover"), 0.0, 460.0);
    if old <= 0.002 {
        v.cover_old = None;
    } else if let Some(o) = v.cover_old.clone() {
        ui.g.push_opacity(c, old);
        screens::song_cover(app, ui, &o, c, 18.0);
        ui.g.pop_layer();
    }
    // Its words slide in.
    let key = (id(("cinema song", s.key())) % 9973) as f32;
    if ui.glide(id("cinema song is"), key, 1.0) != key {
        ui.launch(id("cinema title"), 1.0, 0.0, 420.0);
    }
    let new = ui.glide(id("cinema title"), 0.0, 420.0);
    ui.g.push_move(moved(16.0 * new, 0.0));
    let (ink, quiet) = (p.text.fade(1.0 - 0.8 * new), p.subtle.fade(1.0 - 0.8 * new));
    let title = Font::heading(26.0);
    let mark = s.is_explicit == Some(true);
    let used = ui.g.text(&s.title, rect(0.0, w + 22.0, w - 60.0 - if mark { 26.0 } else { 0.0 }, 36.0), &title, ink).0;
    if mark {
        ui.explicit_mark(used + 9.0, w + 34.0);
    }
    ui.g.text(&s.artist, rect(0.0, w + 58.0, w - 60.0, 24.0), &Font::new(17.0, 500), quiet);
    ui.g.pop_move();
    ui.g.pop_move();
    ui.g.pop_move();
    let at = |x: f32, y: f32| (o.0 + x * k, o.1 + y * k);
    let (tx, ty) = at(0.0, w + 22.0);
    ui.hit(id("cinema words"), rect(tx, ty, (w - 60.0) * k, 62.0 * k)); // (so they travel under the pointer, if they're long)
    let (hx, hy) = at(w - 44.0, w + 32.0);
    let liked = app.is_liked(&s);
    if ui.glass_button(id("cinema heart"), if liked { &icons::HEART_FULL } else { &icons::HEART }, rect(hx, hy, 44.0 * k, 40.0 * k), "", liked) {
        app.toggle_like(&s);
    }
    let (lx, ly) = at(0.0, w + 108.0);
    let shown = screens::seek_line(app, ui, rect(lx, ly, w * k, 16.0), "cinema");
    let f = Font::new(12.0, 600);
    ui.g.text(&crate::model::clock(shown), rect(lx, ly + 18.0, 60.0, 16.0), &f, p.subtle);
    ui.g.text(&crate::model::clock(app.length), rect(lx + w * k - 60.0, ly + 18.0, 60.0, 16.0), &f.right(), p.subtle);
    let (px, py) = at(w / 2.0, w + 186.0);
    screens::transport(app, ui, px, py.max(ly + 70.0), if k > 0.7 { 1.5 } else { 1.0 }, "cinema");
    let (_, vy) = at(0.0, w + 244.0);
    screens::volume(app, ui, px - 98.0, vy.max(ly + 122.0), 150.0, "cinema");
    ui.g.push_move(IDENTITY);
    ui.g.push_move(IDENTITY);
}

/// For the settings: what the lyrics say about themselves.
pub fn about(app: &App) -> String {
    match app.lyrics.get(app.lyrics_pick) {
        Some(l) => tf("From {0}", &[&l.from]),
        None => t("Nothing is playing").into(),
    }
}
