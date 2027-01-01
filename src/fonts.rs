// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Fonts of people's own. Yield doesn't carry any besides the one it's written in: they bring files, or let Yield download
//! one of a few from Google Fonts (only after being told where it comes from). Each kind of text can then have its own,
//! and its size and thickness. The files are kept in the folder "fonts" with the rest of the data.

use crate::app::{App, Overlay, Settings, WindowAction, spawn};
use crate::gfx::*;
use crate::icons::{self, Icon, Part};
use crate::lang::{t, tf};
use crate::quick_fonts::{AT, QUICK};
use crate::settings::Rows;
use crate::store::DATA;
use crate::ui::{Ui, id};
use crate::{hash, net};
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;

/// What the kinds of text are called, and what belongs to them.
pub const KINDS: [(Text, &str, &str, &Icon); TEXTS] = [
    (Text::All, "All text", "Everything below that has no font of its own, buttons and settings", &icons::LETTERS),
    (Text::Titles, "Titles", "My Mix, pages and headings", &icons::TEXT_SIZE),
    (Text::Sidebar, "Sidebar", "Its buttons, and what's pinned", &icons::SIDEBAR),
    (Text::Songs, "Songs", "Names of songs, albums and playlists", &icons::NOTE),
    (Text::Details, "Artists and details", "The smaller line under a name", &icons::ARTIST),
    (Text::Player, "Player bar", "The song, who made it, and the time", &icons::TASKBAR),
    (Text::Lyrics, "Lyrics", "In the side panel, in Cinema and in the miniplayer", &icons::LYRICS),
    (Text::Covers, "Names on covers", "On mixes, playlists and genres", &icons::PICTURE),
    (Text::Mini, "Miniplayer", "The song and who made it", &icons::MINI),
];

/// The smallest and the largest, and the thinnest and the thickest, in percent.
pub const SIZES: (f64, f64, f64) = (80.0, 125.0, 5.0);
pub const THICK: (f64, f64, f64) = (50.0, 150.0, 10.0);

/// How one kind of text looks: its font ("" is the one all text has, "yield" is Yield's), and how large and thick next to
/// that.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct TextLook {
    pub font: String,
    pub size: f64,
    pub weight: f64,
}

