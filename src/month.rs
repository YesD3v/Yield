// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Your month: what you listened to, as a short show that ends with a picture to share. Every month is added up in a small
//! file of its own, so it's all of it, however much that was. Nothing of it leaves this PC by itself.

use crate::app::{App, Item, Overlay, WindowAction};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::model::{Listen, Song};
use crate::settings::Rows;
use crate::ui::{Key, Ui, ease_out, id};
use crate::{home, images, look, screens, store, you};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A song, and how much of it there was.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default, rename_all = "PascalCase")]
struct Heard {
    #[serde(flatten)]
    song: Listen,
    plays: u32,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default, rename_all = "PascalCase")]
struct Month {
    seconds: f64,
    plays: u32,
    /// Seconds on each day, and in each hour of the day.
    days: Vec<f64>,
    hours: Vec<f64>,
    songs: Vec<Heard>,
}

/// "2026-12-31T23:10:00Z" where the clock on the wall is `off` seconds ahead of that: the month, the day and the hour there.
fn there(iso: &str, off: i64) -> Option<(String, usize, usize)> {
    let n = |a: usize, b: usize| iso.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, min) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?);
    // (Days since 1970, the other way round of `store::civil`.)
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1 - 719468;
    let secs = days * 86400 + h * 3600 + min * 60 + off;
    let (y, m, d) = store::civil(secs.div_euclid(86400));
    Some((format!("{y:04}-{m:02}"), d as usize, secs.rem_euclid(86400) as usize / 3600))
}

impl Month {
    fn add(&mut self, l: &Listen, off: i64) {
        let Some((_, day, hour)) = there(&l.at_utc, off) else { return };
        self.days.resize(31, 0.0);
        self.hours.resize(24, 0.0);
        self.seconds += l.seconds;
        self.days[(day - 1).min(30)] += l.seconds;
        self.hours[hour] += l.seconds;
        if l.seconds < 30.0 && l.fraction < 0.5 {
            return;
        }
        self.plays += 1;
        match self.songs.iter_mut().find(|h| h.song.key == l.key) {
            Some(h) => {
                h.plays += 1;
                h.song.seconds += l.seconds;
                h.song.image_url = l.image_url.clone().or(h.song.image_url.take());
            }
            None => self.songs.push(Heard { song: l.clone(), plays: 1 }),
        }
    }

    fn of(all: &[Listen], month: &str, off: i64) -> Month {
        let mut m = Month::default();
        all.iter().rev().filter(|l| there(&l.at_utc, off).is_some_and(|t| t.0 == month)).for_each(|l| m.add(l, off));
        m
    }
}

fn file(month: &str) -> String {
    format!("months/{month}.json")
}

/// A song was listened to. (Not on the window's thread.) `all` is what's known of the time before, and has it already.
pub fn note(all: &[Listen]) {
    let off = store::ahead();
    let Some(month) = all.first().and_then(|l| there(&l.at_utc, off)).map(|t| t.0) else { return };
    let _ = std::fs::create_dir_all(store::DATA.join("months"));
    let mut m: Month = store::load(&file(&month));
    if m.plays == 0 && m.seconds == 0.0 { m = Month::of(all, &month, off) } else { m.add(&all[0], off) }
    store::save(&file(&month), &m);
}

/// Songs that were heard on another device. (`all` has them already.)
pub fn bring(all: &[Listen], new: &[Listen]) {
    let off = store::ahead();
    let _ = std::fs::create_dir_all(store::DATA.join("months"));
    let mut by: HashMap<String, Vec<&Listen>> = HashMap::new();
    new.iter().filter_map(|l| Some((there(&l.at_utc, off)?.0, l))).for_each(|(m, l)| by.entry(m).or_default().push(l));
    for (month, more) in by {
        let mut m: Month = store::load(&file(&month));
        if m.plays == 0 && m.seconds == 0.0 { m = Month::of(all, &month, off) } else { more.into_iter().for_each(|l| m.add(l, off)) }
        store::save(&file(&month), &m);
    }
}

/// The history is to be forgotten: these too. What was in them is given back, for when that wasn't meant.
pub fn forget() -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let dir = store::DATA.join("months");
    let all = std::fs::read_dir(&dir).map(|d| d.flatten().filter_map(|f| Some((f.path(), std::fs::read(f.path()).ok()?))).collect()).unwrap_or_default();
    let _ = std::fs::remove_dir_all(dir);
    all
}

