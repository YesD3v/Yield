// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What the miniplayer shows, in two parts. The player: a wide one has the cover on the left, a tall or square one has
//! it on top, and the buttons and times come in when there's room; or just the song, small. Under it, the lyrics, on a
//! background of their own. Everything that's set glides from what it was to what it is. (Its window is in win.rs.)

use crate::app::{App, Overlay, WindowAction};
use crate::gfx::*;
use crate::icons;
use crate::lang::t;
use crate::look::{self, palette};
use crate::screens;
use crate::ui::{Ui, id};

/// Between the player and lyrics that float under it.
const GAP: f32 = 8.0;
const ROUND: f32 = 16.0;

#[derive(Default)]
pub struct Mini {
    pub back: Option<(String, Image)>,
    /// The pointer is on it.
    pub over: bool,
    /// The pointer is over it, and clicks go through: it steps back and shows the key that makes it stay.
    pub ghost: bool,
    /// What's said in the middle of the cover, and until when.
    pub note: Option<(String, f64)>,
    pub cover: Rect,
    /// How much of the window's height is the lyrics', and how much they'd like.
    pub room: f32,
    pub want: f32,
    /// The last song had timed lyrics: their place is kept while the next one's are looked for.
    had: bool,
    /// Where each line of the lyrics starts, for which lyrics at which size.
    rows: (u64, Vec<f32>),
    /// Where the words of each line are, if they're timed.
    words: Vec<Vec<(f32, f32)>>,
}

/// How large the player can be, without its lyrics.
pub const MOST: (f64, f64) = (1000.0, 1000.0);

pub fn least(small: bool) -> (f64, f64) {
    if small { (200.0, 52.0) } else { (220.0, 96.0) }
}

/// What a right click offers: a number for each, 0 for a line in between.
pub fn menu(app: &App) -> Vec<(u32, &'static str)> {
    let liked = app.current.as_ref().is_some_and(|s| app.is_liked(s));
    vec![
        (1, t("Open full player")),
        (0, ""),
        (2, if app.playing() { t("Pause") } else { t("Play") }),
        (3, t("Next")),
        (4, t("Previous")),
        (5, t(if liked { "Remove from Liked Songs" } else { "Add to Liked Songs" })),
        (0, ""),
        (7, t(if app.set.mini_on_top { "Don't stay on top" } else { "Stay on top" })),
        (8, t(if app.set.mini_lyrics { "Hide lyrics" } else { "Show lyrics" })),
        (9, t(if app.set.mini_clicks == "never" { "Let clicks pass through" } else { "Stop letting clicks through" })),
        (10, t("Miniplayer settings")),
        (0, ""),
        (6, t("Close miniplayer (music keeps playing)")),
    ]
}

pub fn picked(app: &mut App, n: u32) {
    match (n, app.current.clone()) {
        (1, _) => (app.mini, _) = (false, app.actions.push(WindowAction::Show)),
        (2, _) => app.toggle_play(),
        (3, _) => app.skip(true),
        (4, _) => app.previous(),
        (5, Some(s)) => app.toggle_like(&s),
        (6, _) => app.mini = false,
        (7, _) => app.set.mini_on_top = !app.set.mini_on_top,
        (8, _) => app.set.mini_lyrics = !app.set.mini_lyrics,
        (9, _) => app.set.mini_clicks = if app.set.mini_clicks == "never" { "always".into() } else { "never".into() },
        (10, _) => {
            app.overlay = Overlay::Settings;
            app.settings_page = "mini".into();
            app.actions.push(WindowAction::Show);
        }
        _ => {}
    }
    if n >= 7 {
        app.save_settings();
        app.mini_changed = true;
    }
}

fn white(a: f32) -> Color {
    Color::rgb(1.0, 1.0, 1.0).alpha(a)
}

fn black(a: f32) -> Color {
    Color::rgb(0.0, 0.0, 0.0).alpha(a)
}