impl Default for TextLook {
    fn default() -> Self {
        TextLook { font: String::new(), size: 100.0, weight: 100.0 }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct TextLooks {
    pub all: TextLook,
    pub titles: TextLook,
    pub sidebar: TextLook,
    pub songs: TextLook,
    pub details: TextLook,
    pub player: TextLook,
    pub lyrics: TextLook,
    pub covers: TextLook,
    pub mini: TextLook,
}

impl TextLooks {
    pub fn each(&self) -> [&TextLook; TEXTS] {
        [&self.all, &self.titles, &self.sidebar, &self.songs, &self.details, &self.player, &self.lyrics, &self.covers, &self.mini]
    }

    pub fn of(&mut self, kind: Text) -> &mut TextLook {
        match kind {
            Text::Titles => &mut self.titles,
            Text::Sidebar => &mut self.sidebar,
            Text::Songs => &mut self.songs,
            Text::Details => &mut self.details,
            Text::Player => &mut self.player,
            Text::Lyrics => &mut self.lyrics,
            Text::Covers => &mut self.covers,
            Text::Mini => &mut self.mini,
            Text::All | Text::Fixed => &mut self.all,
        }
    }
}

/// A font somebody has: "google/Nunito" from the quick downloads, or "own/poppins" for files they brought.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct OwnFont {
    pub id: String,
    pub name: String,
    pub files: Vec<FontFile>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FontFile {
    pub file: String,
    pub weight: u16,
    /// All weights are in it.
    pub variable: bool,
    /// How high its small letters are, next to its size.
    pub height: f32,
}

/// One that can be downloaded.
pub struct Quick {
    pub name: &'static str,
    pub path: &'static str,
    pub bytes: u32,
    pub sha256: &'static str,
    pub about: &'static str,
    /// Its name in its own letters, around 0, 0.
    pub look: &'static str,
}

impl Quick {
    pub fn id(&self) -> String {
        format!("google/{}", self.name)
    }

    fn url(&self) -> String {
        format!("https://raw.githubusercontent.com/google/fonts/{AT}/ofl/{}", net::escape(self.path).replace("%2F", "/"))
    }

    fn license(&self) -> String {
        format!("https://github.com/google/fonts/blob/{AT}/ofl/{}/OFL.txt", self.path.split('/').next().unwrap_or(""))
    }

    fn size(&self) -> String {
        format!("{} KB", self.bytes.div_ceil(1000))
    }
}

pub fn folder() -> PathBuf {
    DATA.join("fonts")
}

// ---------------------------------------------------------------- what texts are written in

/// How high small letters are in Yield's font, next to its size.
const HEIGHT: f32 = 0.5;

fn family(f: &OwnFont) -> Family {
    let high = f.files.iter().map(|f| f.height).find(|h| *h > 0.0).unwrap_or(HEIGHT);
    // (Not all the way: a font is allowed to look small.)
    let files: Vec<_> = f.files.iter().map(|x| (folder().join(&x.file), x.weight, x.variable)).collect();
    let mut h = DefaultHasher::new();
    (&f.id, &files).hash(&mut h);
    Family { id: f.id.clone(), key: h.finish(), files, fit: (HEIGHT / high).powf(0.6).clamp(0.85, 1.3) }
}

fn worn(font: Option<Rc<Family>>, size: f64, weight: f64) -> Worn {
    let (size, weight) = (size.clamp(60.0, 160.0) as f32 / 100.0, weight.clamp(30.0, 200.0) as f32 / 100.0);
    if font.is_none() && size == 1.0 && weight == 1.0 {
        return Worn::default();
    }
    let mut h = DefaultHasher::new();
    if let Some(f) = &font {
        (f.key, f.fit.to_bits()).hash(&mut h);
    }
    (size.to_bits(), weight.to_bits()).hash(&mut h);
    Worn { font, size, weight, key: h.finish() | 1 }
}

/// What every kind of text is written in with these settings.
pub fn dress(looks: &TextLooks, own: &[OwnFont]) -> Dress {
    let find = |id: &str| own.iter().find(|f| f.id == id).map(|f| Rc::new(family(f)));
    let kinds = looks.each().map(|l| {
        let all = std::ptr::eq(l, &looks.all);
        let id = if l.font.is_empty() { &looks.all.font } else { &l.font };
        let by = |part: f64, of: f64| if all { part } else { part * of / 100.0 };
        worn(find(id), by(l.size, looks.all.size), by(l.weight, looks.all.weight))
    });
    let mut h = DefaultHasher::new();
    kinds.iter().for_each(|k| k.key.hash(&mut h));
    let key = if kinds.iter().all(|k| k.key == 0) { 0 } else { h.finish() };
    Dress { kinds, key }
}

/// All text in one font, to show it. None is Yield's.
pub fn sample(font: Option<&OwnFont>) -> Rc<Dress> {
    let one = worn(font.map(|f| Rc::new(family(f))), 100.0, 100.0);
    Rc::new(Dress { key: one.key, kinds: std::array::from_fn(|_| one.clone()) })
}

// ---------------------------------------------------------------- reading a font file

/// What a file says about its font.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub weight: u16,
    pub variable: bool,
    pub slanted: bool,
    pub height: f32,
}

fn number(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize)
}

fn long(b: &[u8], at: usize) -> Option<usize> {
    Some((number(b, at)? << 16) + number(b, at + 2)?)
}

/// Reads what's needed out of a TrueType or OpenType file, or the first one of a collection. None if it isn't one.
pub fn read(b: &[u8]) -> Option<Found> {
    let start = if b.starts_with(b"ttcf") { long(b, 12)? } else { 0 };
    let kind = b.get(start..start + 4)?;
    if ![&[0, 1, 0, 0][..], b"OTTO", b"true"].contains(&kind) {
        return None;
    }
    let table = |tag: &[u8; 4]| -> Option<&[u8]> {
        let one = (0..number(b, start + 4)?.min(200)).map(|i| start + 12 + 16 * i).find(|at| b.get(*at..at + 4) == Some(tag))?;
        let from = long(b, one + 8)?;
        b.get(from..from.checked_add(long(b, one + 12)?)?)
    };
    // It has letters, and says which is which.
    table(b"cmap")?;
    table(b"glyf").or(table(b"CFF ")).or(table(b"CFF2"))?;
    let names = table(b"name")?;
    let texts = number(names, 4)?;
    let mut name: Option<(usize, String)> = None;
    for i in 0..number(names, 2)?.min(2000) {
        let at = 6 + 12 * i;
        let (platform, language, what) = (number(names, at)?, number(names, at + 4)?, number(names, at + 6)?);
        // The family's name: the one for all of its weights (16), if it has one, and in English, if it's in several.
        let worth = match what { 16 => 4, 1 => 2, _ => continue } + usize::from(platform == 3 && language == 0x409);
        if name.as_ref().is_some_and(|n| n.0 >= worth) {
            continue;
        }
        let from = texts + number(names, at + 10)?;
        let Some(raw) = names.get(from..from + number(names, at + 8)?) else { continue };
        let text = if platform == 1 { raw.iter().map(|c| *c as char).collect::<String>() } else { String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) };
        let text: String = text.chars().filter(|c| !c.is_control() && !('\u{200B}'..='\u{206F}').contains(c)).take(60).collect();
        if !text.trim().is_empty() {
            name = Some((worth, text.trim().to_string()));
        }
    }
    let units = number(table(b"head")?, 18)?.max(1);
    let os2 = table(b"OS/2");
    let high = os2.filter(|o| number(o, 0).is_some_and(|v| v >= 2)).and_then(|o| number(o, 86)).filter(|h| *h < 0x8000).unwrap_or(0);
    Some(Found {
        name: name?.1,
        weight: os2.and_then(|o| number(o, 4)).filter(|w| (1..=1000).contains(w)).unwrap_or(400) as u16,
        variable: table(b"fvar").is_some_and(|f| f.windows(4).any(|w| w == b"wght")),
        slanted: os2.and_then(|o| number(o, 62)).is_some_and(|s| s & 1 == 1),
        height: (high as f32 / units as f32).clamp(0.0, 1.0),
    })
}