pub fn remember(all: Vec<(std::path::PathBuf, Vec<u8>)>) {
    let _ = std::fs::create_dir_all(store::DATA.join("months"));
    all.into_iter().for_each(|(f, b)| drop(std::fs::write(f, b)));
}

/// The months there's something of, the newest first.
fn months(app: &App) -> Vec<String> {
    let off = store::ahead();
    let mut plays: HashMap<String, u32> = HashMap::new();
    app.listening.iter().filter_map(|l| there(&l.at_utc, off)).for_each(|t| *plays.entry(t.0).or_default() += 1);
    let mut all: Vec<String> = plays.into_iter().filter(|p| p.1 >= 5).map(|p| p.0).collect();
    if let Ok(d) = std::fs::read_dir(store::DATA.join("months")) {
        all.extend(d.flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".json").filter(|n| n.len() == 7).map(String::from)));
    }
    all.sort();
    all.dedup();
    all.reverse();
    all.truncate(24);
    all
}

/// What the show is made of.
#[derive(Default)]
struct Recap {
    month: String,
    hours: f64,
    plays: u32,
    different: usize,
    /// Each 0 to 1.
    days: Vec<f32>,
    day: (usize, f64),
    clock: Vec<f32>,
    hour: usize,
    songs: Vec<(Song, u32)>,
    artists: Vec<(String, u32)>,
}

fn recap(app: &App, month: &str) -> Recap {
    let off = store::ahead();
    let (kept, now): (Month, Month) = (store::load(&file(month)), Month::of(&app.listening, month, off));
    // (Another device's history may have come along since: then there's more in that.)
    let mut m = if now.plays > kept.plays { now } else { kept };
    m.songs.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.song.seconds.total_cmp(&a.song.seconds)));
    let (mut artists, mut spelled): (HashMap<String, u32>, HashMap<String, String>) = Default::default();
    for h in &m.songs {
        for name in crate::model::names(&h.song.artist).into_iter().filter(|n| !n.eq_ignore_ascii_case("unknown artist")) {
            *artists.entry(name.to_lowercase()).or_default() += h.plays;
            spelled.entry(name.to_lowercase()).or_insert(name);
        }
    }
    let mut artists: Vec<(String, u32)> = artists.into_iter().collect();
    artists.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let library: HashMap<String, Song> = app.every_song().into_iter().map(|s| (s.key(), s)).collect();
    let songs = m.songs.iter().take(5).map(|h| (library.get(&h.song.key).cloned().unwrap_or_else(|| home::song_of(&h.song)), h.plays)).collect();
    let parts = |v: &[f64]| {
        let most = v.iter().cloned().fold(1.0, f64::max);
        v.iter().map(|x| (x / most) as f32).collect::<Vec<f32>>()
    };
    let most = |v: &[f64]| v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or((0, 0.0), |(n, v)| (n, *v));
    let (day, hour) = (most(&m.days), most(&m.hours).0);
    Recap {
        month: month.into(), hours: m.seconds / 3600.0, plays: m.plays, different: m.songs.len(), days: parts(&m.days), day: (day.0 + 1, day.1), clock: parts(&m.hours), hour, songs,
        artists: artists.into_iter().take(5).map(|(low, n)| (spelled.remove(&low).unwrap_or(low), n)).collect(),
    }
}

/// How large the picture is thought to be. It's made two and a half times as large.
const SIZE: (f32, f32) = (432.0, 540.0);
const LARGE: f32 = 2.5;
/// How long each part of the show takes. The last one stays.
const LONG: [f32; 6] = [2.6, 4.6, 4.4, 4.8, 4.6, f32::INFINITY];

#[derive(Default)]
pub struct Show {
    it: Recap,
    part: usize,
    since: Option<Instant>,
    /// What's known of the months, until Settings is opened again.
    all: Option<(usize, Vec<String>)>,
}

impl Show {
    fn go(&mut self, to: usize) {
        (self.part, self.since) = (to.min(LONG.len() - 1), Some(Instant::now()));
    }
}

/// How far something is that starts `at` seconds into a part.
fn come(time: f32, at: f32, long: f32) -> f32 {
    ease_out(((time - at) / long).clamp(0.0, 1.0))
}

fn white(o: f32) -> Color {
    Color::rgb(1.0, 1.0, 1.0).alpha(o)
}

