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
    /// Whether the hand had the lyrics last time, and the way back to the song after it let go: from where, since when.
    was_held: bool,
    back: Option<(f32, f64)>,
    /// In cinema: how much of its bar shows, and where the tab in the middle of it was drawn.
    chrome: f32,
    tab: Rect,
    /// The list of where they come from, while it's open.
    list: u64,
    /// It's one in the settings, which shows what they do (see `App::on_stage`).
    pub picture: bool,
}

/// How long the way back to the sung line takes, once the wheel lets go.
const BACK: f64 = 0.9;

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
    let font = |size: f32, weight: u16| Font { display: true, ..Font::new(size * k, weight) }.of(Text::Lyrics);
    Look {
        main: font(main, 800),
        back: font(back, 700),
        note: Font::new(note * k, 600).wrap(0).of(Text::Lyrics),
        gap: gap * l.gap as f32 / 100.0,
        blur: l.blur as f32 / 100.0 * if cinema { 1.0 } else { 0.7 },
        anchor: if cinema { 0.42 } else { 0.3 },
        top: if cinema { 380.0 } else { 8.0 },
        bottom: if cinema { 480.0 } else { 240.0 },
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

/// Where the words of a line go, in rows no wider than `w`: (left, top) of each, and how high they are together.
pub fn flow(ui: &mut Ui, words: &[crate::lyrics::Word], f: &Font, w: f32, centered: bool) -> (Vec<(f32, f32)>, f32) {
    let high = ui.g.measure("Ag", f, 0.0).1;
    let sizes: Vec<(f32, f32)> = words.iter().map(|w| {
        // (With the space after it, and without.)
        let bare = w.text.trim_end();
        let wide = ui.g.measure(&w.text, f, 0.0).0;
        (wide, if bare.len() == w.text.len() { wide } else { ui.g.measure(bare, f, 0.0).0 })
    }).collect();
    place(words, &sizes, w, centered, high)
}

/// The way each word runs, as it's read, and the line's own way (set by its first word that has one). A word with
/// no way of its own (numbers, marks) takes the way around it: the same on both sides where there are both,
/// else the way before it, else after it.
fn ways(words: &[crate::lyrics::Word]) -> (Vec<bool>, bool) {
    let strong: Vec<Option<bool>> = words.iter().map(|w| w.text.chars().find_map(way)).collect();
    let own = strong.iter().flatten().next().copied().unwrap_or(false);
    let mut out = Vec::with_capacity(words.len());
    for i in 0..words.len() {
        out.push(match strong[i] {
            Some(s) => s,
            None => {
                let before = (0..i).rev().find_map(|j| strong[j]);
                let after = (i + 1..words.len()).find_map(|j| strong[j]);
                match (before, after) {
                    (Some(a), Some(b)) if a == b => a,
                    (Some(a), _) => a,
                    (_, Some(b)) => b,
                    _ => own,
                }
            }
        });
    }
    (out, own)
}

/// Placing words of `sizes` (each with the space after it, and without) in rows no wider than `w`, `high` each.
/// Words are kept as they're read, so a line that runs right to left starts at `w`: in each row the runs of words
/// that run the same way stand backwards, and a right-to-left run has its words backwards wherever it stands.
fn place(words: &[crate::lyrics::Word], sizes: &[(f32, f32)], w: f32, centered: bool, high: f32) -> (Vec<(f32, f32)>, f32) {
    let (dirs, rtl) = ways(words);
    let bare = |i: usize| sizes[i].1;
    let space = |i: usize| sizes[i].0 - sizes[i].1;
    let wide = |a: usize, b: usize| sizes[a..b - 1].iter().map(|s| s.0).sum::<f32>() + sizes[b - 1].1;

    // Syllables without a space between them stay together, if they fit in a row.
    let mut atoms: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut end = i + 1;
        while end < words.len() && !words[end - 1].text.ends_with(' ') && !words[end].row {
            end += 1;
        }
        let step = if wide(i, end) > w { 1 } else { end - i };
        for a in (i..end).step_by(step) {
            atoms.push((a, a + step));
        }
        i = end;
    }

    // The atoms in rows, as they're read.
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut row: Vec<usize> = Vec::new();
    let mut cursor = 0.0;
    for (a, b) in atoms {
        if cursor > 0.0 && (cursor + wide(a, b) > w || words[a].row) {
            rows.push(std::mem::take(&mut row));
            cursor = 0.0;
        }
        row.extend(a..b);
        cursor += wide(a, b) + space(b - 1);
    }
    if !row.is_empty() {
        rows.push(row);
    }

    let mut out: Vec<(f32, f32)> = vec![(0.0, 0.0); words.len()];
    for (n, row) in rows.iter().enumerate() {
        let y = n as f32 * high;
        let all: f32 = row.iter().map(|&i| bare(i)).sum::<f32>() + row[..row.len() - 1].iter().map(|&i| space(i)).sum::<f32>();
        let start = if centered { ((w - all) / 2.0).max(0.0) } else if rtl { (w - all).max(0.0) } else { 0.0 };
        // Runs running the same way, as they're read: seen, a right-to-left line has them backwards.
        let mut runs: Vec<(bool, Vec<usize>)> = Vec::new();
        for &i in row {
            if runs.last().is_some_and(|(d, _)| *d == dirs[i]) {
                runs.last_mut().unwrap().1.push(i);
            } else {
                runs.push((dirs[i], vec![i]));
            }
        }
        if rtl {
            runs.reverse();
        }
        let mut order: Vec<usize> = Vec::with_capacity(row.len());
        for (d, idx) in &runs {
            if *d {
                order.extend(idx.iter().rev().copied());
            } else {
                order.extend(idx.iter().copied());
            }
        }
        // As they're seen, left to right: the space between two words is the earlier one's, read either way.
        let (mut x, mut seen) = (start, None::<usize>);
        for i in order {
            if let Some(p) = seen {
                x += space(p.min(i));
            }
            out[i] = (x, y);
            x += bare(i);
            seen = Some(i);
        }
    }
    (out, if rows.is_empty() { high } else { rows.len() as f32 * high })
}

impl LyricView {
    /// Where the view is drawn: on its way back to the song, or where it is.
    fn drawn_off(&self, now: f64) -> f32 {
        match self.back {
            Some((from, start)) => {
                let t = ((now - start) / BACK).clamp(0.0, 1.0) as f32;
                let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
                from + (self.off - from) * e
            }
            None => self.off,
        }
    }