/// The largest file that's taken.
const MOST: u64 = 40 << 20;

/// Keeps a font's file in the folder, called after what's in it.
fn keep(bytes: &[u8]) -> Option<(Found, FontFile)> {
    let found = read(bytes)?;
    let name: String = hash::sha256(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect();
    let file = format!("{name}.{}", if bytes.starts_with(b"OTTO") { "otf" } else if bytes.starts_with(b"ttcf") { "ttc" } else { "ttf" });
    std::fs::create_dir_all(folder()).ok()?;
    let path = folder().join(&file);
    if std::fs::metadata(&path).map_or(true, |m| m.len() != bytes.len() as u64) {
        std::fs::write(path, bytes).ok()?;
    }
    let kept = FontFile { file, weight: found.weight, variable: found.variable, height: found.height };
    Some((found, kept))
}

/// Whether a file is one, going by its name.
pub fn is_font(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Files that belong together become one font. What was there under that name stays, unless it's of the same weight.
fn gather(own: &mut Vec<OwnFont>, all: Vec<(Found, FontFile)>) -> Vec<String> {
    let mut ids: Vec<String> = vec![];
    // (The upright ones: a slanted one only counts where there's nothing else.)
    let upright: Vec<String> = all.iter().filter(|f| !f.0.slanted).map(|f| f.0.name.clone()).collect();
    for (found, file) in all {
        let id = format!("own/{}", found.name.to_lowercase());
        let known = own.iter().position(|f| f.id == id);
        if found.slanted && (known.is_some() || upright.contains(&found.name)) {
            if let Some(n) = known.filter(|_| !ids.contains(&id)) {
                ids.push(own[n].id.clone());
            }
            continue;
        }
        let n = known.unwrap_or_else(|| {
            own.push(OwnFont { id: id.clone(), name: found.name.clone(), files: vec![] });
            own.len() - 1
        });
        let files = &mut own[n].files;
        files.retain(|f| f.variable == file.variable && (f.weight != file.weight || file.variable && f.file != file.file));
        if file.variable {
            files.clear();
        }
        files.push(file);
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

impl App {
    /// What all texts are written in now.
    pub fn dress(&mut self) -> Rc<Dress> {
        match &self.dressed {
            Some(d) if d.0 == self.set.text_looks && d.1 == self.set.own_fonts => d.2.clone(),
            _ => {
                let new = Rc::new(dress(&self.set.text_looks, &self.set.own_fonts));
                self.broken.clear(); // (where names on covers go on: that depends on how wide they are)
                self.dressed = Some((self.set.text_looks.clone(), self.set.own_fonts.clone(), new.clone()));
                new
            }
        }
    }

    /// Files somebody picked or dropped here.
    pub fn take_fonts(&mut self, paths: Vec<String>) {
        let read = move || {
            let small = |p: &String| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MOST);
            paths.iter().take(64).filter(|p| small(p)).filter_map(|p| keep(&std::fs::read(p).ok()?)).collect::<Vec<_>>()
        };
        spawn(read, |app, found| {
            if found.is_empty() {
                return app.tell(t("There's no font in there that Yield can use"));
            }
            let ids = gather(&mut app.set.own_fonts, found);
            app.save_settings();
            app.fonts_came(&ids);
        });
    }

    /// Downloads one of the quick ones. (The page asks first, and says where it comes from.)
    pub fn download_font(&mut self, n: usize) {
        let Some(q) = QUICK.get(n).filter(|_| self.font_coming.is_none()) else { return };
        self.font_coming = Some(n);
        let get = || -> net::Result<(Found, FontFile)> {
            let bytes = net::get_bytes(&q.url(), &[])?;
            let is: String = hash::sha256(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            if is != q.sha256 {
                return net::other("it isn't the file it should be");
            }
            keep(&bytes).map_or_else(|| net::other("it couldn't be kept"), Ok)
        };
        spawn(get, move |app, found| {
            app.font_coming = None;
            match found {
                Ok((_, file)) => {
                    app.set.own_fonts.retain(|f| f.id != q.id());
                    app.set.own_fonts.push(OwnFont { id: q.id(), name: q.name.into(), files: vec![file] });
                    app.save_settings();
                    app.fonts_came(&[q.id()]);
                }
                Err(e) => app.fail_by(&tf("{0} couldn't be downloaded", &[&q.name]), &e),
            }
        });
    }

    fn fonts_came(&mut self, ids: &[String]) {
        let names: Vec<(String, String)> = self.set.own_fonts.iter().filter(|f| ids.contains(&f.id)).map(|f| (f.id.clone(), f.name.clone())).collect();
        match &names[..] {
            [] => {}
            [(id, name)] => {
                let id = id.clone();
                if self.set.text_looks.all.font != id {
                    self.offer(&tf("“{0}” is here. Click to use it for all text", &[name]), move |a| {
                        a.set.text_looks.all.font = id;
                        a.save_settings();
                    });
                }
            }
            _ => self.done(&tf("{0} fonts are here", &[&names.len()])),
        }
    }

    /// Takes one away. What was written in it gets Yield's again. (Its files go with the next start: until then a click
    /// brings it back.)
    pub fn drop_font(&mut self, id: &str) {
        let Some(at) = self.set.own_fonts.iter().position(|f| f.id == id) else { return };
        let (looks, font) = (self.set.text_looks.clone(), self.set.own_fonts.remove(at));
        for (kind, ..) in KINDS {
            let look = self.set.text_looks.of(kind);
            if look.font == id {
                look.font.clear();
            }
        }
        let files: Vec<String> = font.files.iter().map(|f| f.file.clone()).filter(|f| !self.set.own_fonts.iter().any(|o| o.files.iter().any(|x| x.file == *f))).collect();
        self.set.fonts_gone.extend(files.iter().cloned());
        self.save_settings();
        self.offer(&tf("“{0}” is gone. Click to bring it back", &[&font.name]), move |a| {
            a.set.fonts_gone.retain(|f| !files.contains(f));
            a.set.own_fonts.insert(at.min(a.set.own_fonts.len()), font);
            a.set.text_looks = looks;
            a.save_settings();
        });
    }
}

/// The files of fonts that were taken away go once nothing has them open any more: at the start.
pub fn clear_gone(set: &mut Settings) {
    for f in std::mem::take(&mut set.fonts_gone) {
        let used = set.own_fonts.iter().any(|o| o.files.iter().any(|x| x.file == f));
        if !used && !f.contains(['/', '\\', ':']) && is_font(&f) {
            let _ = std::fs::remove_file(folder().join(f));
        }
    }
}

// ---------------------------------------------------------------- the page in Settings

/// What a font is called on its button. One that a config wants and that isn't here says so.
pub fn name_of(set: &Settings, id: &str) -> String {
    match set.own_fonts.iter().find(|f| f.id == id) {
        Some(f) => f.name.clone(),
        None if id.is_empty() || id == "yield" => t("Yield's").to_string(),
        None => tf("{0}, not here yet", &[&id.split_once('/').map_or(id, |i| i.1)]),
    }
}

/// Draws in one of the fonts, whatever is on.
pub fn in_font<T>(ui: &mut Ui, font: Option<&OwnFont>, f: impl FnOnce(&mut Ui) -> T) -> T {
    let was = ui.g.wear(&sample(font));
    let out = f(ui);
    ui.g.wear(&was);
    out
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    let mut hit = false;
    r.part("window");
    r.label(ui, "Your fonts");
    r.card(ui);
    hit |= mine(app, ui, r, &mut s);

    for (n, (kind, name, about, icon)) in KINDS.into_iter().enumerate() {
        r.part(match kind {
            Text::Songs | Text::Details => "songs",
            Text::Player => "player",
            Text::Lyrics => "lyrics",
            Text::Covers => "covers",
            Text::Mini => "mini",
            _ => "window",
        });
        if n == 0 {
            r.label(ui, "Fonts by type of text");
            r.card(ui);
        }
        hit |= r.font(app, ui, kind, icon, name, about, &mut s);
    }

    r.part("window");
    r.label(ui, "Quick downloads");
    r.card(ui);
    quick(app, ui, r, &s);

    r.card(ui);
    let changed = s.text_looks != TextLooks::default();
    if r.only(ui, changed).sure(ui, &icons::UNDO, "Reset to default", "All text goes back to how it came. Your fonts stay", (Some(&icons::UNDO), "Reset"), "Sure?") {
        s.text_looks = TextLooks::default();
        hit = true;
    }
    if hit {
        app.set = s;
        app.save_settings();
    }
}

/// The ones there are, each showing itself, and a place to bring more. A click gives it to all text.
fn mine(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    let p = ui.p;
    let mut hit = false;
    const HIGH: f32 = 112.0;
    let cell = (r.w() - 18.0) / 4.0;
    let (x, y) = (r.x(), r.y());
    let place = |n: usize| rect(x + 9.0 + (n % 4) as f32 * cell, y + 4.0 + (n / 4) as f32 * HIGH, cell, HIGH);
    let all: Vec<Option<OwnFont>> = std::iter::once(None).chain(s.own_fonts.iter().cloned().map(Some)).collect();
    ui.slide(id("own fonts"), (x, y), p.raised, false);
    let mut gone = None;
    for (n, font) in all.iter().enumerate() {
        let b = place(n);
        let key = font.as_ref().map_or("", |f| &f.id);
        let k = id(("own font", key));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let now = s.text_looks.all.font == key || key.is_empty() && !s.own_fonts.iter().any(|f| f.id == s.text_looks.all.font);
        let on = ui.glide(k ^ 1, if now { 1.0 } else { 0.0 }, 240.0);
        let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 68.0);
        ui.g.fill(c, 11.0, p.text.alpha(0.05));
        ui.g.edge(c.inset(-3.3), 14.0, 2.2, p.accent.fade(on));
        in_font(ui, font.as_ref(), |ui| {
            ui.g.text_mid("Aa", c, &Font { align: 1, ..Font::new(30.0, 600) }, p.text);
            ui.g.text(font.as_ref().map_or("Yield's", |f| &f.name), rect(b.x + 11.0, b.y + 85.0, cell - 24.0, 18.0), &Font::new(12.5, 600), p.text);
        });
        let mut dropped = false;
        if font.is_some() && ui.inside(&b) {
            // A small cross to take it away.
            let c = rect(c.right() - 14.0, c.y - 4.0, 18.0, 18.0);
            ui.g.circle(c.mid().0, c.mid().1, 9.0, p.floor);
            dropped = ui.icon_button(k ^ 7, &icons::CLOSE, c, 8.0, t("Remove"), false);
        }
        if dropped {
            gone = Some(key.to_string());
        } else if got.clicked && !now {
            s.text_looks.all.font = key.into();
            hit = true;
        }
    }
    let b = place(all.len());
    let k = id("bring fonts");
    let got = ui.press(k, b);
    ui.light(k, b, 14.0, got.hover);
    ui.slide_end();
    let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 68.0);
    ui.g.fill(c, 11.0, p.text.alpha(0.05));
    ui.g.edge(c, 11.0, 1.2, p.text.alpha(0.2));
    ui.g.icon(&icons::ADD, c, 17.0, p.text.alpha(0.85));
    ui.g.text(t("Bring your own"), rect(b.x + 11.0, b.y + 85.0, cell - 24.0, 18.0), &Font::new(12.5, 600), p.text);
    if got.clicked {
        app.actions.push(WindowAction::PickFont);
    }
    r.go((all.len() + 1).div_ceil(4) as f32 * HIGH + 6.0);
    r.line(ui, 16.0);
    r.words(ui, t("TTF and OTF files, several at once for all weights of a font. You can also drop them anywhere on Yield."), 21.0, 11.0, p.subtle);
    r.go(10.0);
    if let Some(gone) = gone {
        app.set = s.clone();
        app.drop_font(&gone);
        *s = app.set.clone();
    }
    hit
}

/// The ones that can be downloaded, each with its name as it looks. A click asks first.
fn quick(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &Settings) {
    let p = ui.p;
    r.words(ui, t("Not a part of Yield: these come from Google Fonts, and only when you say so. They're free, under the SIL Open Font License."), 21.0, 11.0, p.subtle);
    r.go(6.0);
    const HIGH: f32 = 104.0;
    let cell = (r.w() - 18.0) / 4.0;
    let (x, y) = (r.x(), r.y());
    let small = Font::new(12.0, 500);
    // How large each file is, where there's room for it. (In some languages most of the words are too long for that: then none has it.)
    let about = |q: &Quick| format!("{} · {}", t(q.about), q.size());
    let fits: Vec<bool> = QUICK.iter().map(|q| ui.g.measure(&about(q), &small, 0.0).0 <= cell - 40.0).collect();
    let sizes = fits.iter().filter(|f| **f).count() > QUICK.len() * 3 / 4;
    ui.slide(id("quick fonts"), (x, y), p.raised, false);
    for (n, q) in QUICK.iter().enumerate() {
        let b = rect(x + 9.0 + (n % 4) as f32 * cell, y + (n / 4) as f32 * HIGH, cell, HIGH);
        let k = id(("quick font", n));
        let got = ui.press(k, b);
        let here = s.own_fonts.iter().any(|f| f.id == q.id());
        let coming = app.font_coming == Some(n);
        ui.light(k, b, 14.0, got.hover);
        let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 60.0);
        ui.g.fill(c, 11.0, p.text.alpha(0.05));
        let lit = ui.glide(k ^ 1, if got.hover || here { 1.0 } else { 0.0 }, 180.0);
        let ink = p.sheet.alpha(1.0).mix(p.text.alpha(1.0), 0.72 + 0.28 * lit);
        let wide = (cell - 18.0 - 14.0) / 118.0;
        lettering(ui, q, c.mid(), wide.min(1.0), ink);
        let words = if here { t("In your fonts").to_string() } else if sizes && fits[n] { about(q) } else { t(q.about).to_string() };
        ui.g.text(&words, rect(b.x + 11.0, b.y + 76.0, cell - 40.0, 18.0), &small, p.subtle);
        let mark = rect(b.right() - 30.0, b.y + 76.0, 18.0, 18.0);
        if coming {
            ui.spinner(mark.mid().0, mark.mid().1, 6.0, p.text);
        } else {
            ui.morph(k ^ 2, if here { &icons::CHECK } else { &icons::DOWNLOAD }, mark, 11.0, if here { p.accent } else { p.subtle.mix(p.text, lit) });
        }
        if got.clicked && !here && !coming {
            app.font_ask = Some(n);
        }
    }
    ui.slide_end();
    r.go(QUICK.len().div_ceil(4) as f32 * HIGH + 6.0);
}

/// A font's name in its own letters, with its middle at `at`.
fn lettering(ui: &mut Ui, q: &Quick, (x, y): (f32, f32), k: f32, c: Color) {
    let part = Part { path: q.look, pen: 0.0, round: true, winding: true, color: None, solid: 1.0, cut: false };
    // (Drawn like an icon, whose middle is at 12, 12.)
    ui.g.parts(&[part], rect(x + 12.0 * k, y + 12.0 * k, 0.0, 0.0), 24.0 / 1.25 * k, c, true, 1.0, 0.0);
}

/// Before anything is downloaded: what it is, where it comes from, and what that means. It lies over the settings.
pub fn notice(app: &mut App, ui: &mut Ui, under: Rect) {
    let asks = app.font_ask.is_some();
    if let Some(n) = app.font_ask {
        app.font_asked = n;
    }
    let v = ui.glide(id("font notice"), if asks { 1.0 } else { 0.0 }, 220.0);
    if v <= 0.0 && !asks {
        return;
    }
    let Some(q) = QUICK.get(app.font_asked) else { return };
    let p = ui.p;
    let was = std::mem::replace(&mut ui.off, !asks);
    if asks {
        ui.wall(under);
        if ui.hit(id("font notice out"), under).clicked {
            app.font_ask = None;
        }
    }
    ui.g.push_opacity(under, v);
    ui.g.fill(under, 18.0, Color::rgb(0.0, 0.0, 0.0).alpha(if p.light { 0.3 } else { 0.62 }));
    let w = 470.0f32.min(under.w - 40.0);
    let f = Font { line: 19.0, ..Font::new(13.5, 500) }.wrap(0);
    let about = t("This font isn't a part of Yield. It's downloaded from Google's collection on GitHub, which sees your internet address then, like any website you open. Yield checks that it's exactly the file it knows, and keeps it only on this PC.");
    let high = ui.g.measure(about, &f, w - 56.0).1;
    let tall = 24.0 + 72.0 + 16.0 + 28.0 + 8.0 + high + 16.0 + 3.0 * 24.0 + 22.0 + 38.0 + 22.0;
    let r = under.center(w, tall).shift(0.0, 14.0 * (1.0 - v));
    ui.g.shadow(r, 18.0, 40.0, 14.0, 0.5);
    ui.g.fill(r, 18.0, p.floor.alpha(1.0));
    ui.g.edge(r, 18.0, 1.0, p.text.alpha(0.1));
    if asks {
        ui.wall(r);
        ui.hit(id("font notice"), r);
    }
    let c = rect(r.x + 24.0, r.y + 24.0, r.w - 48.0, 72.0);
    ui.g.fill(c, 13.0, p.text.alpha(0.06));
    lettering(ui, q, c.mid(), 1.9, p.floor.alpha(1.0).mix(p.text.alpha(1.0), 0.97));
    let (x, mut y) = (r.x + 28.0, c.bottom() + 16.0);
    ui.g.text(&tf("Download {0}?", &[&q.name]), rect(x, y, w - 56.0, 30.0), &Font { display: true, ..Font::new(20.0, 700) }, p.text);
    y += 36.0;
    ui.g.text(about, rect(x, y, w - 56.0, high + 4.0), &f, p.subtle);
    y += high + 16.0;
    let small = Font::new(13.0, 500);
    let link = Font::new(13.0, 600);
    for (name, value, to) in [("From", "github.com/google/fonts".to_string(), Some("https://github.com/google/fonts".to_string())), ("File", format!("{} · {}", q.path.rsplit('/').next().unwrap_or(""), q.size()), None), ("License", "SIL Open Font License 1.1".to_string(), Some(q.license()))] {
        ui.g.text(t(name), rect(x, y, 90.0, 20.0), &small, p.faint);
        let b = rect(x + 92.0, y, ui.g.measure(&value, &link, 0.0).0.min(w - 150.0), 20.0);
        ui.g.text(&value, rect(b.x, b.y, w - 148.0, 20.0), if to.is_some() { &link } else { &small }, p.text);
        if let Some(to) = to {
            let got = ui.press(id(("font notice", name)), b);
            if got.hover {
                ui.g.fill(rect(b.x, b.y + 18.0, b.w, 1.0), 0.0, p.text);
            }
            if got.clicked {
                crate::win::open(&to);
            }
        }
        y += 24.0;
    }
    let y = r.bottom() - 22.0 - 38.0;
    let (yes, no) = (ui.pill_width(t("Download"), true).max(130.0), ui.pill_width(t("Cancel"), false).max(100.0));
    if ui.pill(id("font download"), t("Download"), Some(&icons::DOWNLOAD), rect(r.right() - 24.0 - yes, y, yes, 38.0), true) {
        app.download_font(app.font_asked);
        app.font_ask = None;
    }
    if ui.pill(id("font cancel"), t("Cancel"), None, rect(r.right() - 24.0 - yes - 10.0 - no, y, no, 38.0), false) {
        app.font_ask = None;
    }
    ui.g.pop_layer();
    ui.off = was;
}

/// A config was put on that has fonts which aren't here: says so, and where to get them.
pub fn say_missing(app: &mut App) {
    let mut names: Vec<String> = vec![];
    for l in app.set.text_looks.each() {
        let known = l.font.is_empty() || l.font == "yield" || app.set.own_fonts.iter().any(|f| f.id == l.font);
        let name = l.font.split_once('/').map_or("", |i| i.1).to_string();
        if !known && !names.contains(&name) {
            names.push(name);
        }
    }
    if !names.is_empty() {
        app.offer(&tf("This config uses fonts you don't have: {0}. Click to see them", &[&names.join(", ")]), |a| (a.overlay, a.settings_page) = (Overlay::Settings, "fonts".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font file with a name, and nothing in it: `slanted`, `variable`.
    fn made(names: &[(u16, &str)], weight: u16, slanted: bool, variable: bool) -> Vec<u8> {
        let two = |v: u16| v.to_be_bytes();
        let four = |v: u32| v.to_be_bytes();
        let mut texts = vec![];
        let mut name = [two(0), two(names.len() as u16), two(6 + 12 * names.len() as u16)].concat();
        for (what, text) in names {
            let raw: Vec<u8> = text.encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
            name.extend([two(3), two(1), two(0x409), two(*what), two(raw.len() as u16), two(texts.len() as u16)].concat());
            texts.extend(raw);
        }
        name.extend(texts);
        let mut os2 = vec![0u8; 96];
        os2[0..2].copy_from_slice(&two(4));
        os2[4..6].copy_from_slice(&two(weight));
        os2[62..64].copy_from_slice(&two(u16::from(slanted)));
        os2[86..88].copy_from_slice(&two(480));
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&two(1000));
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"OS/2", os2), (b"cmap", vec![0; 4]), (b"glyf", vec![0; 4]), (b"head", head), (b"name", name)];
        if variable {
            tables.push((b"fvar", b"\0\x01\0\0wght".to_vec()));
        }
        let mut out = [&[0, 1, 0, 0][..], &two(tables.len() as u16), &[0; 6]].concat();
        let mut at = 12 + 16 * tables.len();
        for (tag, t) in &tables {
            out.extend([&tag[..], &four(0), &four(at as u32), &four(t.len() as u32)].concat());
            at += t.len();
        }
        tables.iter().for_each(|t| out.extend(&t.1));
        out
    }

    #[test]
    fn it_reads_what_a_font_says() {
        let f = read(&made(&[(1, "Poppins Medium"), (16, "Poppins")], 500, false, false)).unwrap();
        assert_eq!((f.name.as_str(), f.weight, f.variable, f.slanted, f.height), ("Poppins", 500, false, false, 0.48));
        assert!(read(&made(&[(1, "Nunito")], 400, true, true)).is_some_and(|f| f.variable && f.slanted && f.name == "Nunito"));
        for no in [&b""[..], b"\0\x01\0\0", b"wOFF1234567890", b"MZ not a font at all", b"ttcf\0\0\0\0\0\0\0\x01\xff\xff\xff\xff"] {
            assert_eq!(read(no), None);
        }
        // Files that broke on the way: read or not, nothing worse happens.
        let whole = made(&[(1, "Poppins Medium"), (16, "Poppins")], 500, false, true);
        let mut seed = 5u64;
        let mut dice = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        for _ in 0..20_000 {
            let mut b = whole.clone();
            for _ in 0..1 + dice(4) {
                let at = dice(b.len());
                b[at] = dice(256) as u8;
            }
            b.truncate(1 + dice(b.len()));
            let _ = read(&b);
        }
    }

    #[test]
    fn files_that_belong_together_are_one_font() {
        let of = |name: &str, weight: u16, slanted: bool, variable: bool| (Found { name: name.into(), weight, variable, slanted, height: 0.5 }, FontFile { file: format!("{name}{weight}{slanted}{variable}.ttf"), weight, variable, height: 0.5 });
        let mut own = vec![];
        let ids = gather(&mut own, vec![of("Poppins", 400, false, false), of("Poppins", 700, false, false), of("Poppins", 400, true, false), of("Lora", 400, true, false)]);
        assert_eq!(ids, ["own/poppins", "own/lora"]);
        assert_eq!(own[0].files.iter().map(|f| f.weight).collect::<Vec<_>>(), [400, 700]);
        assert_eq!(own[1].files.len(), 1); // (there's only a slanted one)
        // Another weight goes along; the same one takes its place; one file with all of them is enough.
        gather(&mut own, vec![of("Poppins", 500, false, false), of("Poppins", 700, false, false)]);
        assert_eq!(own[0].files.iter().map(|f| f.weight).collect::<Vec<_>>(), [400, 500, 700]);
        gather(&mut own, vec![of("Poppins", 400, false, true)]);
        assert!(own[0].files.len() == 1 && own[0].files[0].variable && own.len() == 2);
    }

    #[test]
    fn untouched_is_how_it_comes() {
        let mut s = Settings::default();
        let d = dress(&s.text_looks, &s.own_fonts);
        assert!(d.key == 0 && d.kinds.iter().all(|k| k.key == 0) && d.of(&Font::heading(20.0)).is_none() && d.wide(&Font::heading(20.0)) == 1.16);
        // One for all, another for the lyrics, and Yield's for the sidebar.
        s.own_fonts = ["own/a", "own/b"].map(|id| OwnFont { id: id.into(), name: id.into(), files: vec![FontFile { height: 0.4, ..Default::default() }] }).to_vec();
        s.text_looks.all = TextLook { font: "own/a".into(), size: 110.0, weight: 100.0 };
        (s.text_looks.lyrics.font, s.text_looks.sidebar.font, s.text_looks.songs.size) = ("own/b".into(), "yield".into(), 50.0);
        let d = dress(&s.text_looks, &s.own_fonts);
        let of = |f: Font| d.of(&f).map(|w| (w.font.as_ref().map(|f| f.id.clone()), (w.size * 100.0).round()));
        let f = Font::new(14.0, 500);
        assert_eq!(of(f), Some((Some("own/a".into()), 110.0)));
        assert_eq!(of(Font::heading(20.0)), Some((Some("own/a".into()), 110.0)));
        assert_eq!(of(f.of(Text::Lyrics)), Some((Some("own/b".into()), 110.0)));
        assert_eq!(of(f.of(Text::Sidebar)), Some((None, 110.0)));
        assert_eq!(of(f.of(Text::Songs)).map(|x| x.1), Some(60.0)); // (not smaller than can be read)
        assert_eq!((of(f.of(Text::Fixed)), of(Font { icons: true, ..f })), (None, None));
        assert_eq!((d.wide(&Font::heading(20.0)), d.wide(&Font { stretch: 1.2, ..f.of(Text::Sidebar) })), (1.0, 1.2));
        assert!(d.kinds[0].font.as_ref().is_some_and(|f| f.fit > 1.1 && f.fit <= 1.3));
        // A font that isn't here is Yield's.
        s.text_looks.titles.font = "google/Nobody".into();
        assert!(dress(&s.text_looks, &s.own_fonts).kinds[1].font.is_none());
    }

    #[test]
    fn the_quick_ones_are_told_apart_and_have_an_address() {
        assert!(QUICK.iter().enumerate().all(|(n, q)| QUICK[..n].iter().all(|o| o.name != q.name && o.sha256 != q.sha256)));
        assert!(QUICK.iter().all(|q| q.sha256.len() == 64 && q.look.starts_with('M') && q.bytes > 10_000 && !q.url().contains('[') && q.url().contains("/ofl/")));
        assert_eq!(QUICK[2].url(), format!("https://raw.githubusercontent.com/google/fonts/{AT}/ofl/nunito/Nunito%5Bwght%5D.ttf"));
    }

    /// Each of them, over the internet: `cargo test real_fonts -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_fonts() {
        for q in &QUICK {
            let b = net::get_bytes(&q.url(), &[]).unwrap();
            let is: String = hash::sha256(&b).iter().map(|b| format!("{b:02x}")).collect();
            let f = read(&b).unwrap();
            println!("{}: {:?}", q.name, f);
            assert!(is == q.sha256 && b.len() == q.bytes as usize && f.name == q.name && !f.slanted);
        }
    }
}