fn big(size: f32) -> Font {
    Font { stretch: 1.12, ..Font::heading(size) }
}

/// "3 h 20 min", or only minutes.
fn time(secs: f64) -> String {
    let min = (secs / 60.0).round() as u64;
    if min >= 60 { tf("{0} h {1} min", &[&(min / 60), &(min % 60)]) } else { tf("{0} min", &[&min]) }
}

fn clock(hour: usize) -> String {
    if crate::lang::now() != "en" {
        return format!("{hour:02}:00");
    }
    let (h, half) = (hour % 12, if hour < 12 { "am" } else { "pm" });
    format!("{} {half}", if h == 0 { 12 } else { h })
}

impl App {
    /// Settings, You: the row that starts it.
    pub fn month_row(&mut self, ui: &mut Ui, r: &mut Rows) {
        let heard = self.listening.len();
        if self.show.all.as_ref().is_none_or(|a| a.0 != heard) {
            self.show.all = Some((heard, months(self)));
        }
        let all = self.show.all.as_ref().map(|a| a.1.clone()).unwrap_or_default();
        let Some(first) = all.first().cloned() else { return };
        r.card(ui);
        let words = t("Play");
        let (w, more) = (ui.small_width(words, true), if all.len() > 1 { 44.0 } else { 0.0 });
        let (right, mid) = r.row(ui, &icons::SPARKLE, "Your month", &tf("{0} as a short show, with a picture to share", &[&you::month(&first)]), w + more);
        if ui.small(id("month play"), words, Some(&icons::PLAY), rect(right - w, mid - 18.0, w, 36.0), true, false) {
            self.open_month(&first);
        }
        if more > 0.0 && ui.icon_button(id("month more"), &icons::HISTORY, rect(right - w - more, mid - 18.0, 36.0, 36.0), 14.0, t("Another month"), false) {
            let items = all.into_iter().map(|m| Item::Do(&icons::SPARKLE, you::month(&m), Box::new(move |a: &mut App| a.open_month(&m)))).collect();
            self.show_menu(ui.mouse, items);
        }
    }

    pub fn open_month(&mut self, month: &str) {
        self.show.it = recap(self, month);
        if let Some(u) = self.show.it.songs.first().and_then(|s| crate::links::cover(&s.0)) {
            if !matches!(self.moods.get(&u), Some(Some(_))) {
                images::ask_mood(&u);
            }
        }
        self.show.go(0);
        self.overlay = Overlay::Month;
    }

    /// For pictures: this part of it, when it's all there.
    pub fn pretend_month(&mut self, part: usize, secs: f32) {
        let month = months(self).first().cloned().unwrap_or_else(|| "2026-12".into());
        self.open_month(&month);
        self.show.part = part.min(LONG.len() - 1);
        self.show.since = Instant::now().checked_sub(Duration::from_secs_f32(secs));
    }

    /// The colors of the month's song.
    fn month_colors(&self) -> [Color; 2] {
        let mood = self.show.it.songs.first().and_then(|s| crate::links::cover(&s.0)).and_then(|u| self.moods.get(&u)).and_then(|m| m.as_ref());
        let one = look::accent_from_cover(Some(mood.and_then(|m| m.main).unwrap_or((Color::hex(0xFFDFF5CB), 1.0))), false);
        [one, mood.map_or(Color::hex(0xFF3C4A32), |m| m.a)]
    }

    /// The last part as a picture, for a file or to paste.
    fn month_picture(&mut self, ui: &mut Ui) -> Pixels {
        let (w, h) = ((SIZE.0 * LARGE) as u32, (SIZE.1 * LARGE) as u32);
        let (scale, since) = (ui.g.scale, Instant::now());
        loop {
            let target = ui.g.shot_begin(w, h, LARGE);
            let was = std::mem::take(&mut ui.busy);
            let show = std::mem::take(&mut self.show);
            let colors = { self.show.it.songs = show.it.songs.clone(); self.month_colors() };
            ui.g.fill(rect(0.0, 0.0, SIZE.0, SIZE.1), 0.0, Color::hex(0xFF000000));
            floor(ui, 9.0, colors);
            last(self, ui, &show.it, 9.0, colors);
            self.show = show;
            let waits = std::mem::replace(&mut ui.busy, was);
            let p = ui.g.shot_end(target, w, h);
            ui.g.scale = scale;
            // (Covers in that size may still be on their way.)
            if !waits && since.elapsed() > Duration::from_millis(350) || since.elapsed() > Duration::from_secs(3) {
                return p;
            }
            std::thread::sleep(Duration::from_millis(30));
            self.run_tasks();
        }
    }

