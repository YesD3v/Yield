// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What you listened to, added up: Settings opens with it.

use crate::app::{App, Overlay};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::model::Song;
use crate::settings::Rows;
use crate::ui::{Ui, ease_out, id};
use crate::{home, screens, taste};
use std::collections::HashMap;

/// Everything on the page, worked out once for as long as nothing new is heard.
#[derive(Default)]
pub struct You {
    key: Option<(usize, String, u64)>,
    artists: Vec<(String, u32)>,
    songs: Vec<(Song, u32)>,
    /// A song of it, and how often its songs played.
    album: Option<(Song, u32)>,
    styles: Vec<(&'static str, f32)>,
}

pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

fn most<K: std::hash::Hash + Eq + Ord + Clone>(count: HashMap<K, u32>, n: usize) -> Vec<(K, u32)> {
    let mut all: Vec<(K, u32)> = count.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(n);
    all
}

fn add_up(app: &App) -> You {
    let heard: Vec<_> = app.listening.iter().filter(|l| l.seconds >= 30.0 || l.fraction >= 0.5).collect();
    let library: HashMap<String, Song> = app.every_song().into_iter().map(|s| (s.key(), s)).collect();
    let (mut artists, mut spelled): (HashMap<String, u32>, HashMap<String, String>) = Default::default();
    let (mut songs, mut one): (HashMap<String, u32>, HashMap<String, Song>) = Default::default();
    let mut albums: HashMap<(String, String), u32> = HashMap::new();
    let mut styles: HashMap<&'static str, u32> = HashMap::new();
    for l in &heard {
        for name in crate::model::names(&l.artist).into_iter().filter(|n| !n.eq_ignore_ascii_case("unknown artist")) {
            let low = name.to_lowercase();
            *artists.entry(low.clone()).or_default() += 1;
            spelled.entry(low).or_insert(name);
        }
        *songs.entry(l.key.clone()).or_default() += 1;
        let s = one.entry(l.key.clone()).or_insert_with(|| library.get(&l.key).cloned().unwrap_or_else(|| home::song_of(l)));
        if !s.album.is_empty() && s.album != "YouTube" {
            *albums.entry((s.album.to_lowercase(), s.primary_artist().to_lowercase())).or_default() += 1;
        }
        if let Some(k) = taste::style_of(&l.artist) {
            *styles.entry(k).or_default() += 1;
        }
    }
    let album = most(albums, 1).pop().and_then(|((name, by), n)| Some((one.values().find(|s| s.album.to_lowercase() == name && s.primary_artist().to_lowercase() == by)?.clone(), n)));
    let known = styles.values().sum::<u32>().max(1) as f32;
    You {
        key: Some(key(app)),
        artists: most(artists, 5).into_iter().map(|(a, n)| (spelled.remove(&a).unwrap_or(a), n)).collect(),
        songs: most(songs, 5).into_iter().filter_map(|(k, n)| Some((one.get(&k)?.clone(), n))).collect(),
        album,
        styles: most(styles, 5).into_iter().map(|(s, n)| (s, n as f32 / known)).collect(),
    }
}

fn key(app: &App) -> (usize, String, u64) {
    (app.listening.len(), app.listening.first().map(|l| l.at_utc.clone()).unwrap_or_default(), app.every_count())
}

pub fn draw(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    if app.you.key.as_ref() != Some(&key(app)) {
        app.you = add_up(app);
    }
    let you = std::mem::take(&mut app.you);
    let since = ui.since(id("you"), 0).0 as f32;
    // The numbers count up as the page opens.
    let up = ease_out(((since - 0.12) / 1.1).clamp(0.0, 1.0));
    if up < 1.0 {
        ui.busy = true;
    }

    r.rise(ui);
    let top = r.y();
    let (x, w) = (r.x(), r.w());
    ui.g.text(t("You"), rect(x - 3.0, top - 18.0, w * 0.55, 110.0), &Font { stretch: 1.3, ..Font::heading(78.0) }, p.accent);
    let from = month(&app.stats.since);
    let line = if from.is_empty() { t("What you play shows up here").to_string() } else { tf("What you've played since {0}", &[&from]) };
    ui.g.text(&line, rect(x + 1.0, top + 84.0, w * 0.5, 20.0), &Font::new(13.0, 500), p.subtle);
    let hours = app.stats.seconds / 3600.0;
    let numbers = [
        (if hours < 10.0 { format!("{:.1}", hours * up as f64) } else { thousands((hours * up as f64).round() as u64) }, "hours listened"),
        (thousands((app.stats.plays as f32 * up).round() as u64), "songs played"),
        (thousands((app.stats.songs.len() as f32 * up).round() as u64), "different songs"),
    ];
    // (From the right, so they line up with the cards.)
    let mut nx = x + w;
    for (n, words) in numbers.iter().rev() {
        let f = Font { stretch: 1.12, ..Font::heading(34.0) };
        let small = Font::new(12.0, 600);
        let nw = ui.g.measure(n, &f, 0.0).0.max(ui.g.measure(t(words), &small, 0.0).0);
        nx -= nw;
        ui.g.text(n, rect(nx, top + 36.0, nw + 6.0, 46.0), &f, p.text);
        ui.g.text(t(words), rect(nx, top + 84.0, nw + 6.0, 18.0), &small, p.subtle);
        nx -= 30.0;
    }
    r.go(122.0);
    r.settle(ui);

    if you.songs.is_empty() {
        r.card(ui);
        r.words(ui, t("Nothing here yet. Play some music, and your top artists, songs, album and styles appear."), 21.0, 12.0, p.subtle);
        r.go(12.0);
        app.you = you;
        return;
    }

    app.month_row(ui, r);

    // The artists: the first one is the largest.
    r.label(ui, "Top artists");
    r.card(ui);
    let y = r.y() + 14.0;
    let each = (w - 24.0) / 5.0;
    ui.slide(id("you artists"), (x, y), p.raised, true);
    for (n, (name, plays)) in you.artists.iter().enumerate() {
        let b = rect(x + 12.0 + each * n as f32, y, each, 142.0);
        let k = id(("you artist", n));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let side = 88.0 - n as f32 * 5.0;
        let c = rect(b.mid().0 - side / 2.0, b.y + 10.0 + (88.0 - side) / 2.0, side, side);
        let face = app.face(name);
        let grown = ui.glide(k ^ 1, if got.hover { 2.0 } else { 0.0 }, 180.0);
        screens::cover(app, ui, face.as_deref(), c.inset(-grown), side / 2.0 + grown);
        ui.g.edge(c.inset(-grown), side / 2.0 + grown, 1.0, p.divider);
        // Its place, on the photo's edge.
        let d = rect(c.x + side * 0.5 - 11.0, c.bottom() - 13.0, 22.0, 22.0);
        ui.g.circle(d.mid().0, d.mid().1, 12.5, p.floor);
        ui.g.circle(d.mid().0, d.mid().1, 11.0, if n == 0 { p.accent } else { p.raised });
        ui.g.text_mid(&(n + 1).to_string(), d, &Font::new(11.5, 700).center(), if n == 0 { p.on_accent } else { p.text });
        ui.g.text(name, rect(b.x + 6.0, b.y + 108.0, b.w - 12.0, 18.0), &Font::new(13.0, 700).center().of(Text::Details), p.text);
        ui.g.text(&tf("{0} plays", &[&thousands(*plays as u64)]), rect(b.x + 6.0, b.y + 125.0, b.w - 12.0, 16.0), &Font::new(11.5, 500).center(), p.subtle);
        if got.clicked {
            app.overlay = Overlay::None;
            app.open_credit(&crate::model::Credit { name: name.clone(), id: None });
        }
    }
    ui.slide_end();
    r.go(162.0);

    r.label(ui, "Top songs");
    r.card(ui);
    let y = r.y();
    let best = you.songs.first().map_or(1, |s| s.1).max(1) as f32;
    ui.slide(id("you songs"), (x, y), p.raised, false);
    for (n, (s, plays)) in you.songs.iter().enumerate() {
        let b = rect(x + 6.0, y + n as f32 * 54.0, w - 12.0, 54.0);
        let k = id(("you song", n));
        let got = ui.press(k, b);
        ui.light(k, b, 12.0, got.hover);
        ui.g.text_mid(&(n + 1).to_string(), rect(b.x + 8.0, b.y, 20.0, b.h), &Font::new(13.0, 700).center(), if n == 0 { p.accent } else { p.subtle });
        let c = rect(b.x + 38.0, b.y + 6.0, 42.0, 42.0);
        screens::song_cover(app, ui, s, c, 9.0);
        let h = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 160.0);
        if h > 0.01 {
            ui.g.fill(c, 9.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.5 * h));
            ui.g.icon(&icons::PLAY, c, 13.0, Color::rgb(1.0, 1.0, 1.0).alpha(h));
        }
        let room = b.w * 0.5;
        ui.g.text(&s.title, rect(c.right() + 14.0, b.y + 8.0, room, 20.0), &Font::new(14.0, 700).of(Text::Songs), p.text);
        ui.g.text(&s.artist, rect(c.right() + 14.0, b.y + 28.0, room, 18.0), &Font::new(12.0, 500).of(Text::Details), p.subtle);
        // How it compares with the first.
        let long = 118.0;
        let line = rect(b.right() - long - 62.0, b.mid().1 - 3.0, long, 6.0);
        ui.g.fill(line, 3.0, p.raised);
        let part = (long * *plays as f32 / best * up).max(6.0);
        ui.g.fill_fade(Rect { w: part, ..line }, 3.0, (line.x, 0.0), (line.right(), 0.0), &[(0.0, p.accent.fade(0.45)), (1.0, p.accent)]);
        ui.g.text_mid(&thousands(*plays as u64), rect(line.right() + 8.0, b.y, 44.0, b.h), &Font::new(13.0, 700).right(), p.text);
        if got.clicked && !app.stays_silent(s) {
            app.play_list(you.songs.iter().map(|s| s.0.clone()).collect(), Some(n), false);
        }
    }
    ui.slide_end();
    r.go(you.songs.len() as f32 * 54.0);

    if let Some((s, plays)) = &you.album {
        r.label(ui, "Most played album");
        r.card(ui);
        let b = rect(x + 6.0, r.y(), w - 12.0, 112.0);
        let k = id("you album");
        let got = ui.press(k, b);
        ui.light(k, b, 12.0, got.hover);
        // A second cover looks out behind the first; it comes out further under the pointer.
        let out = ui.glide(k ^ 1, if got.hover { 26.0 } else { 14.0 }, 240.0);
        let c = rect(b.x + 14.0, b.y + 12.0, 88.0, 88.0);
        ui.g.circle(c.mid().0 + out, c.mid().1, 41.0, Color::hex(0xFF0A0A0A));
        for ring in [34.0, 27.0, 20.0] {
            ui.g.arc(c.mid().0 + out, c.mid().1, ring, 0.0, 360.0, 1.0, Color::rgb(1.0, 1.0, 1.0).alpha(0.08));
        }
        ui.g.shadow(c, 12.0, 14.0, 4.0, 0.35);
        screens::song_cover(app, ui, s, c, 12.0);
        let tx = c.right() + 48.0;
        ui.g.text(&s.album, rect(tx, b.y + 22.0, b.right() - tx - 20.0, 30.0), &Font { display: true, ..Font::new(20.0, 800) }, p.text);
        ui.g.text(s.primary_artist(), rect(tx, b.y + 50.0, b.right() - tx - 20.0, 20.0), &Font::new(13.5, 500), p.subtle);
        ui.g.text(&tf("{0} plays", &[&thousands(*plays as u64)]), rect(tx, b.y + 72.0, 200.0, 18.0), &Font::new(12.5, 700), p.accent);
        if got.clicked {
            app.overlay = Overlay::None;
            app.open_album(s);
        }
        r.go(112.0);
    }

    if !you.styles.is_empty() {
        r.label(ui, "Your styles");
        r.card(ui);
        let mut y = r.y() + 13.0;
        let most = you.styles[0].1.max(0.01);
        for (name, part) in &you.styles {
            ui.g.text_mid(t(name), rect(x + 21.0, y, 150.0, 22.0), &Font::new(13.5, 700), p.text);
            let line = rect(x + 178.0, y + 6.0, w - 178.0 - 76.0, 10.0);
            ui.g.fill(line, 5.0, p.raised);
            ui.g.fill_fade(Rect { w: (line.w * part / most * up).max(10.0), ..line }, 5.0, (line.x, 0.0), (line.right(), 0.0), &[(0.0, p.accent.fade(0.35)), (1.0, p.accent)]);
            ui.g.text_mid(&format!("{:.0}%", part * 100.0 * up), rect(line.right() + 8.0, y, 47.0, 22.0), &Font::new(13.0, 700).right(), p.subtle);
            y += 33.0;
        }
        r.go(you.styles.len() as f32 * 33.0 + 15.0);
    }
    app.you = you;
}

/// "2026-10-27T…" as "October 2026".
pub fn month(iso: &str) -> String {
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut parts = iso.split('-');
    let (Some(y), Some(m)) = (parts.next(), parts.next().and_then(|m| m.parse::<usize>().ok())) else { return String::new() };
    NAMES.get(m.wrapping_sub(1)).map_or(String::new(), |n| format!("{} {y}", t(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_months() {
        assert_eq!(thousands(2116), "2\u{202f}116");
        assert_eq!(thousands(12), "12");
        assert_eq!(thousands(1_234_567), "1\u{202f}234\u{202f}567");
        assert_eq!(month("2026-10-27T01:14:08Z"), "October 2026");
        assert_eq!(month(""), "");
        assert_eq!(most(HashMap::from([("b", 2), ("a", 2), ("c", 5)]), 2), [("c", 5), ("a", 2)]);
    }
}