fn mix(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

/// Words that can be read on anything: without a background under them they get a soft shadow.
fn words(ui: &mut Ui, text: &str, r: Rect, f: &Font, c: Color, shade: f32) -> f32 {
    if shade > 0.01 {
        under(ui, text, r, f, shade * c.a);
    }
    ui.g.text(text, r, f, c).0
}

/// The soft shadow of words.
fn under(ui: &mut Ui, text: &str, r: Rect, f: &Font, dark: f32) {
    for (dx, dy, a) in [(0.0, 1.3, 0.30), (0.0, -0.9, 0.12), (1.1, 0.2, 0.16), (-1.1, 0.2, 0.16), (0.9, 1.1, 0.16), (-0.9, 1.1, 0.16)] {
        ui.g.text(text, r.shift(dx, dy), f, black(a * dark));
    }
}

pub fn draw(app: &mut App, ui: &mut Ui, m: &mut Mini) {
    ui.g.wear(&app.dress());
    let (w, h) = (ui.w, ui.h);
    let all = rect(0.0, 0.0, w, h);
    let halftone = app.set.halftone();
    let accent = app.accent(false);
    ui.p = palette(halftone, false, accent);
    ui.dark = ui.p;
    if m.over {
        ui.g.live.push(all); // long words travel while the pointer is anywhere on it
    }

    // What's set, on its way there.
    let set = app.set.clone();
    if !app.lyrics_busy {
        m.had = app.lines().iter().any(|l| l.time.is_some());
    }
    let has_back = set.mini_back != "none";
    let on = |b: bool| if b { 1.0 } else { 0.0 };
    let sung = ui.drift(id("mini words"), on(set.mini_lyrics && m.had && app.current.is_some()), 420.0);
    let size = ui.glide(id("mini size"), set.mini_lyric_size.clamp(11.0, 40.0) as f32, 320.0);
    let count = ui.glide(id("mini lines"), set.mini_lyric_lines.clamp(1, 9) as f32, 320.0);
    // Attached needs something to hang on: without a background over them, the lyrics float.
    let joined = ui.drift(id("mini joined"), on(set.mini_lyric_bleed || set.mini_lyric_shape == "attached" && has_back), 380.0);
    let down = ui.drift(id("mini down"), on(set.mini_lyric_bleed && has_back), 380.0);
    let up = ui.drift(id("mini up"), on(set.mini_lyric_bleed && !has_back), 380.0);
    let fill = ui.glide(id("mini fill"), if has_back { (set.mini_fill as f32 / 100.0).clamp(0.0, 1.0) } else { 0.0 }, 360.0);
    let own = if set.mini_lyric_back == "none" { 0.0 } else { (set.mini_lyric_fill as f32 / 100.0).clamp(0.0, 1.0) };
    let own = ui.glide(id("mini lyric fill"), own, 360.0);
    m.want = sung * (count * size * 1.42 + 26.0 + GAP * (1.0 - joined));
    ui.busy |= (m.want - m.room).abs() > 0.4;
    let player = rect(0.0, 0.0, w, (h - m.room).max(1.0));
    let gap = (GAP * (1.0 - joined)).min(m.room);
    let lyric = rect(0.0, player.bottom() + gap, w, (m.room - gap).max(0.0));

    let solid = ui.glide(id("mini solid"), if m.ghost { 0.3 } else if m.over { 1.0 } else { (set.mini_opacity as f32 / 100.0).clamp(0.2, 1.0) }, 260.0);
    if solid < 0.996 {
        ui.g.push_opacity(all, solid);
    }

    // Its colors are the cover's.
    let (mut a, mut b) = app.mood().map_or((Color::hex(0xFF26262C), Color::hex(0xFF141418)), |m| (m.a, m.b));
    if halftone {
        (a, b) = (accent.mix(black(1.0), 0.78), Color::hex(0xFF070807));
    }
    let glow = ui.glide(id("mini plain"), on(set.mini_back != "plain"), 360.0);
    let dull = Color::hex(0xFF121215);
    let (a, b) = (dull.mix(a, glow), dull.mix(b, glow));

    // The lyrics' background is under the player's: attached, its top corners are behind it.
    let shade = own * sung * (1.0 - down);
    if shade > 0.004 && lyric.h > 1.0 {
        let top = mix(lyric.y - ROUND * joined * (1.0 - up), 0.0, up);
        let r = rect(0.0, top, w, lyric.bottom() - top);
        let (tone, deep) = match set.mini_lyric_back.as_str() {
            "black" => (0.0, 1.0),
            "colors" => (1.0, 0.0),
            _ => (0.45, 0.0),
        };
        let tone = ui.glide(id("mini lyric tone"), tone, 360.0);
        let deep = ui.glide(id("mini lyric deep"), deep, 360.0);
        let under = |c: Color| Color::hex(0xFF0B0B0D).mix(c, tone).mix(black(1.0), deep);
        ui.g.fill_fade(r, ROUND, (0.0, r.y), (0.0, r.bottom()), &[(0.0, under(a.mix(b, 0.5)).alpha(shade)), (1.0, under(b).alpha(shade))]);
        ui.g.edge(r.inset(0.5), ROUND, 1.0, white(0.08 * shade));
    }
    if fill > 0.004 {
        let r = rect(0.0, 0.0, w, mix(player.h, h, down));
        ui.g.push_round(r, ROUND, fill);
        ui.g.fill_fade(r, 0.0, (0.0, 0.0), (w, r.h), &[(0.0, a), (1.0, b)]);
        let blurred = ui.glide(id("mini blurred"), on(set.mini_back == "cover"), 360.0);
        if blurred > 0.0 {
            let url = if app.mood().is_some() { app.mood_shown.clone() } else { app.backdrop_url().unwrap_or_default() };
            if m.back.as_ref().is_none_or(|b| b.0 != url) {
                m.back = app.mood().and_then(|x| ui.g.upload(&x.blur)).map(|i| (url, i));
            }
            if let Some((_, i)) = &m.back {
                let side = w.max(r.h) + 40.0;
                ui.g.image_smooth(i, rect(-20.0, -20.0, side, side), 0.85 * blurred);
                ui.g.fill(r, 0.0, black(0.45 * blurred));
            }
        }
        ui.g.fill_fade(r, 0.0, (0.0, 0.0), (0.0, r.h), &[(0.0, black(0.0)), (0.3, black(0.0)), (1.0, black(0.5))]);
        ui.g.pop_layer();
        ui.g.edge(r.inset(0.5), ROUND, 1.0, white(0.10 * fill));
    }
    let bare = (1.0 - fill.max(own * up)).clamp(0.0, 1.0);

    // Everything, or just the song: one goes before the other comes.
    let small = ui.drift(id("mini small"), on(set.mini_style == "small"), 420.0);
    let part = (2.0 * small - 1.0).abs();
    if part < 0.996 {
        ui.g.push_opacity(all, part);
    }
    if small < 0.5 { full(app, ui, m, player, bare) } else { song(app, ui, m, player, bare) }
    if part < 0.996 {
        ui.g.pop_layer();
    }
    if lyric.h > 6.0 && sung > 0.01 {
        // On nothing, or on something you can see through, the lines keep a shadow.
        sing(app, ui, m, lyric, size, sung, (1.0 - (own * (1.0 - down)).max(fill * down)).clamp(0.0, 1.0));
    }
    if solid < 0.996 {
        ui.g.pop_layer();
    }

    let k = ui.glide(id("mini key"), on(m.ghost), 240.0);
    if k > 0.01 {
        ctrl(ui, player, k);
    }
    if let Some((words, until)) = m.note.clone() {
        let o = ui.glide(id("mini note"), if ui.now < until { 1.0 } else { 0.0 }, 220.0);
        if o > 0.0 {
            let f = Font::new(12.5, 600);
            let n = ui.g.measure(&words, &f, 0.0).0 + 24.0;
            let c = if m.cover.w >= n { m.cover } else { player };
            let b = c.center(n, 30.0);
            ui.g.fill(b, 14.0, black(0.78 * o));
            ui.g.text_mid(&words, b, &f.center(), white(o));
            ui.busy = true;
        } else if ui.now > until + 0.5 {
            m.note = None;
        }
    }
    app.images.tidy();
    if let Some(s) = app.images.wait() {
        ui.later(s);
    }
}

/// A key to press, in the round: it goes down now and then, to say what to do.
fn ctrl(ui: &mut Ui, r: Rect, k: f32) {
    let (kw, kh) = (74.0f32.min(r.w - 12.0), 58.0f32.min(r.h - 8.0));
    let b = r.center(kw, kh);
    let beat = (ui.now * 0.75 % 1.0) as f32;
    // Down fast, up softly.
    let push = if beat < 0.55 { 0.0 } else if beat < 0.68 { ((beat - 0.55) / 0.13).powi(2) } else { (1.0 - (beat - 0.68) / 0.32).powi(2) };
    let deep = 7.0;
    ui.g.push_move(scaled(0.86 + 0.14 * k, b.mid().0, b.mid().1));
    ui.g.shadow(b, 14.0, 20.0, 6.0, 0.55 * k);
    // Its side, and the top that moves on it.
    ui.g.fill_fade(b, 14.0, (0.0, b.y), (0.0, b.bottom()), &[(0.0, Color::hex(0xFF3A3A40).fade(k)), (0.75, Color::hex(0xFF1D1D21).fade(k)), (1.0, Color::hex(0xFF0E0E10).fade(k))]);
    ui.g.edge(b.inset(0.5), 14.0, 1.0, black(0.6 * k));
    let top = rect(b.x + 3.0, b.y + 2.0 + (deep - 2.0) * push, b.w - 6.0, b.h - deep - 4.0);
    ui.g.fill_fade(top, 12.0, (0.0, top.y), (0.0, top.bottom()), &[(0.0, Color::hex(0xFF6E6E78).fade(k)), (0.5, Color::hex(0xFF4A4A52).fade(k)), (1.0, Color::hex(0xFF3A3A41).fade(k))]);
    let face = top.inset(4.0);
    ui.g.fill_fade(face, 9.0, (0.0, face.y), (0.0, face.bottom()), &[(0.0, Color::hex(0xFF3E3E45).fade(k)), (1.0, Color::hex(0xFF5B5B64).fade(k))]);
    ui.g.edge_fade(top.inset(0.5), 12.0, &[(0.0, white(0.55 * k)), (0.35, white(0.10 * k)), (1.0, white(0.04 * k))]);
    ui.g.text_mid("Ctrl", face, &Font::new(15.0, 700).center(), white((0.92 + 0.08 * push) * k));
    ui.g.pop_move();
    ui.busy = true;
}

/// The lines around the one being sung, moving up as the song goes on.
fn sing(app: &mut App, ui: &mut Ui, m: &mut Mini, r: Rect, size: f32, shown: f32, bare: f32) {
    let inner = rect(r.x + 18.0, r.y, r.w - 36.0, r.h);
    let soft = (r.h * 0.30).min(size * 1.7);
    ui.g.push_fade(r, false, soft, soft);
    if app.lyrics_busy || app.lines().is_empty() {
        crate::lyric_view::waiting(ui, inner.x + 4.0, r.mid().1 - size * 0.3, size * 0.5);
        ui.g.pop_layer();
        return;
    }
    let align = u8::from(r.w <= (ui.h - m.room) * 1.25 && app.set.mini_style != "small");
    let f = Font { align, line: size * 1.24, ..Font::new(size, 700) }.wrap(0).of(Text::Lyrics);
    let key = id((app.lyrics_number, app.lyrics_pick, (inner.w * 2.0) as i32, (size * 8.0) as i32, ui.g.worn()));
    if m.rows.0 != key {
        let mut y = 0.0;
        let mut rows = vec![0.0];
        m.words.clear();
        for l in app.lines() {
            // Timed word by word, every word has its own place, and lights up on its own.
            let (at, high) = if l.word_timed && !l.is_break && !l.words.is_empty() { crate::lyric_view::flow(ui, &l.words, &Font { align: 0, wrap: false, ..f }, inner.w, if align == 0 && rtl(&l.text) == Some(true) { 2 } else { align }) } else { (vec![], ui.g.measure(if l.is_break || l.text.is_empty() { " " } else { &l.text }, &f, inner.w).1) };
            m.words.push(at);
            y += high + size * 0.18;
            rows.push(y);
        }
        m.rows = (key, rows);
    }
    let at = app.position() - app.lyrics_shift();
    let now = app.lines().iter().rposition(|l| l.starts().is_some_and(|t| t <= at));
    if app.playing() {
        if let Some(next) = app.lines().get(now.map_or(0, |n| n + 1)).and_then(|l| l.starts()) {
            ui.later((next - at).max(0.02));
        }
        // While its words are being sung it's drawn all the time.
        ui.busy |= now.map(|n| &app.lines()[n]).is_some_and(|l| l.word_timed && l.ends().is_some_and(|e| at < e));
    }
    let n = now.unwrap_or(0).min(m.rows.1.len().saturating_sub(2));
    let middle = (m.rows.1[n] + m.rows.1[n + 1]) / 2.0;
    let off = ui.drift(id(("mini at", app.lyrics_number, app.lyrics_pick)), middle, 520.0);
    for i in 0..m.rows.1.len() - 1 {
        let y = r.mid().1 - off + m.rows.1[i];
        let tall = m.rows.1[i + 1] - m.rows.1[i];
        if y > r.bottom() || y + tall < r.y {
            continue;
        }
        let lit = ui.glide(id(("mini lit", app.lyrics_number, i)), if now == Some(i) { 1.0 } else { 0.0 }, 320.0);
        let line = &app.lines()[i];
        let c = white(mix(0.42 + 0.26 * bare, 1.0, lit) * shown);
        if line.is_break {
            let x = if align == 1 { inner.mid().0 - size * 0.9 } else { inner.x };
            for d in 0..3 {
                ui.g.circle(x + size * (0.25 + 0.62 * d as f32), y + tall / 2.0, size * (0.13 + 0.04 * lit), c);
            }
            continue;
        }
        if let Some(places) = m.words.get(i).filter(|w| !w.is_empty()) {
            let line = line.clone();
            let one = Font { align: 0, wrap: false, ..f };
            let (dim, bright) = (white((0.42 + 0.26 * bare) * shown), white(shown));
            for (w, (wx, wy)) in line.words.iter().zip(places) {
                let part = if now == Some(i) { ((at - w.start) / (w.end - w.start).max(0.05)).clamp(0.0, 1.0) as f32 } else { 1.0 };
                let (x, y) = (inner.x + wx, y + wy);
                if bare > 0.01 {
                    under(ui, w.text.trim_end(), rect(x, y, inner.w, tall), &one, bare * dim.mix(bright, lit).a);
                }
                ui.g.text_swept(&w.text, x, y, &one, dim, dim.mix(bright, lit), part);
            }
            continue;
        }
        let text = line.text.clone();
        words(ui, &text, rect(inner.x, y, inner.w, tall + 4.0), &f, c, bare);
    }
    ui.g.pop_layer();
}

/// Just the song: a small cover, its title, its artist and album. The buttons come in under the pointer.
fn song(app: &mut App, ui: &mut Ui, m: &mut Mini, r: Rect, bare: f32) {
    let pad = (r.h * 0.13).clamp(6.0, 14.0);
    let side = (r.h - 2.0 * pad).min(r.w * 0.4);
    let c = rect(r.x + pad, r.y + (r.h - side) / 2.0, side, side);
    m.cover = c;
    let playing = app.current.clone();
    ui.g.shadow(c, 9.0, 16.0, 3.0, 0.4);
    match &playing {
        Some(s) => screens::song_cover(app, ui, s, c, (side * 0.16).clamp(6.0, 12.0)),
        None => ui.note(c, 9.0, side * 0.4),
    }
    let h = ui.glide(id("mini corner"), if m.over { 1.0 } else { 0.0 }, 220.0);
    let all = 5.0 * 31.0 + 4.0;
    let x = c.right() + pad + 2.0;
    let room = r.right() - x - pad - (all + 6.0) * h;
    let title = (r.h / 4.0).clamp(13.0, 26.0);
    let under = (title * 0.76).clamp(11.0, 17.0);
    let high = title * 1.33 + under * 1.36;
    let y = r.mid().1 - high / 2.0;
    let name = playing.as_ref().map_or(t("Nothing playing").to_string(), |s| s.title.clone());
    if room > 24.0 {
        words(ui, &name, rect(x, y, room, title * 1.4), &Font::new(title, 700).of(Text::Mini), white(1.0), bare);
        if let Some(s) = &playing {
            let line = [s.artist.as_str(), s.album.as_str()].into_iter().filter(|s| !s.is_empty() && *s != "YouTube").collect::<Vec<_>>().join(" · ");
            words(ui, &line, rect(x, y + title * 1.33, room, under * 1.4), &Font::new(under, 500).of(Text::Mini), white(0.78), bare);
        }
    }
    if h > 0.01 {
        let y = r.mid().1 - 14.0;
        let mut x = r.right() - pad - all * (0.8 + 0.2 * h);
        ui.g.push_opacity(r, h);
        for (n, (icon, tip)) in [(&icons::PREVIOUS, "Previous"), (if app.playing() { &icons::PAUSE } else { &icons::PLAY }, "Play"), (&icons::NEXT, "Next"), (&icons::FULL_SCREEN, "Open full player"), (&icons::CLOSE, "Close miniplayer (music keeps playing)")].into_iter().enumerate() {
            let b = rect(x, y, 28.0, 28.0);
            x += 31.0 + if n == 2 { 4.0 } else { 0.0 };
            ui.g.circle(b.mid().0, b.mid().1, 14.0, black(0.30 * bare));
            if ui.icon_button_in(id(("mini song", n)), icon, b, if n == 1 { 15.0 } else { 12.5 }, t(tip), white(0.95), 14.0) {
                match n {
                    0 => app.previous(),
                    1 => app.toggle_play(),
                    2 => app.skip(true),
                    3 => {
                        app.mini = false;
                        app.actions.push(WindowAction::Show);
                    }
                    _ => app.mini = false,
                }
            }
        }
        ui.g.pop_layer();
    }
}

/// The whole player.
fn full(app: &mut App, ui: &mut Ui, m: &mut Mini, r: Rect, bare: f32) {
    let (w, h) = (r.w, r.h);
    let p = ui.p;
    let wide = w > h * 1.25;
    let pad = if w.min(h) < 200.0 { 10.0 } else { 16.0 };
    let (title, artist, controls, times) = if wide {
        ((h / 8.0).clamp(13.0, 22.0), (h / 11.0).clamp(11.0, 16.0), h >= 126.0 && w >= 340.0, h >= 118.0)
    } else {
        ((w / 17.0).clamp(12.0, 24.0), (w / 24.0).clamp(11.0, 16.0), w >= 250.0 && h >= 300.0, h >= 260.0)
    };
    let top_gap = if wide { 0.0 } else if w < 260.0 { 8.0 } else { 14.0 };
    let info_h = top_gap + title * 1.33 + 2.0 + artist * 1.33 + 26.0 + if times { 17.0 } else { 0.0 } + if controls { 48.0 } else { 0.0 };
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
            Some(s) => screens::song_cover(app, ui, &s, c, 10.0),
            None => ui.note(c, 10.0, 28.0),
        }
    }
    let middle = u8::from(!wide);
    let mut y = info.y + top_gap;
    let song = app.current.clone();
    let name = song.as_ref().map_or(t("Nothing playing").to_string(), |s| s.title.clone());
    // (Next to the cover, it makes room for the corner buttons.)
    let here = ui.glide(id("mini corner"), if m.over { 1.0 } else { 0.0 }, 160.0);
    let aside = if wide && y < 38.0 { 62.0 * here } else { 0.0 };
    words(ui, &name, rect(info.x, y, info.w - aside, title * 1.4), &Font { align: middle, ..Font::new(title, 700) }.of(Text::Mini), p.text, bare);
    y += title * 1.33 + 2.0;
    if let Some(s) = &song {
        words(ui, &s.artist, rect(info.x, y, info.w, artist * 1.4), &Font { align: middle, ..Font::new(artist, 500) }.of(Text::Mini), white(0.8), bare);
    }
    y += artist * 1.33;
    // The buttons can go away while the pointer is somewhere else.
    let shown = ui.glide(id("mini buttons"), if m.over || !app.set.mini_quiet { 1.0 } else { 0.0 }, 320.0);
    if shown > 0.0 {
        if shown < 1.0 {
            ui.g.push_opacity(r, shown);
        }
        y += 10.0;
        let at = screens::seek_line(app, ui, rect(info.x, y, info.w, 16.0), "mini");
        y += 16.0;
        if times {
            let f = Font::new(11.0, 500).of(Text::Mini);
            words(ui, &crate::model::clock(at), rect(info.x, y + 2.0, 60.0, 15.0), &f, white(0.7), bare);
            words(ui, &crate::model::clock(app.length), rect(info.right() - 60.0, y + 2.0, 60.0, 15.0), &f.right(), white(0.7), bare);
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
    if here > 0.0 {
        for (n, (icon, tip)) in [(&icons::FULL_SCREEN, "Open full player"), (&icons::CLOSE, "Close miniplayer (music keeps playing)")].into_iter().enumerate() {
            let r = rect(w - 8.0 - 60.0 + 32.0 * n as f32, 8.0, 28.0, 28.0);
            ui.g.circle(r.mid().0, r.mid().1, 14.0, black(0.35 * here));
            if ui.icon_button_in(id(("mini corner", n)), icon, r, 12.0 - n as f32, t(tip), white(here), 14.0) {
                app.mini = false;
                if n == 0 {
                    app.actions.push(WindowAction::Show);
                }
            }
        }
    }
}

/// A set of settings to start from. The size is part of it.
pub fn preset(set: &mut crate::app::Settings, which: &str) {
    let some = |s: &str| s.to_string();
    (set.mini_quiet, set.mini_opacity, set.mini_fill, set.mini_lyric_fill, set.mini_lyric_lines, set.mini_lyric_bleed) = (false, 100.0, 100.0, 100.0, 3, false);
    match which {
        "lyrics" => {
            (set.mini_style, set.mini_back, set.mini_lyrics, set.mini_lyric_back, set.mini_lyric_shape) = (some("small"), some("none"), true, some("none"), some("pill"));
            (set.mini_width, set.mini_height, set.mini_lyric_size) = (400.0, 74.0, 21.0);
        }
        "basic" => {
            (set.mini_style, set.mini_back, set.mini_lyrics, set.mini_lyric_back, set.mini_lyric_shape) = (some("full"), some("colors"), true, some("black"), some("attached"));
            (set.mini_width, set.mini_height, set.mini_lyric_size) = (400.0, 150.0, 18.0);
        }
        _ => {
            (set.mini_style, set.mini_back, set.mini_lyrics, set.mini_lyric_back, set.mini_lyric_shape) = (some("full"), some("colors"), false, some("darker"), some("pill"));
            (set.mini_width, set.mini_height, set.mini_lyric_size) = (320.0, 320.0, 18.0);
        }
    }
}

/// Which preset it is as it's set now, whatever its size.
pub fn is_preset(set: &crate::app::Settings, which: &str) -> bool {
    let mut like = set.clone();
    preset(&mut like, which);
    let look = |s: &crate::app::Settings| (s.mini_style.clone(), s.mini_back.clone(), s.mini_lyrics, if s.mini_lyrics { (s.mini_lyric_back.clone(), s.mini_lyric_shape.clone(), s.mini_lyric_lines, s.mini_lyric_bleed) } else { Default::default() });
    look(&like) == look(set)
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
    let (b, how) = (at(r.right() - 12.0, 36.0), app.repeat as u8);
    let c = if how == 0 { look::Palette::default_soft() } else { p.accent };
    if ui.button_with(id("mini repeat"), b, t("Repeat"), 18.0, |ui, _| crate::turns::repeat(ui, id("mini repeat sign"), b, (14.0, 1.0), how, c)) {
        app.cycle_repeat();
    }
}