    pub fn month_name(&self) -> String {
        format!("Yield {}.png", self.show.it.month)
    }

    pub fn save_month(&mut self, ui: &mut Ui, path: &str) {
        let p = self.month_picture(ui);
        match save_png(&p, path) {
            Ok(()) => self.done(t("Picture saved")),
            Err(e) => self.fail(t("The picture couldn't be saved"), &e.to_string()),
        }
    }

    pub fn copy_month(&mut self, ui: &mut Ui) {
        let p = self.month_picture(ui);
        if crate::win::copy_picture(&p) { self.done(t("Picture copied")) } else { self.fail(t("The picture couldn't be copied"), "") }
    }
}

// ---------------------------------------------------------------- the show

/// Black, with the song's colors glowing in two corners.
fn floor(ui: &mut Ui, time: f32, [one, two]: [Color; 2]) {
    let all = rect(0.0, 0.0, SIZE.0, SIZE.1);
    ui.g.fill(all, 0.0, Color::hex(0xFF0A0A0B));
    let (x, y) = ((time * 0.35).sin() * 22.0, (time * 0.27).cos() * 18.0);
    ui.g.glow(SIZE.0 * 0.92 + x, SIZE.1 * 0.05 + y, 330.0, 300.0, all, one.fade(0.34));
    ui.g.glow(SIZE.0 * 0.05 - x, SIZE.1 * 0.98 - y, 320.0, 270.0, all, two.mix(one, 0.25).fade(0.42));
}

/// Words that rise into place.
fn rise(ui: &mut Ui, text: &str, r: Rect, f: &Font, c: Color, v: f32) -> (f32, f32) {
    if v <= 0.0 {
        return (0.0, 0.0);
    }
    ui.g.text(text, r.shift(0.0, 22.0 * (1.0 - v)), f, c.fade(v))
}

/// As large as it can be in this width.
fn fit(ui: &mut Ui, text: &str, size: f32, width: f32) -> Font {
    let w = ui.g.measure(text, &big(size), 0.0).0;
    big(if w > width { size * width / w } else { size })
}

fn opening(ui: &mut Ui, it: &Recap, time: f32, one: Color) {
    let name = you::month(&it.month);
    let (month, year) = name.rsplit_once(' ').unwrap_or((&name, ""));
    let f = fit(ui, month, 84.0, SIZE.0 - 64.0);
    ui.g.mark(rect(32.0, 168.0, 34.0, 34.0), white(come(time, 0.05, 0.6)));
    rise(ui, month, rect(32.0, 214.0, SIZE.0 - 40.0, f.size * 1.3), &f, white(1.0), come(time, 0.15, 0.7));
    rise(ui, year, rect(34.0, 214.0 + f.size * 1.22, 300.0, 40.0), &big(30.0), one, come(time, 0.35, 0.7));
    rise(ui, t("What you listened to"), rect(34.0, 262.0 + f.size * 1.22, 360.0, 30.0), &Font::new(17.0, 600), white(0.62), come(time, 0.55, 0.7));
}

fn bars(ui: &mut Ui, r: Rect, all: &[f32], best: usize, time: f32, one: Color) {
    let step = r.w / all.len().max(1) as f32;
    for (n, v) in all.iter().enumerate() {
        let up = come(time, n as f32 * 0.022, 0.55);
        let h = (r.h * v * up).max(3.0);
        let c = if n == best { one } else { white(0.26) };
        ui.g.fill(rect(r.x + n as f32 * step + step * 0.16, r.bottom() - h, step * 0.68, h), (step * 0.34).min(4.0), c);
    }
}