    fn shift(&self, i: usize, now: f64) -> f32 {
        let Some((from, start)) = self.jumps.get(i).copied() else { return 0.0 };
        from * way_left(now - start)
    }

    fn lay(&mut self, ui: &mut Ui, lines: &[Line], l: &Look, w: f32) {
        self.rows.clear();
        let mut y = l.top;
        let place = |ui: &mut Ui, words: &[crate::lyrics::Word], f: &Font, back: bool, y: &mut f32, out: &mut Vec<(f32, f32, usize, bool)>| {
            let (places, high) = flow(ui, words, f, w, false);
            out.extend(places.iter().enumerate().map(|(k, (x, wy))| (*x, *y + wy, k, back)));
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

    pub fn draw(&mut self, app: &mut App, ui: &mut Ui, view: Rect, cinema: bool) {
        let l = look(if cinema { &app.set.cinema_lyrics } else { &app.set.side_lyrics }, cinema);
        let lines: Vec<Line> = app.lines().to_vec();
        if lines.is_empty() {
            self.key = 0;
            return;
        }
        let noted = lines.iter().filter(|l| !l.translation.is_empty()).count();
        let key = id((app.lyrics_number, app.lyrics_pick, lines.len(), view.w.to_bits(), l.main.size.to_bits(), l.gap.to_bits(), noted, ui.g.scale.to_bits(), ui.g.worn()));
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
        let sid = Ui::scroll_id(("lyrics", cinema, self.picture), false);
        let held = app.lyrics_scrolled.is_some() || !synced;
        if let Some(s) = ui.scrolls.get(&sid) {
            if (s.to - self.synced).abs() > 0.5 && self.placed {
                app.lyrics_scrolled = Some(Instant::now());
            }
        }
        // Let go of: the whole view glides back to the song as one, instead of jumping.
        if self.was_held && !held && self.placed {
            self.back = Some((self.off, now));
        }
        self.was_held = held;
        if self.back.is_some_and(|b| now - b.1 >= BACK) {
            self.back = None;
        }
        let max = (self.tall - view.h).max(0.0);
        let goal = |i: usize, me: &LyricView| (me.rows[i].y - view.h * l.anchor).clamp(0.0, max);
        if !held {
            if let Some(i) = at {
                let to = goal(i, self);
                if !self.placed {
                    self.off = to;
                    self.placed = true;
                } else if (self.focus != Some(i) || (to - self.off).abs() > 0.5) && self.back.is_some() {
                    // On the way back: it heads for the new line from where it's drawn now.
                    self.back = Some((self.drawn_off(now), now));
                    self.off = to;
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
        if self.jumps.iter().any(|j| now - j.1 < JUMP && j.0 != 0.0) || self.back.is_some() {
            ui.busy = true;
        }
        let drawn = self.drawn_off(now);

        let p = ui.p;
        let (lit, dim, back_dim) = inks(&p);
        let ink = |a: f32| if p.light { Color::hex(0xFF101014).alpha(a) } else { Color::rgb(1.0, 1.0, 1.0).alpha(a) };
        let focus = self.focus;
        for (i, line) in lines.iter().enumerate() {
            let row = &self.rows[i];
            let y = view.y + row.y - drawn + self.shift(i, now);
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
            let k = id(("line", cinema, self.picture, i));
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
                let time = if on { Some(((pos - start) as f32, (end - start) as f32)) } else { None };
                let (dx, dy, size) = (view.x + 2.0, y + row.h / 2.0, l.dot);
                if blur > 0.05 && !on {
                    // Blurred like the lines around them.
                    let area = rect(view.x - 10.0, y - 10.0, size * 6.0 + 20.0, row.h + 20.0);
                    ui.g.blurred(id((self.key, i, p.light, p.glass, "dots", lit.r.to_bits(), lit.g.to_bits(), lit.b.to_bits())), area, blur / 3.0, shown, |g| dots(g, dx, dy, size, None, dim, lit));
                } else {
                    dots(&mut ui.g, dx, dy, size, time, dim.fade(shown), lit.fade(shown));
                }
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

/// The colors of the lyrics: the sung line, the others, and second voices.
fn inks(p: &crate::look::Palette) -> (Color, Color, Color) {
    let lit = if p.glass { if p.light { Color::hex(0xF0101014) } else { Color::rgb(1.0, 1.0, 1.0) } } else { p.accent };
    let ink = |a: f32| if p.light { Color::hex(0xFF101014).alpha(a) } else { Color::rgb(1.0, 1.0, 1.0).alpha(a) };
    let (dim, back_dim) = if p.light { (ink(0.34), ink(0.25)) } else if p.glass { (ink(0.37), ink(0.27)) } else { (ink(0.36), ink(0.25)) };
    (lit, dim, back_dim)
}

/// Three dots with a soft light on them at `front` (0 to 3, in dots): the lit ones grow a little and take the lyrics'
/// color, and the others move aside to make room. Nothing rises.
fn dot_row(g: &mut Gfx, x: f32, y: f32, size: f32, front: f32, scale: f32, all: f32, dim: Color, lit: Color) {
    let gap = size * 0.64;
    let mut grown = [0.0f32; 3];
    let mut light = [0.0f32; 3];
    for i in 0..3 {
        let d = front - (i as f32 + 0.5);
        // A wide light: the dots next to the brightest one are lit too.
        let peak = (-d * d / (2.0 * 0.62 * 0.62)).exp();
        light[i] = peak.max(0.25 * smooth(front - i as f32));
        grown[i] = size * (1.0 + 0.26 * peak) * scale;
    }
    // They stay centred where they'd be at rest, so the one that grows pushes those on both sides away.
    let rest = (size * 3.0 + gap * 2.0) * scale;
    let wide = grown.iter().sum::<f32>() + gap * 2.0 * scale;
    let mut at = x + (rest - wide) / 2.0;
    for i in 0..3 {
        let c = dim.mix(lit, 0.82 * light[i]);
        g.circle(at + grown[i] / 2.0, y, grown[i] / 2.0, c.fade(all));
        at += grown[i] + gap * scale;
    }
}

/// A break: a soft light travels across three dots, and they shrink away just before the next line.
fn dots(g: &mut Gfx, x: f32, y: f32, size: f32, time: Option<(f32, f32)>, dim: Color, lit: Color) {
    let (mut all, mut scale, mut front) = (1.0, 1.0, -9.0);
    if let Some((gone, long)) = time {
        front = (gone / (long - 0.6).max(0.1)).clamp(0.0, 1.0) * 3.0;
        let out = smooth((long - gone) / 0.6);
        all = smooth(gone / 0.35).min(out);
        scale = 0.6 + 0.4 * out;
    }
    // At rest they're a little brighter than the other lines, as they always were.
    dot_row(g, x, y, size, front, scale, all, dim.mix(lit, 0.08), lit);
}

/// While the lyrics are looked for: the light goes across the dots again and again.
pub fn waiting(ui: &mut Ui, x: f32, y: f32, size: f32) {
    let (lit, dim, _) = inks(&ui.p);
    let front = ((ui.now * 0.85) % 1.0) as f32 * 4.6 - 0.8;
    dot_row(&mut ui.g, x, y, size, front, 1.0, 1.0, dim, lit);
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
    // They fade out at both ends.
    let above = (v.off / 40.0).clamp(0.0, 1.0);
    ui.g.push_fade(rect(r.x, r.y, r.w, r.h), false, 64.0 * above, 110.0);
    v.draw(app, ui, view, false);
    ui.g.pop_layer();
    // Under the pointer: nudging them, and where they come from. It stays while its list is open.
    let listed = app.menu.as_ref().is_some_and(|m| m.number == v.list);
    let shown = ui.glide(id("lyric tools"), if ui.inside(&r) || listed { 1.0 } else { 0.0 }, 240.0);
    if shown > 0.01 && !app.lyrics.is_empty() {
        let from = app.lyrics[app.lyrics_pick].from.clone();
        let timed = app.lyrics[app.lyrics_pick].kind < 2;
        let f = Font::new(12.5, 600);
        let fw = ui.g.measure(&from, &f, 0.0).0 + 36.0;
        let w = fw + 8.0 + if timed { 124.0 } else { 0.0 };
        let b = rect(r.x + (r.w - w) / 2.0, r.bottom() - 52.0, w, 38.0);
        ui.g.push_opacity(b.inset(-24.0), shown);
        ui.g.push_move(moved(0.0, 8.0 * (1.0 - shown)));
        ui.wall(b);
        // Made of what the panel is made of: glass over the lyrics' colors, or Halftone's flat gray.
        ui.g.shadow(b, 14.0, 18.0, 5.0, if p.light { 0.12 } else { 0.35 });
        if p.glass {
            ui.g.fill(b, 14.0, ui.tint.alpha(0.94));
            ui.g.fill(b, 14.0, p.chip);
        } else {
            ui.g.fill(b, 14.0, p.menu.mix(p.accent, 0.05));
        }
        ui.pane_edge(b, 14.0);
        let mut x = b.x + 4.0;
        if timed {
            shift_buttons(app, ui, x, b.y + 5.0, "side");
            x += 124.0;
            ui.g.fill(rect(x - 3.0, b.y + 9.0, 1.0, 20.0), 0.0, p.divider);
        }
        let s = rect(x, b.y + 5.0, fw, 28.0);
        let got = ui.press(id("lyrics from"), s);
        let lit = ui.glide(id("lyrics from"), if got.hover || listed { 1.0 } else { 0.0 }, 160.0);
        ui.g.fill(s, 10.0, p.hover.fade(lit));
        ui.g.text_mid(&from, rect(x + 9.0, s.y, fw, s.h), &f, p.text);
        // Its arrow turns up while the list is open.
        let turn = ui.glide(id("lyrics from turn"), if listed { 180.0 } else { 0.0 }, 260.0);
        let arrow = rect(s.right() - 22.0, s.y, 16.0, s.h);
        ui.g.push_move(turned(turn, arrow.mid().0, arrow.mid().1));
        ui.g.icon(&icons::DOWN, arrow, 9.0, p.subtle.mix(p.text, lit));
        ui.g.pop_move();
        if got.clicked {
            let items = sources(app);
            let n = items.len() as f32;
            app.show_menu((s.x - 60.0, b.y - 20.0 - n * 34.0), items);
            v.list = app.menu.as_ref().map_or(0, |m| m.number);
        }
        ui.g.pop_move();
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
    let room = (left - 24.0).max(200.0);
    // As big as the window lets it be.
    let (w, h) = (420.0, 686.0);
    let k = (body.h / h).min(room / w).min(1.75);
    let cx = all.mid().0 + (body.x + (left - 24.0) / 2.0 - all.mid().0) * aside;
    // (All of it together: the cover, the words and the controls.)
    let k = k * ui.glide(id("cinema cover size"), (app.set.cinema_cover as f32 / 100.0).clamp(0.5, 1.0), 260.0);
    song(app, ui, v, w, (cx - w * k / 2.0, body.y + (body.h - h * k) / 2.0), k);

    // New lyrics rise into view once they're there.
    // (Not before the song has moved over to the left.)
    let there = !app.lyrics_busy && !app.no_lyrics() && aside > 0.999;
    let shown = ui.glide(id("cinema words"), if there { 1.0 } else { 0.0 }, if there { 520.0 } else { 140.0 });
    if shown > 0.01 && there {
        let r = rect(body.x + left + 16.0, 0.0, body.w - left - 40.0, ui.h);
        if shown < 1.0 {
            ui.g.push_opacity(r, shown);
            ui.g.push_move(moved(0.0, 28.0 * (1.0 - shown)));
        }
        // They come up out of nothing at both ends, however far apart they are.
        // (With room on the left: a dot that grows and the blur of the other lines reach a little over the edge.)
        let around = rect(r.x - 36.0, r.y, r.w + 36.0, r.h);
        ui.g.push_fade(around, false, r.h * 0.24, r.h * 0.3);
        ui.clip(around);
        v.draw(app, ui, r, true);
        ui.unclip();
        ui.g.pop_layer();
        if shown < 1.0 {
            ui.g.pop_move();
            ui.g.pop_layer();
        }
    }

    // The buttons and the pointer fade away when the mouse rests for a moment, unless it's on them.
    // In the window's corners, as part of its edges.
    let (inset, y) = (4.0, 3.0);
    let (leave, buttons) = (rect(inset, y, 44.0, 34.0), rect(ui.w - inset - 158.0, y, 158.0, 34.0));
    let on = [leave, buttons, v.tab].iter().any(|b| b.has(ui.mouse.0, ui.mouse.1)) || app.cinema_look;
    let stays = app.set.cinema_bar_seconds.clamp(0.5, 60.0);
    let moved_lately = on || !app.cinema || ui.rest() < stays;
    if moved_lately && !on {
        ui.later((stays + 0.02 - ui.rest()).max(0.02));
    }
    if !moved_lately {
        ui.cursor = crate::ui::Cursor::Hidden;
    }
    let show = moved_lately || !app.set.cinema_bar_hides;
    let chrome = ui.glide(id("cinema chrome"), if show { 1.0 } else { 0.0 }, if show { 260.0 } else { 520.0 });
    v.chrome = chrome;
    if chrome > 0.002 {
        // They come out of the window's edge like the tab in the middle, and go back there.
        ui.g.push_move(moved(0.0, -(TAB + 26.0) * (1.0 - chrome)));
        for (i, b, right) in [(id("cinema left"), leave, false), (id("cinema right"), buttons, true)] {
            let over = app.cinema && !app.cinema_look && b.has(ui.mouse.0, ui.mouse.1);
            let lift = ui.glide(i, if over { 1.0 } else { 0.0 }, if over { 260.0 } else { 340.0 });
            let w = b.w + inset + 5.0 + 4.0 * lift;
            let r = rect(if right { ui.w - w } else { 0.0 }, 0.0, w, TAB + 3.0 * lift);
            let flare = 15.0 + 2.0 * lift;
            material(ui, &corner_edge(r, flare, 16.0 + 2.0 * lift, right), (0.0, r.bottom() + flare), lift, 0.0);
        }
        if ui.icon_button_in(id("leave cinema"), &icons::DOWN, leave.inset(3.0), 12.0, t("Leave cinema (Esc)"), p.subtle, 8.0) {
            app.cinema = false;
        }
        screens::window_buttons(app, ui, buttons.right() - 3.0, y + 3.0);
        let (icon, tip) = if app.full_screen { (&icons::LEAVE_FULL_SCREEN, "Exit full screen (Esc)") } else { (&icons::FULL_SCREEN, "Full screen (F11)") };
        if ui.icon_button_in(id("cinema full"), icon, rect(buttons.x + 3.0, y + 3.0, 38.0, 28.0), 12.0, t(tip), p.subtle, 8.0) {
            app.actions.push(WindowAction::FullScreen);
        }
        ui.g.pop_move();
    }
    if !app.cinema {
        app.cinema_look = false;
    }
}

/// How far cinema's tab is unfolded into its settings (0..1).
pub fn unfolded(app: &App, ui: &mut Ui) -> f32 {
    let on = app.cinema && app.cinema_look;
    ui.drift(id("cinema tab open"), if on { 1.0 } else { 0.0 }, if on { 460.0 } else { 340.0 })
}

/// A quarter of a soft corner (between a circle and a square), from `a` around `c` to `b`.
fn corner(out: &mut Vec<(f32, f32)>, a: (f32, f32), c: (f32, f32), b: (f32, f32)) {
    for i in 0..=14 {
        let t = i as f32 / 14.0;
        let u = 1.0 - t;
        // (A cubic whose handles reach most of the way to the corner.)
        const H: f32 = 0.62;
        let (p1, p2) = ((a.0 + (c.0 - a.0) * H, a.1 + (c.1 - a.1) * H), (b.0 + (c.0 - b.0) * H, b.1 + (c.1 - b.1) * H));
        let at = |a: f32, p: f32, q: f32, b: f32| u * u * u * a + 3.0 * u * u * t * p + 3.0 * u * t * t * q + t * t * t * b;
        out.push((at(a.0, p1.0, p2.0, b.0), at(a.1, p1.1, p2.1, b.1)));
    }
}

/// The outline of a tab in one of the window's upper corners: it flares into the upper edge and into the one at the side,
/// and the corner that's left is round.
pub fn corner_edge(r: Rect, flare: f32, round: f32, right: bool) -> Vec<(f32, f32)> {
    let round = round.min(r.h * 0.7).min(r.w / 2.0);
    // As if it were on the left; the other one is its mirror image.
    let mut out = vec![];
    corner(&mut out, (0.0, r.h + flare), (0.0, r.h), (flare, r.h));
    corner(&mut out, (r.w - round, r.h), (r.w, r.h), (r.w, r.h - round));
    let up = flare.min(r.h - round).max(0.0);
    corner(&mut out, (r.w, up), (r.w, 0.0), (r.w + up, 0.0));
    // (What's along the window's edges is out of sight.)
    out.extend([(r.w + up, -4.0), (-4.0, -4.0), (-4.0, r.h + flare)]);
    out.into_iter().map(|(x, y)| (if right { r.right() - x } else { r.x + x }, r.y + y)).collect()
}

/// The outline of a tab that grows out of the window's upper edge: it flares into the edge at both sides, and its lower
/// corners are round.
pub fn tab_edge(r: Rect, flare: f32, round: f32) -> Vec<(f32, f32)> {
    let round = round.min(r.h * 0.7).min(r.w / 2.0);
    let flare = flare.min(r.h - round).max(0.0);
    let mut out = vec![];
    let (x, y, x2, y2) = (r.x, r.y, r.right(), r.bottom());
    corner(&mut out, (x - flare, y), (x, y), (x, y + flare));
    corner(&mut out, (x, y2 - round), (x, y2), (x + round, y2));
    corner(&mut out, (x2 - round, y2), (x2, y2), (x2, y2 - round));
    corner(&mut out, (x2, y + flare), (x2, y), (x2 + flare, y));
    // (Its upper edge is out of sight.)
    out.push((x2 + flare, y - 4.0));
    out.push((x - flare, y - 4.0));
    out
}

const TAB: f32 = 40.0;

/// What cinema's tabs are made of in Halftone: the page's color, nearly black, so it belongs to what plays.
pub fn ground(p: &crate::look::Palette) -> Color {
    Color::hex(0xFF0B0B0D).mix(p.accent.alpha(1.0), 0.035).alpha(0.86)
}

/// A tab at the window's edge, which reaches from `top` to `bottom`: frosted glass, or Halftone's clean dark one. `lift` is
/// the pointer on it, `open` how far it's unfolded (then there's more on it to read, so the glass gets darker).
fn material(ui: &mut Ui, edge: &[(f32, f32)], (top, bottom): (f32, f32), lift: f32, open: f32) {
    let p = ui.p;
    let Some(o) = ui.g.outline(&[edge.to_vec()]) else { return };
    let w = Color::rgb(1.0, 1.0, 1.0);
    if p.glass {
        if open > 0.0 {
            let deep = Color::hex(0xFF101014).alpha(0.42 * open);
            ui.g.fill_outline(&o, top, bottom, &[(0.0, deep), (1.0, deep)]);
        }
        let a = 1.0 - 0.45 * open;
        ui.g.fill_outline(&o, top, bottom, &[(0.0, w.alpha((0.13 + 0.05 * lift) * a)), (1.0, w.alpha((0.24 + 0.07 * lift) * a))]);
        ui.g.edge_outline(&o, top, bottom, &[(0.0, w.alpha(0.0)), (0.3, w.alpha(0.14)), (1.0, w.alpha(0.42 + 0.12 * lift))]);
    } else {
        let deep = ground(&p).alpha(0.86 + 0.08 * open);
        ui.g.fill_outline(&o, top, bottom, &[(0.0, deep), (1.0, deep)]);
        ui.g.edge_outline(&o, top, bottom, &[(0.0, w.alpha(0.0)), (0.35, w.alpha(0.05)), (1.0, w.alpha(0.16 + 0.08 * lift))]);
    }
}

/// The tab in the middle of cinema's upper edge: where the lyrics come from, moving with the sound. Clicked, it unfolds
/// into cinema's settings, and what's behind it blurs.
pub fn tab(app: &mut App, ui: &mut Ui, v: &mut LyricView, there: f32) {
    let p = ui.p;
    let open = unfolded(app, ui);
    let chrome = v.chrome.max(open) * there;
    if chrome <= 0.002 {
        v.tab = Rect::default();
        return;
    }
    let all = rect(0.0, 0.0, ui.w, ui.h);
    if open > 0.0 {
        ui.g.frost(all, 0.0, open);
        ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.42 * open));
    }
    let some = !app.lyrics.is_empty() && !app.lyrics_busy;
    let words = if some {
        tf("Lyrics from {0}", &[&app.lyrics[app.lyrics_pick.min(app.lyrics.len() - 1)].from])
    } else {
        t(if app.lyrics_busy { "Looking for lyrics…" } else { "No lyrics" }).to_string()
    };
    let f = Font::new(13.0, 600);
    let ww = ui.g.measure(&words, &f, 0.0).0.min(ui.w * 0.4);
    let plain = ui.glide(id("cinema tab words"), 24.0 + 24.0 + 10.0 + ww + 8.0 + 14.0 + 22.0, 320.0);
    let k = id("cinema tab");
    let over = !app.cinema_look && v.tab.has(ui.mouse.0, ui.mouse.1);
    // It grows a little under the pointer, and gives in when it's pressed.
    let lift = ui.glide(k ^ 1, if over { 1.0 } else { 0.0 }, if over { 260.0 } else { 340.0 }) * (1.0 - open);
    let press = ui.glide(k ^ 2, if over && ui.is_down { 1.0 } else { 0.0 }, 140.0) * (1.0 - open);
    let sound = ui.glide(id("cinema sound"), if app.cinema_sound { 1.0 } else { 0.0 }, 260.0);
    let rows_h = LOOK_H * (1.0 - sound) + (crate::sound::tall(app, ui) + 8.0) * sound;
    let (big_w, big_h) = (404.0f32.min(ui.w - 40.0), (HEAD + rows_h).min(ui.h - 40.0));
    let small = (plain + 22.0 * lift - 6.0 * press, TAB + 7.0 * lift - 2.0 * press);
    let (w, h) = (small.0 + (big_w - small.0) * open, small.1 + (big_h - small.1) * open);
    // Hidden, it's all the way up, out of the window.
    let r = rect(ui.w / 2.0 - w / 2.0, -(h + 6.0) * (1.0 - chrome), w, h);
    if app.cinema_look {
        ui.wall(all);
        if ui.hit(k ^ 3, all).clicked {
            app.cinema_look = false;
        }
        ui.wall(r);
        ui.hit(k ^ 4, r);
    }
    let round = 17.0 + 3.0 * lift + 7.0 * open;
    let flare = 16.0 + 3.0 * lift + 8.0 * open;
    if open > 0.0 {
        ui.g.shadow(rect(r.x, r.y - 30.0, r.w, r.h + 30.0), round, 40.0, 14.0, 0.5 * open);
    }
    material(ui, &tab_edge(r, flare, round), (r.y, r.bottom()), lift, open);
    v.tab = rect(r.x - 6.0, 0.0, r.w + 12.0, r.bottom().max(0.0) + 4.0);
    ui.clip(rect(r.x, 0.0, r.w, r.bottom().max(0.0)));
    let face = (1.0 - open * 2.4).clamp(0.0, 1.0);
    if face > 0.0 {
        if !app.cinema_look && ui.press(k, r).clicked {
            app.cinema_look = true;
        }
        let c = p.subtle.mix(p.text, 0.5 + 0.5 * lift).fade(face);
        let line = rect(r.x, r.y, r.w, small.1);
        let x = line.mid().0 - (24.0 + 10.0 + ww + 8.0 + 14.0) / 2.0;
        crate::waves::listen(app, ui);
        let mark = rect(x, line.y, 24.0, line.h);
        let lit = p.accent.fade(face);
        if app.set.playing_mark == "bars" { crate::waves::bars(&app.pulse, ui, mark, lit, 15.0) } else { crate::waves::wave(&app.pulse, ui, mark, lit, 24.0, 15.0) }
        ui.g.text_mid(&words, rect(x + 34.0, line.y, ww + 2.0, line.h), &f, c);
        ui.g.icon(&icons::DOWN, rect(x + 34.0 + ww + 8.0, line.y + 1.0 + 2.0 * lift, 14.0, line.h), 9.5, c);
    }
    let inside = ((open - 0.42) / 0.58).clamp(0.0, 1.0);
    if inside > 0.0 {
        let was = std::mem::replace(&mut ui.off, !app.cinema_look);
        ui.g.push_opacity(r.inset(-20.0), inside);
        ui.g.push_move(moved(0.0, -14.0 * (1.0 - inside)));
        look_panel(app, ui, rect(ui.w / 2.0 - big_w / 2.0, r.y, big_w, r.h), sound);
        ui.g.pop_move();
        ui.g.pop_layer();
        ui.off = was;
    }
    ui.unclip();
}

/// How high the head of cinema's settings is, and what's in them about lyrics and the tab itself.
const HEAD: f32 = 66.0;
const LOOK_H: f32 = 65.0 * 5.0 + 49.0 * 3.0 + 41.0 + 49.0 + 65.0 + 14.0;

/// Cinema's settings: how the lyrics look, where they come from, the tab itself, and speed and effects.
fn look_panel(app: &mut App, ui: &mut Ui, r: Rect, sound: f32) {
    let p = ui.p;
    let (x, w) = (r.x + 24.0, r.w - 48.0);
    let (f, bold) = (Font::new(13.0, 500), Font::new(13.0, 700));
    let mut l = app.set.cinema_lyrics.clone();
    let now = if app.cinema_sound { "sound" } else { "lyrics" };
    if let Some(to) = crate::sound::picks(ui, id("cinema tabs"), rect(x, r.y + 18.0, w - 42.0, 36.0), 2, now, &[("lyrics", "Appearance"), ("sound", "Speed and effects")]) {
        app.cinema_sound = to == "sound";
    }
    let mut hit = ui.icon_button_in(id("cinema reset"), &icons::UNDO, rect(x + w - 32.0, r.y + 20.0, 32.0, 32.0), 13.0, t("Reset"), p.subtle, 9.0);
    if hit && app.cinema_sound {
        crate::sound::set_style(&mut app.set, "normal");
        app.apply_sound();
        hit = false;
    } else if hit {
        l = Default::default();
        (app.set.cinema_bar_hides, app.set.cinema_bar_seconds, app.set.cinema_cover) = (true, 2.5, 75.0);
        (app.set.cinema_video, app.set.cinema_video_blur) = (true, 15.0);
    }
    let view = rect(r.x, r.y + HEAD - 6.0, r.w, (r.h - HEAD + 6.0 - 8.0).max(0.0));
    if view.h < 8.0 {
        return;
    }
    ui.clip(view);
    if app.cinema_sound {
        let (sid, all) = (Ui::scroll_id("cinema sound", false), crate::sound::tall(app, ui));
        ui.g.push_opacity(view, sound);
        let off = ui.scroll(sid, view, all);
        ui.fade(sid, view);
        crate::sound::rows(app, ui, "cinema", x, view.y + 4.0 - off, w);
        ui.unfade();
        ui.scrollbar(sid, view);
        ui.g.pop_layer();
        ui.unclip();
        return;
    }
    ui.g.push_opacity(view, 1.0 - sound);
    let sid = Ui::scroll_id("cinema look", false);
    let off = ui.scroll(sid, view, LOOK_H);
    ui.fade(sid, view);
    let mut y = view.y - off;
    let line = |ui: &mut Ui, y: f32| ui.g.fill(rect(x, y, w, 1.0), 0.0, p.divider);
    let mut slide = |ui: &mut Ui, name: &str, value: &mut f64, (from, to, step): (f64, f64, f64), said: String, y: f32| -> bool {
        ui.g.text(t(name), rect(x, y + 12.0, w - 70.0, 18.0), &f, p.text);
        ui.g.text(&said, rect(x + w - 70.0, y + 12.0, 70.0, 18.0), &bold.right(), p.text);
        let (moved, done) = ui.slider(id(("cinema", name)), rect(x, y + 34.0, w, 18.0), ((*value - from) / (to - from)) as f32);
        let mut hit = done;
        if let Some(m) = moved {
            let new: f64 = ((from + m as f64 * (to - from)) / step).round() * step;
            hit |= new != *value;
            *value = new;
        }
        hit
    };
    let mut cover = app.set.cinema_cover;
    let said = format!("{cover:.0}%");
    if slide(ui, "Cover and controls", &mut cover, (50.0, 100.0, 5.0), said, y) {
        app.set.cinema_cover = cover;
        app.save_settings();
    }
    line(ui, y + 64.0);
    y += 65.0;
    // The song's video, if it has one.
    ui.g.text_mid(t("The song's video behind it"), rect(x, y + 12.0, w - 60.0, 24.0), &f, p.text);
    if ui.toggle(id("cinema video"), x + w - 40.0, y + 12.0, app.set.cinema_video) {
        app.set.cinema_video = !app.set.cinema_video;
        app.save_settings();
    }
    line(ui, y + 48.0);
    y += 49.0;
    let on = ui.glide(id("cinema video on"), if app.set.cinema_video { 1.0 } else { 0.38 }, 220.0);
    ui.g.push_opacity(rect(r.x, y, r.w, 64.0), on);
    let was = std::mem::replace(&mut ui.off, !app.set.cinema_video || !app.cinema_look);
    let mut soft = app.set.cinema_video_blur;
    let said = if soft == 0.0 { t("Off").to_string() } else { format!("{soft:.0}%") };
    if slide(ui, "Video blur", &mut soft, (0.0, 100.0, 5.0), said, y) {
        app.set.cinema_video_blur = soft;
        app.save_settings();
    }
    ui.off = was;
    ui.g.pop_layer();
    line(ui, y + 64.0);
    y += 65.0;
    for (name, value, from, to, step) in [("Distance between lines", &mut l.gap, 20.0, 300.0, 5.0), ("Text size", &mut l.size, 60.0, 160.0, 1.0), ("Blur strength", &mut l.blur, 0.0, 200.0, 5.0)] {
        let said = format!("{value:.0}%");
        hit |= slide(ui, name, value, (from, to, step), said, y);
        line(ui, y + 64.0);
        y += 65.0;
    }
    ui.g.text_mid(t("Translate"), rect(x, y + 12.0, 200.0, 24.0), &f, p.text);
    if ui.toggle(id("cinema translate"), x + w - 40.0, y + 12.0, app.set.translate_lyrics) {
        app.set.translate_lyrics = !app.set.translate_lyrics;
        app.save_settings();
        app.translate();
    }
    line(ui, y + 48.0);
    y += 49.0;
    // This song's.
    let some = !app.lyrics.is_empty();
    let o = if some { 1.0 } else { 0.4 };
    ui.g.text_mid(t("Lyrics from"), rect(x, y + 10.0, 180.0, 28.0), &f, p.text.fade(o));
    if some {
        let from = app.lyrics[app.lyrics_pick.min(app.lyrics.len() - 1)].from.clone();
        let fw = ui.g.measure(&from, &bold, 0.0).0 + 36.0;
        let s = rect(x + w + 8.0 - fw, y + 10.0, fw, 28.0);
        let got = ui.press(id("cinema from"), s);
        ui.light(id("cinema from"), s, 9.0, got.hover);
        ui.g.text_mid(&from, rect(s.x + 9.0, s.y, fw, s.h), &bold, p.text);
        ui.g.icon(&icons::DOWN, rect(s.right() - 22.0, s.y, 16.0, s.h), 9.0, p.subtle);
        if got.clicked {
            let items = sources(app);
            app.show_menu((s.x, s.bottom() + 4.0), items);
        }
    }
    ui.g.text_mid(t("Timing of this song"), rect(x, y + 45.0, 180.0, 28.0), &f, p.text.fade(o));
    let was = std::mem::replace(&mut ui.off, !some || !app.cinema_look);
    shift_buttons(app, ui, x + w + 6.0 - 116.0, y + 45.0, "cinema panel");
    ui.off = was;
    line(ui, y + 89.0);
    y += 90.0;
    // The tab itself.
    ui.g.text_mid(t("Hide this bar when the mouse rests"), rect(x, y + 12.0, w - 60.0, 24.0), &f, p.text);
    if ui.toggle(id("cinema bar hides"), x + w - 40.0, y + 12.0, app.set.cinema_bar_hides) {
        app.set.cinema_bar_hides = !app.set.cinema_bar_hides;
        app.save_settings();
    }
    line(ui, y + 48.0);
    y += 49.0;
    let on = ui.glide(id("cinema bar time"), if app.set.cinema_bar_hides { 1.0 } else { 0.38 }, 220.0);
    ui.g.push_opacity(rect(r.x, y, r.w, 64.0), on);
    let was = std::mem::replace(&mut ui.off, !app.set.cinema_bar_hides || !app.cinema_look);
    let mut seconds = app.set.cinema_bar_seconds;
    let said = tf("{0} s", &[&format!("{seconds:.1}")]);
    if slide(ui, "It stays for", &mut seconds, (1.0, 15.0, 0.5), said, y) {
        app.set.cinema_bar_seconds = seconds;
        app.save_settings();
    }
    ui.off = was;
    ui.g.pop_layer();
    ui.unfade();
    ui.scrollbar(sid, view);
    if hit {
        app.set.cinema_lyrics = l;
        app.save_settings();
    }
    ui.g.pop_layer();
    ui.unclip();
}

/// The song: its cover, words and controls. They're laid out 420 wide; `o` and `k` are where that is and how big.
fn song(app: &mut App, ui: &mut Ui, v: &mut LyricView, w: f32, o: (f32, f32), k: f32) {
    let p = ui.p;
    let Some(s) = app.current.clone() else { return };
    let at = |x: f32, y: f32| (o.0 + x * k, o.1 + y * k);
    let c = rect(o.0, o.1, w * k, w * k);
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
    // Paused, the cover steps back; when the music goes on it comes forward again.
    let plays = app.playing() || app.resolving && !app.hold;
    let near = ui.drift(id("cinema near"), if plays { 1.0 } else { 0.0 }, 620.0);
    ui.g.push_move(scaled(0.84 + 0.16 * near, c.mid().0, c.mid().1));
    let shown = v.cover.clone().unwrap_or_else(|| s.clone());
    let there = if v.cover_old.is_some() { 1.0 } else { screens::cover_there(app, ui, crate::links::cover(&shown).as_deref(), c) };
    ui.g.shadow(c, 18.0 * k, 60.0, 14.0, (0.35 + 0.2 * near) * there);
    screens::song_cover(app, ui, &shown, c, 18.0 * k);
    let old = ui.glide(id("cinema cover"), 0.0, 460.0);
    if old <= 0.002 {
        v.cover_old = None;
    } else if let Some(o) = v.cover_old.clone() {
        ui.g.push_opacity(c, old);
        screens::song_cover(app, ui, &o, c, 18.0 * k);
        ui.g.pop_layer();
    }
    ui.g.pop_move();
    // Its words slide in.
    let key = (id(("cinema song", s.key())) % 9973) as f32;
    if ui.glide(id("cinema song is"), key, 1.0) != key {
        ui.launch(id("cinema title"), 1.0, 0.0, 420.0);
    }
    let new = ui.glide(id("cinema title"), 0.0, 420.0);
    ui.g.push_move(moved(16.0 * new, 0.0));
    let ink = p.text.fade(1.0 - 0.8 * new);
    let (mark, ai) = ui.marks(&s);
    let (tx, ty) = at(0.0, w + 22.0);
    let room = (w - 60.0) * k;
    let used = ui.g.text(&s.title, rect(tx, ty, room - if mark > 0.0 { mark + 7.0 } else { 0.0 }, 36.0 * k), &Font::heading(26.0 * k).of(Text::Songs), ink).0;
    if mark > 0.0 {
        ui.draw_marks(&s, ai, tx + used + 9.0, ty + 17.0 * k - 4.0);
    }
    ui.hit(id("cinema words"), rect(tx, ty, room, 34.0 * k)); // (so they travel under the pointer, if they're long)
    crate::artists::line(app, ui, "cinema", &s, rect(tx, ty + 36.0 * k, room, 27.0 * k), 16.5 * k, 1.0 - 0.8 * new);
    ui.g.pop_move();
    let (hx, hy) = at(w - 46.0, w + 30.0);
    let liked = app.is_liked(&s);
    if screens::big_heart(ui, id("cinema heart"), rect(hx, hy, 46.0 * k, 42.0 * k), k, liked) {
        app.toggle_like(&s);
    }
    let (lx, ly) = at(0.0, w + 106.0);
    let shown = screens::seek_line(app, ui, rect(lx, ly, w * k, 16.0), "cinema");
    let f = Font::new(12.0 * k.clamp(0.9, 1.3), 600);
    ui.g.text(&crate::model::clock(shown), rect(lx, ly + 19.0, 80.0, 20.0), &f, p.subtle);
    ui.g.text(&crate::model::clock(app.length), rect(lx + w * k - 80.0, ly + 19.0, 80.0, 20.0), &f.right(), p.subtle);
    let (px, py) = at(w / 2.0, w + 190.0);
    crate::bar::transport(app, ui, (px, py.max(ly + 70.0)), &crate::bar::Keys::usual(if k > 0.7 { 1.5 * k.max(0.8) } else { 1.0 }), "cinema");
    let (_, vy) = at(0.0, w + 250.0);
    let long = 170.0 * k.max(0.8);
    screens::volume(app, ui, px - (long + 32.0) / 2.0 - 6.0, vy.max(ly + 122.0), long, 1.0, "cinema");
}

/// For the settings: what the lyrics say about themselves.
pub fn about(app: &App) -> String {
    match app.lyrics.get(app.lyrics_pick) {
        Some(l) => tf("From {0}", &[&l.from]),
        None => t("Nothing is playing").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Word;

    /// A word and its size: how wide it looks without its space, and the space after it.
    fn word(text: &str, bare: f32, space: f32) -> (Word, (f32, f32)) {
        (Word { text: text.into(), ..Default::default() }, (bare + space, bare))
    }

    fn laid(list: Vec<(Word, (f32, f32))>, w: f32, centered: bool) -> (Vec<(f32, f32)>, f32) {
        let (words, sizes): (Vec<_>, Vec<_>) = list.into_iter().unzip();
        place(&words, &sizes, w, centered, 10.0)
    }

    #[test]
    fn which_way_letters_run() {
        assert_eq!(way('a'), Some(false));
        assert_eq!(way('ح'), Some(true));
        assert_eq!(way('5'), None);
        assert_eq!(way('\u{202E}'), Some(true));
        assert!(!runs_right("hello"));
        assert!(runs_right("مرحبا"));
        assert!(!runs_right("2024"));
    }

    #[test]
    fn left_to_right_stays_as_it_was() {
        let (at, high) = laid(vec![word("one ", 10.0, 5.0), word("two ", 10.0, 5.0), word("three", 10.0, 0.0)], 1000.0, false);
        assert_eq!(at, [(0.0, 0.0), (15.0, 0.0), (30.0, 0.0)]);
        assert_eq!(high, 10.0);
        // In the middle, and nothing at all.
        let (at, _) = laid(vec![word("one ", 10.0, 5.0), word("two", 10.0, 0.0)], 105.0, true);
        assert_eq!(at, [(40.0, 0.0), (55.0, 0.0)]);
        assert_eq!(laid(vec![], 100.0, false), (vec![], 10.0));
        // Syllables without a space stay together, and a word that begins a row does.
        let (at, high) = laid(vec![word("hel", 10.0, 0.0), word("lo ", 10.0, 5.0), word("you", 10.0, 0.0)], 1000.0, false);
        assert_eq!((at, high), (vec![(0.0, 0.0), (10.0, 0.0), (25.0, 0.0)], 10.0));
        let (mut next, size) = word("next ", 10.0, 5.0);
        next.row = true;
        let (at, high) = laid(vec![word("one ", 10.0, 5.0), (next, size), word("three", 10.0, 0.0)], 1000.0, false);
        assert_eq!((at, high), (vec![(0.0, 0.0), (0.0, 10.0), (15.0, 10.0)], 20.0));
    }

    #[test]
    fn arabic_reads_from_the_right() {
        // As read: الحنون والقلب روحي. Seen: the first word stands at the right, the row ends at the edge.
        let list = vec![word("الحنون ", 20.0, 5.0), word("والقلب ", 30.0, 5.0), word("روحي", 10.0, 0.0)];
        let (at, high) = laid(list.clone(), 100.0, false);
        assert_eq!(at, [(80.0, 0.0), (45.0, 0.0), (30.0, 0.0)]);
        assert_eq!(high, 10.0);
        assert!(at[0].0 > at[2].0);
        // In the middle, the row is still read the same way.
        let (at, _) = laid(list, 100.0, true);
        assert_eq!(at, [(65.0, 0.0), (30.0, 0.0), (15.0, 0.0)]);
    }

    #[test]
    fn arabic_wraps_from_the_right() {
        // Two to a row: the row that starts the line is on top, and each row begins at the right.
        let (at, high) = laid(vec![word("واحد ", 20.0, 5.0), word("اثنان ", 20.0, 5.0), word("ثلاثة ", 20.0, 5.0), word("أربعة", 20.0, 0.0)], 50.0, false);
        assert_eq!(at, [(30.0, 0.0), (5.0, 0.0), (30.0, 10.0), (5.0, 10.0)]);
        assert_eq!(high, 20.0);
    }

    #[test]
    fn words_of_the_other_way_keep_their_order() {
        // English inside Arabic: as read, قلت hello world اليوم; seen, اليوم then hello world in their order, then قلت.
        let (at, _) = laid(vec![word("قلت ", 20.0, 5.0), word("hello ", 10.0, 5.0), word("world ", 10.0, 5.0), word("اليوم", 20.0, 0.0)], 75.0, false);
        assert_eq!(at, [(55.0, 0.0), (25.0, 0.0), (40.0, 0.0), (0.0, 0.0)]);
        assert!(at[1].0 < at[2].0);
        // Arabic inside English: as read, say مرحبا بالعالم now; the Arabic pair stands backwards between them.
        let (at, _) = laid(vec![word("say ", 10.0, 5.0), word("مرحبا ", 20.0, 5.0), word("بالعالم ", 20.0, 5.0), word("now", 10.0, 0.0)], 1000.0, false);
        assert_eq!(at, [(0.0, 0.0), (40.0, 0.0), (15.0, 0.0), (65.0, 0.0)]);
        // A number has no way of its own and takes the line's. A line of numbers alone runs left to right.
        let (at, _) = laid(vec![word("أغنية ", 20.0, 5.0), word("2024 ", 20.0, 5.0), word("حلوة", 20.0, 0.0)], 70.0, false);
        assert_eq!(at, [(50.0, 0.0), (25.0, 0.0), (0.0, 0.0)]);
        let (at, _) = laid(vec![word("2024 ", 20.0, 5.0), word("2025", 20.0, 0.0)], 1000.0, false);
        assert_eq!(at, [(0.0, 0.0), (25.0, 0.0)]);
    }
}