fn hours(ui: &mut Ui, it: &Recap, time: f32, one: Color) {
    rise(ui, t("You listened for"), rect(32.0, 66.0, 380.0, 32.0), &Font::new(20.0, 700), white(0.7), come(time, 0.05, 0.6));
    let up = come(time, 0.15, 1.5) as f64;
    let (number, words) = if it.hours < 1.0 { (format!("{:.0}", it.hours * 60.0 * up), "minutes") } else if it.hours < 10.0 { (format!("{:.1}", it.hours * up), "hours") } else { (you::thousands((it.hours * up).round() as u64), "hours") };
    let f = big(118.0);
    let w = rise(ui, &number, rect(28.0, 88.0, 380.0, 150.0), &f, one, come(time, 0.1, 0.6)).0;
    rise(ui, t(words), rect(38.0 + w, 172.0, 200.0, 44.0), &big(28.0), white(1.0), come(time, 0.25, 0.6));
    rise(ui, &tf("{0} songs played, {1} different ones", &[&you::thousands(it.plays as u64), &you::thousands(it.different as u64)]), rect(33.0, 236.0, 380.0, 26.0), &Font::new(15.5, 600), white(0.7), come(time, 0.6, 0.6));
    bars(ui, rect(32.0, 318.0, SIZE.0 - 64.0, 118.0), &it.days, it.day.0 - 1, time - 0.7, one);
    rise(ui, &tf("Most on day {0}: {1}", &[&it.day.0, &self::time(it.day.1)]), rect(33.0, 452.0, 380.0, 26.0), &Font::new(15.5, 600), white(0.85), come(time, 1.5, 0.6));
}

fn song(app: &mut App, ui: &mut Ui, it: &Recap, time: f32, one: Color) {
    let Some((s, plays)) = it.songs.first() else { return };
    rise(ui, t("Your song of the month"), rect(32.0, 48.0, 380.0, 32.0), &Font::new(20.0, 700), white(0.7), come(time, 0.05, 0.6));
    let v = come(time, 0.15, 0.9);
    let side = 262.0 * (0.72 + 0.28 * v) + 8.0 * (time * 0.16).min(1.0);
    let c = rect(SIZE.0 / 2.0 - side / 2.0, 226.0 - side / 2.0 + 30.0 * (1.0 - v), side, side);
    ui.g.push_opacity(rect(0.0, 0.0, SIZE.0, SIZE.1), v);
    ui.g.shadow(c, 20.0, 40.0, 16.0, 0.6);
    screens::song_cover(app, ui, s, c, 20.0);
    ui.g.pop_layer();
    let f = fit(ui, &s.title, 32.0, SIZE.0 - 64.0);
    let f = Font { size: f.size.max(20.0), ..f }.center();
    rise(ui, &s.title, rect(32.0, 384.0, SIZE.0 - 64.0, 44.0), &f, white(1.0), come(time, 0.55, 0.6));
    rise(ui, &s.artist, rect(32.0, 424.0, SIZE.0 - 64.0, 26.0), &Font::new(16.5, 600).center(), white(0.68), come(time, 0.65, 0.6));
    rise(ui, &tf("{0} plays", &[&you::thousands(*plays as u64)]), rect(32.0, 456.0, SIZE.0 - 64.0, 34.0), &big(22.0).center(), one, come(time, 0.85, 0.6));
}

fn artists(app: &mut App, ui: &mut Ui, it: &Recap, time: f32, one: Color) {
    rise(ui, t("Top artists"), rect(32.0, 44.0, 380.0, 50.0), &big(34.0), white(1.0), come(time, 0.05, 0.6));
    for (n, (name, plays)) in it.artists.iter().enumerate() {
        let v = come(time, 0.25 + n as f32 * 0.16, 0.7);
        if v <= 0.0 {
            continue;
        }
        let side = if n == 0 { 86.0 } else { 62.0 };
        let y = if n == 0 { 112.0 } else { 216.0 + (n - 1) as f32 * 74.0 };
        ui.g.push_opacity(rect(0.0, 0.0, SIZE.0, SIZE.1), v);
        ui.g.push_move(moved(70.0 * (1.0 - v), 0.0));
        let c = rect(32.0 + (86.0 - side) / 2.0, y, side, side);
        let face = app.face(name);
        screens::cover(app, ui, face.as_deref(), c, side / 2.0);
        if n == 0 {
            ui.g.edge(c.inset(-4.0), side / 2.0 + 4.0, 2.5, one);
        }
        let (size, mid) = (if n == 0 { 27.0 } else { 20.0 }, c.mid().1);
        let f = Font { size, ..big(size) };
        ui.g.text(name, rect(138.0, mid - size * 1.06, SIZE.0 - 160.0, size * 1.4), &f, white(1.0));
        ui.g.text(&tf("{0} plays", &[&you::thousands(*plays as u64)]), rect(138.0, mid + size * 0.34, 240.0, 22.0), &Font::new(14.0, 600), if n == 0 { one } else { white(0.6) });
        ui.g.pop_move();
        ui.g.pop_layer();
    }
}

fn day(ui: &mut Ui, it: &Recap, time: f32, one: Color) {
    rise(ui, t("You listen most around"), rect(32.0, 44.0, SIZE.0 - 64.0, 32.0), &Font::new(20.0, 700).center(), white(0.7), come(time, 0.05, 0.6));
    let (x, y) = (SIZE.0 / 2.0, 292.0);
    for (n, v) in it.clock.iter().enumerate() {
        let up = come(time, 0.2 + n as f32 * 0.035, 0.6);
        let a = (n as f32 / 24.0 - 0.25) * std::f32::consts::TAU;
        let (from, to) = (88.0, 92.0 + 74.0 * v * up);
        let c = if n == it.hour { one } else { white(0.2 + 0.25 * v) };
        ui.g.line((x + a.cos() * from, y + a.sin() * from), (x + a.cos() * to, y + a.sin() * to), 9.0, c.fade(up));
    }
    let v = come(time, 0.9, 0.7);
    let words = clock(it.hour);
    let f = fit(ui, &words, 46.0, 140.0).center();
    rise(ui, &words, rect(x - 90.0, y - f.size * 0.68, 180.0, f.size * 1.4), &f, white(1.0), v);
    for (n, h) in [0, 6, 12, 18].into_iter().enumerate() {
        let a = (n as f32 / 4.0 - 0.25) * std::f32::consts::TAU;
        ui.g.text_mid(&clock(h), rect(x + a.cos() * 186.0 - 30.0, y + a.sin() * 184.0 - 10.0, 60.0, 20.0), &Font::new(12.0, 600).center(), white(0.5 * come(time, 0.5, 0.8)));
    }
}

/// What stays, and can be shared.
fn last(app: &mut App, ui: &mut Ui, it: &Recap, time: f32, [one, _]: [Color; 2]) {
    let v = come(time, 0.0, 0.7);
    ui.g.mark(rect(28.0, 27.0, 20.0, 20.0), white(v));
    ui.g.text_mid("Yield", rect(56.0, 25.0, 100.0, 24.0), &Font { kind: Text::Fixed, ..big(17.0) }, white(v));
    ui.g.text_mid(&you::month(&it.month), rect(SIZE.0 - 228.0, 25.0, 200.0, 24.0), &Font::new(15.0, 700).right(), white(0.75 * v));
    let side = 128.0;
    if let Some((s, _)) = it.songs.first() {
        let c = rect(SIZE.0 - 28.0 - side, 70.0, side, side);
        ui.g.push_opacity(rect(0.0, 0.0, SIZE.0, SIZE.1), come(time, 0.1, 0.7));
        ui.g.shadow(c, 16.0, 26.0, 10.0, 0.5);
        screens::song_cover(app, ui, s, c, 16.0);
        ui.g.pop_layer();
    }
    let (number, words) = if it.hours < 1.0 { (format!("{:.0}", it.hours * 60.0), "minutes") } else if it.hours < 10.0 { (format!("{:.1}", it.hours), "hours") } else { (you::thousands(it.hours.round() as u64), "hours") };
    let f = fit(ui, &number, 92.0, 196.0);
    rise(ui, &number, rect(25.0, 58.0 + (92.0 - f.size) * 0.6, 230.0, f.size * 1.3), &f, one, come(time, 0.1, 0.6));
    rise(ui, &tf("{0}, {1} songs", &[&t(words), &you::thousands(it.plays as u64)]), rect(28.0, 168.0, 230.0, 30.0), &big(18.0), white(1.0), come(time, 0.2, 0.6));
    bars(ui, rect(28.0, 218.0, SIZE.0 - 56.0, 36.0), &it.days, it.day.0 - 1, time - 0.3, one);

    let (left, right) = (28.0, SIZE.0 / 2.0 + 26.0);
    for (x, words) in [(left, "Top songs"), (right, "Top artists")] {
        ui.g.text(t(words), rect(x, 276.0, 180.0, 22.0), &Font::new(13.5, 700), one.fade(come(time, 0.35, 0.6)));
    }
    for n in 0..5 {
        let (v, y) = (come(time, 0.4 + n as f32 * 0.07, 0.6), 304.0 + n as f32 * 39.0);
        ui.g.push_opacity(rect(0.0, 0.0, SIZE.0, SIZE.1), v);
        if let Some((s, _)) = it.songs.get(n) {
            screens::song_cover(app, ui, s, rect(left, y, 31.0, 31.0), 7.0);
            // (Who else is on it doesn't fit there.)
            let title = s.title.split(" (feat").next().unwrap_or(&s.title);
            ui.g.text(title, rect(left + 41.0, y - 1.0, 158.0, 18.0), &Font::new(13.0, 700), white(1.0));
            ui.g.text(s.primary_artist(), rect(left + 41.0, y + 15.5, 158.0, 16.0), &Font::new(11.0, 500), white(0.6));
        }
        if let Some((name, plays)) = it.artists.get(n) {
            let face = app.face(name);
            screens::cover(app, ui, face.as_deref(), rect(right, y, 31.0, 31.0), 15.5);
            ui.g.text(name, rect(right + 41.0, y - 1.0, 122.0, 18.0), &Font::new(13.0, 700), white(1.0));
            ui.g.text(&tf("{0} plays", &[&you::thousands(*plays as u64)]), rect(right + 41.0, y + 15.5, 122.0, 16.0), &Font::new(11.0, 500), white(0.6));
        }
        ui.g.pop_layer();
    }
    ui.g.text_mid("yesdev.net/yield", rect(28.0, SIZE.1 - 34.0, SIZE.0 - 56.0, 18.0), &Font::new(11.0, 600), white(0.42 * v));
}

pub fn draw(app: &mut App, ui: &mut Ui) {
    let k = ((ui.h - 150.0) / SIZE.1).min((ui.w - 80.0) / SIZE.0).clamp(0.5, 1.7);
    let (w, h) = (SIZE.0 * k, SIZE.1 * k);
    let r = rect(((ui.w - w) / 2.0).round(), ((ui.h - h - 62.0) / 2.0).round(), w, h);
    let mut show = std::mem::take(&mut app.show);
    let mut time = show.since.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
    if time >= LONG[show.part] {
        show.go(show.part + 1);
        time = 0.0;
    }
    let end = show.part == LONG.len() - 1;
    // On it: further at the right, back at the left.
    ui.wall(r);
    let got = ui.press(id("month"), r);
    let to = if ui.keys.iter().any(|k| k.key == Key::Right) || got.clicked && ui.mouse.0 > r.x + r.w / 3.0 { 1 } else if ui.keys.iter().any(|k| k.key == Key::Left) || got.clicked { -1 } else { 0 };
    if to > 0 && !end || to < 0 && (show.part > 0 || !end) {
        show.go((show.part as i32 + to).max(0) as usize);
        time = 0.0;
    }
    ui.keys.retain(|k| !matches!(k.key, Key::Right | Key::Left));
    app.show = Show { it: Recap { songs: show.it.songs.clone(), ..Default::default() }, ..Default::default() };
    let colors = app.month_colors();

    ui.g.shadow(r, 24.0, 60.0, 24.0, 0.6);
    ui.g.push_round(r, 24.0, 1.0);
    ui.g.push_move(moved(r.x, r.y));
    ui.g.push_move(scaled(k, 0.0, 0.0));
    let whole: f32 = LONG[..show.part].iter().sum::<f32>() + time;
    floor(ui, whole, colors);
    // Each part leaves upwards just before the next one comes.
    let out = if end { 0.0 } else { ((time - LONG[show.part] + 0.3) / 0.3).clamp(0.0, 1.0) };
    ui.g.push_opacity(rect(0.0, 0.0, SIZE.0, SIZE.1), 1.0 - out);
    ui.g.push_move(moved(0.0, -26.0 * out * out));
    match show.part {
        0 => opening(ui, &show.it, time, colors[0]),
        1 => hours(ui, &show.it, time, colors[0]),
        2 => song(app, ui, &show.it, time, colors[0]),
        3 => artists(app, ui, &show.it, time, colors[0]),
        4 => day(ui, &show.it, time, colors[0]),
        _ => last(app, ui, &show.it, time, colors),
    }
    ui.g.pop_move();
    ui.g.pop_layer();
    // How far it is. (Not in the picture.)
    if !end {
        let n = LONG.len() - 1;
        let each = (SIZE.0 - 40.0 - (n - 1) as f32 * 5.0) / n as f32;
        for i in 0..n {
            let b = rect(20.0 + i as f32 * (each + 5.0), 16.0, each, 3.0);
            ui.g.fill(b, 1.5, white(0.24));
            let part = if i < show.part { 1.0 } else if i == show.part { time / LONG[i] } else { 0.0 };
            ui.g.fill(Rect { w: b.w * part.clamp(0.0, 1.0), ..b }, 1.5, white(0.95));
        }
    }
    ui.g.pop_move();
    ui.g.pop_move();
    ui.g.pop_layer();
    ui.g.edge(r, 24.0, 1.0, white(0.12));
    if !end || time < 1.6 {
        ui.busy = true;
    }
    app.show = show;

    // What to do with it, once it's all there.
    let there = ui.glide(id("month buttons"), if end { 1.0 } else { 0.0 }, 260.0);
    if there > 0.01 {
        let y = r.bottom() + 18.0;
        let all = [("Save picture", &icons::DOWNLOAD), ("Copy picture", &icons::PICTURE), ("Watch again", &icons::AGAIN)];
        let wide: Vec<f32> = all.iter().map(|a| ui.small_width(t(a.0), true)).collect();
        let mut x = ui.w / 2.0 - (wide.iter().sum::<f32>() + 20.0) / 2.0;
        let b = rect(0.0, y - 4.0, ui.w, 46.0);
        ui.g.push_opacity(b, there);
        ui.wall(rect(x, y, ui.w - 2.0 * x, 38.0));
        let was = ui.off;
        ui.off |= !end;
        for (n, ((words, icon), w)) in all.into_iter().zip(wide).enumerate() {
            if ui.small(id(("month", n)), t(words), Some(icon), rect(x, y, w, 38.0), n == 0, false) {
                match n {
                    0 => app.actions.push(WindowAction::SavePicture),
                    1 => app.actions.push(WindowAction::CopyPicture),
                    _ => app.show.go(0),
                }
            }
            x += w + 10.0;
        }
        ui.off = was;
        ui.g.pop_layer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(key: &str, at: &str, secs: f64) -> Listen {
        Listen { key: key.into(), title: key.into(), artist: "Somebody".into(), at_utc: at.into(), seconds: secs, fraction: 1.0, ..Default::default() }
    }

    #[test]
    fn a_day_is_what_the_clock_on_the_wall_says() {
        assert_eq!(there("2026-12-31T23:10:00Z", 0), Some(("2026-12".into(), 31, 23)));
        assert_eq!(there("2026-12-31T23:10:00Z", 3600), Some(("2027-01".into(), 1, 0)));
        assert_eq!(there("2026-03-01T02:00:00Z", -5 * 3600), Some(("2026-02".into(), 28, 21)));
        assert_eq!(there("2024-02-29T12:30:00Z", 0), Some(("2024-02".into(), 29, 12)));
        assert_eq!(there("nothing", 0), None);
    }

    #[test]
    fn a_month_adds_up() {
        // (The newest is first, the way the history has it.)
        let all = [heard("b", "2026-12-03T10:00:00Z", 200.0), heard("a", "2026-12-02T22:00:00Z", 100.0), heard("a", "2026-12-02T21:30:00Z", 100.0), heard("a", "2026-11-30T12:00:00Z", 900.0)];
        let m = Month::of(&all, "2026-12", 0);
        assert_eq!((m.seconds, m.plays, m.songs.len()), (400.0, 3, 2));
        assert_eq!((m.days[1], m.days[2], m.hours[22], m.hours[10]), (200.0, 200.0, 100.0, 200.0));
        assert_eq!(m.songs.iter().find(|h| h.song.key == "a").unwrap().plays, 2);
        // A song that was skipped right away is time, but no play.
        let mut m = m;
        m.add(&Listen { fraction: 0.1, ..heard("c", "2026-12-04T10:00:00Z", 12.0) }, 0);
        assert_eq!((m.seconds, m.plays, m.songs.len()), (412.0, 3, 2));
        // It comes back from its file the same.
        let back: Month = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!((back.seconds, back.plays, back.songs[0].song.key.as_str(), back.songs[0].plays), (412.0, 3, m.songs[0].song.key.as_str(), m.songs[0].plays));
    }
}
