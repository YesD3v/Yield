// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Settings: the pages on the left, and a page's settings in cards.

use crate::app::{App, ColorTheme, Item, Overlay, Settings};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::{SAME, LANGUAGES, t, tf};
use crate::look;
use crate::ui::{Edit, Id, Ui, id};
use crate::{explore, links, local, lyric_view, offline, previews, store, taste as tastes};

type Page = (&'static str, &'static str, &'static str, &'static Icon, u8);

#[cfg(windows)]
const NOTICES: &str = include_str!("../THIRD-PARTY-NOTICES.txt");
#[cfg(not(windows))]
const NOTICES: &str = include_str!("../THIRD-PARTY-NOTICES-LINUX.txt");

const PAGES: [Page; 23] = [
    ("you", "You", "", &icons::ARTIST, 9),
    ("playback", "Playback", "How songs sound and how fast they go.", &icons::PLAY, 0),
    ("equalizer", "Equalizer", "Shape the sound, or pick a curve that's ready.", &icons::EQUALIZER, 0),
    ("lyrics", "Lyrics", "How lyrics look, and in which language.", &icons::LYRICS, 0),
    ("shortcuts", "Shortcuts", "Click the keys to change them. With the globe on, they also work while another app or a game is in front.", &icons::KEYBOARD, 0),
    ("mini", "Miniplayer", "The small player that floats over your other windows.", &icons::MINI, 0),
    ("appearance", "Appearance", "Choose the overall appearance of the app.", &icons::PALETTE, 1),
    ("sidebar", "Sidebar", "Its buttons, their order, and how wide it is.", &icons::SIDEBAR, 1),
    ("bar", "Player bar", "How big the bar at the bottom is, and how it shows where the song is.", &icons::TASKBAR, 1),
    ("icons", "Icons", "Icon sets and your own icons, how big, how thick and in which colors, and Yield's logo.", &icons::GRID, 1),
    ("fonts", "Fonts", "A font for every kind of text: bring your own, or download one.", &icons::LETTERS, 1),
    ("covers", "Covers", "How mixes, playlists and genres are drawn.", &icons::PICTURE, 1),
    ("config", "Config", "All of your settings in one: save them, share them, or use somebody else's. Your music, accounts and folders are never in it.", &icons::DOCS, 1),
    ("taste", "Recommendations", "How Yield picks music for you: Home, Explore, mixes, radio and what plays next.", &icons::SPARK, 2),
    ("local", "Your files", "Play music you already have on this PC.", &icons::FOLDER, 2),
    ("import", "Import", "Bring in a playlist, album or song: copy its share link in another app and paste it here.", &icons::LINK, 2),
    ("discord", "Discord", "Let friends see what you're listening to.", &icons::DISCORD, 2),
    ("sync", "Device Sync", "Keep your devices alike, and control one from the other.", &icons::PHONE, 3),
    ("carry", "Your data", "Take your library, history and settings to another device, or keep them in a file.", &icons::CARRY, 3),
    ("connection", "Connection", "How Yield reaches YouTube and everybody else.", &icons::GLOBE, 3),
    ("storage", "Storage", "What Yield keeps on this PC.", &icons::STORAGE, 3),
    ("check", "Check for problems", "Tries everything Yield needs, and says what helps.", &icons::CHECKS, 3),
    ("about", "About", "Your version, updates, and what Yield is made of.", &icons::ABOUT, 3),
];
const GROUPS: [&str; 4] = ["Player", "Interface", "Music", "Application"];

/// What the search finds: (page, name, other words for it).
const FINDS: [(&str, &str, &str); 89] = [
    ("you", "Your listening", "stats top artists songs hours played wrapped styles favorite album"),
    ("you", "Your month", "wrapped recap monthly share picture story show"),
    ("playback", "Speed", "faster slower tempo"),
    ("playback", "Slowed, nightcore", "reverb style edit sped up"),
    ("playback", "Pitch", "higher lower semitones key follows speed record"),
    ("playback", "Reverb", "room hall echo space"),
    ("playback", "Just for this song", "own speed equalizer remember per song"),
    ("playback", "Same loudness for every song", "normalize volume level quiet loud lufs replaygain"),
    ("playback", "Speakers and headphones", "output device play on bluetooth headset"),
    ("playback", "Pause when headphones are unplugged", "disconnect resume bluetooth"),
    ("playback", "8D audio", "spatial surround headphones orbit circle"),
    ("playback", "Music quality", "opus aac data saver bitrate kbps"),
    ("playback", "Lossless", "flac alac wav hi-res hifi quality bit perfect own files"),
    ("playback", "What a double-click does", "click play next queue"),
    ("about", "Updates", "update newer version check automatic download"),
    ("equalizer", "Equalizer", "eq bass treble bands presets boost"),
    ("equalizer", "Bass booster", "low deep subwoofer boost more"),
    ("playback", "Effects", "underwater next door mall rain vinyl record cassette radio lofi karaoke concert muffled"),
    ("equalizer", "Save a curve", "own preset custom equalizer"),
    ("lyrics", "Lyrics timing", "sync offset delay early late sooner later nudge"),
    ("lyrics", "Where lyrics come from", "source netease lrclib youtube music wrong switch"),
    ("lyrics", "Translate lyrics", "language translation"),
    ("lyrics", "Side panel lyrics", "text size spacing distance blur sidebar"),
    ("lyrics", "Cinema lyrics", "text size spacing distance blur"),
    ("shortcuts", "Keyboard shortcuts", "keys space change hotkey custom"),
    ("shortcuts", "Shortcuts in games and other apps", "global hotkey system wide everywhere"),
    ("mini", "Miniplayer", "small floating window on top opacity transparent see-through taskbar snap"),
    ("mini", "Lyrics in the miniplayer", "line words count size background pill attached bleed"),
    ("mini", "Miniplayer presets", "legacy lyrics basic style look"),
    ("playback", "Closing the window", "quit exit tray background close button x"),
    ("mini", "Open when minimized", "automatic"),
    ("appearance", "Dark or light", "white bright night day mode theme windows"),
    ("appearance", "Language", "english français español português deutsch italiano translate"),
    ("appearance", "Look", "halftone liquid glass theme style"),
    ("appearance", "Color theme", "dynamic album cover accent custom preset background"),
    ("appearance", "Liquid glass settings", "frost frosted blur depth refraction edge light dark transparent corners radius"),
    ("appearance", "Colors from the cover", "vivid bright dark colorful saturation album dynamic background accent"),
    ("bar", "Play button circle", "pause button size ratio background white"),
    ("bar", "Buttons at the bottom right", "order move hide lyrics queue cinema miniplayer sound devices volume"),
    ("storage", "Cover and page cache", "cache memory disk limit clear"),
    ("appearance", "Tint, brightness and motion", "background fps frame rate darker"),
    ("sidebar", "Sidebar buttons", "order move reorder hide remove home library explore search open close"),
    ("sidebar", "Sidebar size", "width closed collapsed narrow wide names"),
    ("bar", "Bar size", "player bottom height bigger smaller large small"),
    ("bar", "Progress bar", "seek timeline line thickness thick thin whole bar double click skip drag"),
    ("icons", "Icon sets", "icons pack own custom change svg png solid thin pixels"),
    ("icons", "Icon size", "bigger smaller large small thickness thick thin bold sidebar"),
    ("icons", "Sidebar colors", "icons names own custom picked highlight background accent"),
    ("icons", "Player buttons", "icons shuffle previous play pause next repeat heart size thickness"),
    ("icons", "Buttons at the bottom right", "icons lyrics queue cinema miniplayer speed effects sound volume size color thickness player"),
    ("icons", "Yield's logo", "icon mark top left corner color gradient monochrome fade direction outline pixels dots cover"),
    ("fonts", "Your fonts", "font typeface letters own import ttf otf download google typography"),
    ("fonts", "Fonts by type of text", "font size thickness bold bigger smaller text titles sidebar songs artists lyrics player covers miniplayer"),
    ("covers", "Mix covers", "photo full dotted dynamic color background custom own picture name text"),
    ("covers", "Playlist covers", "presets waves dotted dynamic color name text own library"),
    ("covers", "Genre cards", "dotted dynamic color background icons names text explore"),
    ("covers", "Logo of the service on covers", "corner icon badge where it came from spotify apple music youtube soundcloud deezer"),
    ("config", "Configs", "import export share save load settings profile preset json backup yesdev liquid glass slop"),
    ("taste", "Familiar or new", "algorithm recommendations discover mix known fresh taste"),
    ("taste", "Hits or deep cuts", "algorithm popular underground"),
    ("taste", "Discovery range", "algorithm similar artists reach"),
    ("taste", "Songs in a mix", "length size daily"),
    ("taste", "Explicit songs", "clean swearing"),
    ("taste", "AI music", "artificial intelligence generated suno udio label tag gray hide filter block"),
    ("taste", "Types of music", "genre style hip-hop rock pop more less never"),
    ("taste", "Not interested", "hidden blocked artist album song reset undo"),
    ("taste", "New music from artists you follow", "releases album single notification bell alert"),
    ("taste", "Recommendations are based on", "history skips liked playlists data"),
    ("taste", "Rows on Home", "hide show mixes releases recently played"),
    ("taste", "Charts", "country explore"),
    ("taste", "Keep playing", "autoplay queue ends radio"),
    ("taste", "Shuffle", "random fresh"),
    ("local", "Your own music", "local files folder mp3 flac add songs"),
    ("import", "Import a playlist", "spotify apple music youtube soundcloud deezer link"),
    ("discord", "Discord status", "rich presence rpc buttons album pause name"),
    ("sync", "Library Sync", "synchronize phone pc devices liked playlists history automatic account cloud"),
    ("sync", "Remote Control", "phone control queue connect device cast"),
    ("sync", "Appearance Sync", "theme look same on all devices"),
    ("carry", "Send everything to another device", "move transfer sync phone pc computer wifi airdrop localsend new device share data library"),
    ("carry", "Everything as a file", "export import backup restore json data library history playlists liked songs save"),
    ("connection", "Proxy", "socks5 http network internet youtube blocked country through address port password"),
    ("connection", "With a VPN", "warp cloudflare one client split tunneling sign in network blocked"),
    ("storage", "Download lyrics too", "offline words songs keep"),
    ("storage", "Downloaded songs", "offline download saved folder remove mode cache"),
    ("playback", "Crossfade", "fade blend transition between songs gapless overlap mix"),
    ("equalizer", "Separate for each device", "headphones speakers bluetooth per device own equalizer bass remember"),
    ("bar", "Waveform progress bar", "loudness wave soundcloud seek timeline"),
    ("check", "Check for problems", "help broken not working error no sound diagnose test report support troubleshoot"),
    ("about", "Stats for nerds", "bitrate codec numbers debug info version license log errors"),
];

pub fn has(page: &str) -> bool {
    PAGES.iter().any(|p| p.0 == page)
}

/// Draws the settings of a page one under the other.
pub struct Rows {
    x: f32,
    y: f32,
    w: f32,
    page: &'static str,
    card: Option<(Id, f32)>,
    rows: usize,
    n: usize,
    off: bool,
    /// The next one is marked: it takes more of the PC.
    heavy: bool,
    /// For how long the page has been open, and whether it came from further up in the list.
    since: (f64, bool),
    rising: bool,
    /// Where the page's rows are on the screen.
    view: Rect,
    /// What's drawn now is folding away: nothing in it can be used any more.
    shut: bool,
    /// Where the parts of the page start, for the preview above them.
    parts: Vec<(&'static str, f32)>,
    /// What rows that are there more than once belong to.
    within: u8,
    /// What the page's sections are called, and where they start.
    heads: Vec<(String, f32)>,
}

/// The sections of a page as they were the last time it was drawn, for the list next to it.
#[derive(Default)]
pub struct Heads {
    page: &'static str,
    all: Vec<(String, f32)>,
}

const VALUE: f32 = 70.0;
/// How long rows take to unfold.
const FOLD: f32 = 320.0;

impl Rows {
    fn key(&self, what: &str) -> Id {
        id((self.page, self.n, what, self.within))
    }

    pub fn x(&self) -> f32 {
        self.x
    }

    pub fn y(&self) -> f32 {
        self.y
    }

    pub fn w(&self) -> f32 {
        self.w
    }

    /// What's drawn from here on belongs to one of several that are alike.
    pub fn within(&mut self, which: u8) {
        self.within = which;
    }

    /// The page glides until what comes next is `under` its top.
    pub fn show_here(&self, ui: &mut Ui, under: f32) {
        let sid = Ui::scroll_id(("settings", self.page), false);
        let at = ui.scrolls.get(&sid).map_or(0.0, |s| s.at);
        ui.scroll_to(sid, at + self.y - self.view.y - under, false);
    }

    /// What comes next is about `name`: the preview above the page shows that.
    pub fn part(&mut self, name: &'static str) {
        self.parts.push((name, self.y));
    }

    /// Rows that are only there sometimes: they unfold under what decides about them, and fold away again.
    pub fn fold(&mut self, ui: &mut Ui, what: &str, on: bool, f: impl FnOnce(&mut Self, &mut Ui)) {
        let k = id((self.page, "fold", what));
        let there = ui.glide(k, if on { 1.0 } else { 0.0 }, FOLD);
        if on || there > 0.0 {
            self.unfold(ui, k ^ 1, there, on, f);
        }
    }

    /// Draws what `f` does as far as it's unfolded. While it folds away it can't be used any more.
    pub fn unfold<T>(&mut self, ui: &mut Ui, k: Id, there: f32, on: bool, f: impl FnOnce(&mut Self, &mut Ui) -> T) -> T {
        let (moving, was) = (there < 1.0, (self.shut, ui.off));
        if moving {
            self.settle(ui);
        }
        let top = self.y;
        if moving {
            let r = rect(self.x - 8.0, top, self.w + 16.0, ui.sizes.get(&k).copied().unwrap_or(0.0) * there);
            ui.clip(r);
            ui.g.push_opacity(r, there);
        }
        if !on {
            (self.shut, ui.off) = (true, true);
        }
        let out = f(self, ui);
        (self.shut, ui.off) = was;
        let high = self.y - top;
        ui.sizes.insert(k, high);
        self.y = top + high * there;
        if moving {
            self.settle(ui);
            ui.g.pop_layer();
            ui.unclip();
            // What opens at the bottom of the page is seen: the page goes on by as much as it takes.
            let over = (self.y + 14.0 - self.view.bottom()).min(top - 70.0 - self.view.y);
            if on && over > 0.0 {
                let sid = Ui::scroll_id(("settings", self.page), false);
                let at = ui.scrolls.get(&sid).map_or(0.0, |s| s.at);
                ui.scroll_to(sid, at + over, false);
            }
        }
        out
    }

    pub fn go(&mut self, by: f32) {
        self.y += by;
    }

    /// What's drawn next slides into place and fades in, a moment after what's above it, until `settle`. Cards, labels and
    /// what stands between them (previews, pictures) all do.
    pub fn rise(&mut self, ui: &mut Ui) {
        self.settle(ui);
        let late = (self.n as f64 * 0.045).min(0.3);
        let v = crate::ui::ease_out(((self.since.0 - late) / 0.46).clamp(0.0, 1.0) as f32);
        if v < 1.0 {
            ui.busy = true;
            ui.g.push_move(moved(0.0, if self.since.1 { 30.0 } else { -30.0 } * (1.0 - v)));
            ui.g.push_opacity(rect(self.x - 40.0, self.y - 60.0, self.w + 80.0, 1600.0), v);
            self.rising = true;
        }
    }

    pub fn settle(&mut self, ui: &mut Ui) {
        if std::mem::take(&mut self.rising) {
            ui.g.pop_layer();
            ui.g.pop_move();
        }
    }

    pub fn label(&mut self, ui: &mut Ui, text: &str) -> f32 {
        self.end(ui);
        self.heads.push((t(text).to_string(), self.y));
        self.rise(ui);
        let c = ui.p.subtle;
        ui.g.text(t(text), rect(self.x + 4.0, self.y + 5.0, self.w, 18.0), &Font::new(13.0, 600), c);
        self.y += 31.0;
        self.y - 26.0
    }

    /// The card the next rows are on. How high it is comes from the last time it was drawn.
    pub fn card(&mut self, ui: &mut Ui) {
        self.end(ui);
        self.n += 1;
        self.rise(ui);
        let k = self.key("card");
        let h = ui.sizes.get(&k).copied().unwrap_or(0.0);
        if h > 0.0 {
            let (p, r) = (ui.p, rect(self.x, self.y, self.w, h));
            ui.plate(r, 16.0, p.card);
        }
        self.card = Some((k, self.y));
        self.y += 5.0;
        self.rows = 0;
    }

    pub fn end(&mut self, ui: &mut Ui) {
        self.settle(ui);
        self.close(ui);
        self.rise(ui);
    }

    fn close(&mut self, ui: &mut Ui) {
        let Some((k, top)) = self.card.take() else { return };
        self.y += 5.0;
        let h = self.y - top;
        if (ui.sizes.insert(k, h).unwrap_or(0.0) - h).abs() > 0.5 {
            ui.busy = true;
        }
        self.y += 15.0;
    }

    pub fn line(&mut self, ui: &mut Ui, lead: f32) {
        let c = ui.p.divider;
        ui.g.fill(rect(self.x + 1.0 + lead, self.y, self.w - 22.0 - lead, 1.0), 0.0, c);
        self.y += 1.0;
    }

    /// One setting. `room` is how wide its control is. Returns where that goes: its right edge, and the row's middle.
    pub fn row(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, room: f32) -> (f32, f32) {
        if self.rows > 0 {
            self.line(ui, 68.0);
        }
        self.rows += 1;
        let p = ui.p;
        let o = if self.off { 0.42 } else { 1.0 };
        let (tx, all) = (self.x + 69.0, self.w - 90.0 - 24.0);
        let (f, bold) = (Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(0), Font::new(14.0, 700));
        // A control so wide that the words don't fit next to it, or only as a tall thin column, gets a line of its own under them.
        // (Words are longer in some languages.)
        let thin = |ui: &mut Ui| !about.is_empty() && (all - room < 90.0 || ui.g.measure(t(about), &f, all - room).1 > 4.5 * f.line);
        let under = room >= 60.0 && (ui.g.measure(t(title), &bold, 0.0).0 > all - room || thin(ui));
        let tw = if under { all } else { all - room };
        let ah = if about.is_empty() { 0.0 } else { 2.0 + ui.g.measure(t(about), &f, tw).1 };
        let words = (19.0 + ah).max(38.0) + 24.0;
        let h = words + if under { 48.0 } else { 0.0 };
        let mid = self.y + words / 2.0;
        let b = rect(self.x + 19.0, mid - 18.0, 36.0, 36.0);
        // (Without an icon a picture goes there, in a shape of its own.)
        if *icon != icons::NOTHING {
            ui.g.fill(b, 11.0, p.raised.fade(o));
            ui.g.icon(icon, b, 14.0, p.accent.fade(o));
        }
        let top = mid - (19.0 + ah) / 2.0;
        let wide = ui.g.text(t(title), rect(tx, top, tw + room * f32::from(u8::from(room < 60.0)), 20.0), &bold, p.text.fade(o)).0;
        if std::mem::take(&mut self.heavy) {
            ui.heavy(tx + wide + 9.0, top + 9.5, o);
        }
        if !about.is_empty() {
            ui.g.text(t(about), rect(tx, top + 21.0, tw, ah), &f, p.subtle.fade(o));
        }
        self.y += h;
        if under { (tx + room, self.y - 32.0) } else { (self.x + self.w - 21.0, mid) }
    }

    /// The next row can't be used unless `on`.
    pub fn only(&mut self, ui: &mut Ui, on: bool) -> &mut Self {
        self.off = !on;
        ui.off = !on || self.shut;
        self
    }

    /// The next setting takes more of the PC, and says so.
    pub fn heavy(&mut self) -> &mut Self {
        self.heavy = true;
        self
    }

    fn done<T>(&mut self, ui: &mut Ui, v: T) -> T {
        self.off = false;
        ui.off = self.shut;
        v
    }

    pub fn switch(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, on: &mut bool) -> bool {
        let (right, mid) = self.row(ui, icon, title, about, 50.0);
        let k = self.key(title);
        self.faint(ui, right, mid, 50.0);
        let hit = ui.toggle(k, right - 40.0, mid - 12.0, *on);
        self.clear(ui);
        if hit {
            *on = !*on;
        }
        self.done(ui, hit)
    }

    fn faint(&self, ui: &mut Ui, right: f32, mid: f32, w: f32) {
        if self.off {
            ui.g.push_opacity(rect(right - w - 4.0, mid - 22.0, w + 8.0, 44.0), 0.42);
        }
    }

    fn clear(&self, ui: &mut Ui) {
        if self.off {
            ui.g.pop_layer();
        }
    }

    /// A slider from `from` to `to`, with its value said next to it.
    #[allow(clippy::too_many_arguments)]
    pub fn slide(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, v: &mut f64, (from, to, step): (f64, f64, f64), said: impl Fn(f64) -> String) -> bool {
        let wide = if self.page == "taste" { (180.0, 104.0) } else { (190.0, VALUE) };
        let (right, mid) = self.row(ui, icon, title, about, wide.0 + wide.1);
        self.faint(ui, right, mid, wide.0 + wide.1);
        let p = ui.p;
        let k = self.key(title);
        let (got, _) = ui.slider(k, rect(right - wide.0 - wide.1, mid - 8.0, wide.0, 16.0), ((*v - from) / (to - from)) as f32);
        let mut changed = false;
        if let Some(g) = got {
            let new = (((from + g as f64 * (to - from)) / step).round() * step).clamp(from, to);
            changed = (new - *v).abs() > step / 4.0;
            *v = new;
        }
        ui.g.text_mid(&said(*v), rect(right - wide.1, mid - 10.0, wide.1, 20.0), &Font::new(13.5, 700).right(), p.text);
        self.clear(ui);
        self.done(ui, changed)
    }

    /// A few choices side by side; what's picked is lit.
    pub fn choice(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, at: &mut String, all: &[(&str, &str)]) -> bool {
        let w = segments_width(ui, all);
        let (right, mid) = self.row(ui, icon, title, about, w);
        self.faint(ui, right, mid, w);
        let k = self.key(title);
        let hit = segments(ui, k, right - w, mid - 18.0, at, all);
        self.clear(ui);
        self.done(ui, hit)
    }

    /// A button. Returns whether it was pressed.
    pub fn button(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, (glyph, words): (Option<&Icon>, &str)) -> bool {
        let w = ui.small_width(t(words), glyph.is_some());
        let (right, mid) = self.row(ui, icon, title, about, w);
        self.faint(ui, right, mid, w);
        let k = self.key(title);
        let hit = ui.small(k, t(words), glyph, rect(right - w, mid - 18.0, w, 36.0), false, false);
        self.clear(ui);
        self.done(ui, hit)
    }

    /// The same for something that can't be undone: it asks first.
    pub fn sure(&mut self, ui: &mut Ui, icon: &Icon, title: &str, about: &str, (glyph, words): (Option<&Icon>, &str), sure: &str) -> bool {
        let w = ui.small_width(t(words), glyph.is_some());
        let (right, mid) = self.row(ui, icon, title, about, w);
        self.faint(ui, right, mid, w);
        let k = self.key(title);
        let hit = ui.small_sure(k, t(words), t(sure), glyph, rect(right - w, mid - 18.0, w, 36.0), true);
        self.clear(ui);
        self.done(ui, hit)
    }

    /// Opens a list of choices.
    #[allow(clippy::too_many_arguments)]
    pub fn pick(&mut self, app: &mut App, ui: &mut Ui, icon: &Icon, title: &str, about: &str, now: &str, items: impl FnOnce(&mut App) -> Vec<Item>) {
        let w = (ui.small_width(now, false) + 18.0).min(250.0);
        let (right, mid) = self.row(ui, icon, title, about, w);
        self.faint(ui, right, mid, w);
        let b = rect(right - w, mid - 18.0, w, 36.0);
        let k = self.key(title);
        if ui.small(k, now, None, b, false, true) {
            let items = items(app);
            app.show_menu((b.x, b.bottom() + 6.0), items);
        }
        self.clear(ui);
        self.done(ui, ());
    }

    /// A color, kept the way `look::picked` reads it. A click opens what it's picked with, under the row: any color, and a
    /// switch for the automatic one and for each of the cover's two. Switched off, it's a color of one's own again.
    #[allow(clippy::too_many_arguments)]
    pub fn color(&mut self, app: &mut App, ui: &mut Ui, icon: &Icon, title: &str, about: &str, v: &mut String, normal: Normal, cover: &[Color; 2]) -> bool {
        let (auto, name) = match normal {
            Normal::Automatic(c) => (c, "Automatic"),
            Normal::Fades(c, name) => (c, name),
        };
        let c = look::picked(v, auto, cover);
        let words = match (look::from_cover(v), look::own_color(v)) {
            (0, None) => t(name).to_string(),
            (0, Some(own)) => own.to_string(),
            (n, _) => format!("{} {n}", t("Dynamic Color")),
        };
        let f = Font::new(13.0, 600);
        let w = ui.g.measure(&words, &f, 0.0).0 + 68.0;
        let (right, mid) = self.row(ui, icon, title, about, w);
        self.faint(ui, right, mid, w);
        let p = ui.p;
        let k = self.key(title);
        let w = ui.glide(k ^ 6, w, 200.0);
        let b = rect(right - w, mid - 18.0, w, 36.0);
        let got = ui.press(k, b);
        let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.g.fill(b, 12.0, p.raised);
        ui.g.fill(b, 12.0, p.hover.fade(h));
        ui.g.circle(b.x + 20.0, mid, 8.5, c);
        ui.g.edge(rect(b.x + 11.0, mid - 9.0, 18.0, 18.0), 9.0, 1.0, p.text.alpha(0.25));
        ui.g.text_mid(&words, rect(b.x + 37.0, b.y, b.w - 66.0, b.h), &f, p.text);
        let mut open = app.color_edit.take_if(|e| e.row == k);
        let of = |v: &str| {
            let mut typed = Edit::default();
            typed.set(look::own_color(v).unwrap_or(""));
            crate::app::ColorEdit { row: k, hsv: look::to_hsv(look::own_color(v).and_then(look::parse_color).unwrap_or(c)), typed }
        };
        if got.clicked {
            open = if open.is_some() { None } else { Some(of(v)) };
        }
        let turn = ui.glide(k ^ 3, if open.is_some() { 180.0 } else { 0.0 }, 220.0);
        ui.g.push_move(turned(turn, b.right() - 17.0, mid));
        ui.g.icon(&icons::DOWN, rect(b.right() - 25.0, mid - 8.0, 16.0, 16.0), 10.0, p.subtle);
        ui.g.pop_move();
        self.clear(ui);
        let there = ui.glide(k ^ 7, if open.is_some() { 1.0 } else { 0.0 }, FOLD);
        let mut hit = false;
        if open.is_some() || there > 0.0 {
            let on = open.is_some();
            let mut e = open.unwrap_or_else(|| of(v));
            hit = self.unfold(ui, k ^ 9, there, on, |r, ui| r.palette(ui, k, &mut e, v, (auto, name), cover));
            if on {
                app.color_edit = Some(e);
            }
        }
        self.done(ui, hit)
    }

    /// The font of one kind of text, on a button that's written in it. A click opens the ones there are, under the row, and
    /// how large and thick the letters are.
    #[allow(clippy::too_many_arguments)]
    pub fn font(&mut self, app: &mut App, ui: &mut Ui, kind: Text, icon: &Icon, title: &str, about: &str, s: &mut Settings) -> bool {
        use crate::fonts;
        let (look, all) = (s.text_looks.of(kind).clone(), kind == Text::All);
        let shown = if look.font.is_empty() { &s.text_looks.all.font } else { &look.font };
        let own = s.own_fonts.iter().find(|f| f.id == *shown).cloned();
        let mut words = if look.font.is_empty() && !all { t("Like all text").to_string() } else { fonts::name_of(s, &look.font) };
        if look.size != 100.0 {
            words += &format!(" · {:.0}%", look.size);
        }
        let f = Font::new(13.0, 600);
        let w = fonts::in_font(ui, own.as_ref(), |ui| ui.g.measure(&words, &f, 0.0).0).min(210.0) + 47.0;
        let (right, mid) = self.row(ui, icon, title, about, w);
        let p = ui.p;
        let k = self.key(title);
        let w = ui.glide(k ^ 6, w, 200.0);
        let b = rect(right - w, mid - 18.0, w, 36.0);
        let got = ui.press(k, b);
        let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.g.fill(b, 12.0, p.raised);
        ui.g.fill(b, 12.0, p.hover.fade(h));
        fonts::in_font(ui, own.as_ref(), |ui| ui.g.text_mid(&words, rect(b.x + 16.0, b.y, b.w - 45.0, b.h), &f, p.text));
        if got.clicked {
            app.font_open = if app.font_open == Some(k) { None } else { Some(k) };
        }
        let open = app.font_open == Some(k);
        let turn = ui.glide(k ^ 3, if open { 180.0 } else { 0.0 }, 220.0);
        ui.g.push_move(turned(turn, b.right() - 17.0, mid));
        ui.g.icon(&icons::DOWN, rect(b.right() - 25.0, mid - 8.0, 16.0, 16.0), 10.0, p.subtle);
        ui.g.pop_move();
        let there = ui.glide(k ^ 7, if open { 1.0 } else { 0.0 }, FOLD);
        if !open && there <= 0.0 {
            return false;
        }
        self.unfold(ui, k ^ 9, there, open, |r, ui| {
            let mut hit = false;
            // "yield" is Yield's own where all text has another.
            let mut fonts: Vec<(String, String, Option<fonts::OwnFont>)> = vec![];
            if !all {
                fonts.push((String::new(), t("Like all text").into(), s.own_fonts.iter().find(|f| f.id == s.text_looks.all.font).cloned()));
            }
            fonts.push((if all { String::new() } else { "yield".into() }, t("Yield's").into(), None));
            fonts.extend(s.own_fonts.iter().map(|f| (f.id.clone(), f.name.clone(), Some(f.clone()))));
            let (left, mut x, mut y) = (r.x + 69.0, r.x + 69.0, r.y + 2.0);
            ui.slide(k ^ 10, (left, y), p.raised, false);
            for (font, name, own) in fonts {
                fonts::in_font(ui, own.as_ref(), |ui| {
                    let w = ui.g.measure(&name, &f, 0.0).0.min(240.0) + 28.0;
                    if x + w > r.x + r.w - 21.0 && x > left {
                        (x, y) = (left, y + 40.0);
                    }
                    let b = rect(x, y, w, 34.0);
                    let i = id((k, "font", &font));
                    let got = ui.press(i, b);
                    let on = look.font == font;
                    let lit = ui.glide(i, if on { 1.0 } else { 0.0 }, 220.0);
                    ui.g.fill(b, 12.0, p.raised.fade(1.0 - lit));
                    ui.mark(i, b, 12.0, p.accent, on);
                    ui.light(i, b, 12.0, got.hover && !on);
                    ui.g.text_mid(&name, rect(b.x + 14.0, b.y, b.w - 26.0, b.h), &f, p.text.mix(p.on_accent, lit));
                    if got.clicked && !on {
                        s.text_looks.of(kind).font = font.clone();
                        hit = true;
                    }
                    x += w + 6.0;
                });
            }
            ui.slide_end();
            r.y = y + 34.0 + 12.0;
            r.within = kind as u8 + 1;
            let l = s.text_looks.of(kind);
            hit |= r.slide(ui, &icons::TEXT_SIZE, "Size", "", &mut l.size, fonts::SIZES, |v| format!("{v:.0}%"));
            hit |= r.slide(ui, &icons::EDIT, "Thickness", "", &mut l.weight, fonts::THICK, |v| format!("{v:.0}%"));
            r.within = 0;
            hit
        })
    }

    /// What a color is picked with.
    fn palette(&mut self, ui: &mut Ui, k: Id, e: &mut crate::app::ColorEdit, v: &mut String, (auto, name): (Color, &str), cover: &[Color; 2]) -> bool {
        const READY: [&str; 14] = ["#FFFFFF", "#9A9AA0", "#141418", "#FF5A5F", "#FF8A3D", "#FFC93C", "#7DDB4A", "#2EC4B6", "#3FA7FF", "#5B6CFF", "#A56BFF", "#FF6FB5", "#B98A5E", "#DFF5CB"];
        let p = ui.p;
        let (x, y) = (self.x + 69.0, self.y + 4.0);
        let was = e.hsv;
        // (With the brightness all the way down there'd be nothing on the wheel to pick from.)
        if look::own_color(v).is_none() {
            e.hsv[2] = e.hsv[2].max(0.85);
        }
        let was = [was[0], was[1], e.hsv[2]];
        wheel(ui, k ^ 0x10, (x, y), &mut e.hsv);
        let mut new = (e.hsv != was).then(|| look::hex_of(look::from_hsv(e.hsv)));
        let x = x + 240.0;
        for (n, ready) in READY.iter().enumerate() {
            let r = rect(x + (n % 7) as f32 * 32.0, y + 2.0 + (n / 7) as f32 * 32.0, 24.0, 24.0);
            let i = id((k, "ready", n));
            let got = ui.press(i, r.inset(-4.0));
            let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
            let on = ui.glide(i ^ 1, if v == ready { 1.0 } else { 0.0 }, 200.0);
            ui.g.circle(r.mid().0, r.mid().1, 12.0 + 1.5 * h - 3.0 * on, look::parse_color(ready).unwrap_or_default());
            ui.g.edge(r.inset(3.0 * on - 1.5 * h), 14.0, 1.0, p.text.alpha(0.2));
            ui.g.edge(r.inset(-1.0), 13.0, 2.0, p.text.fade(on));
            if got.clicked {
                new = Some(ready.to_string());
                e.hsv = look::to_hsv(look::parse_color(ready).unwrap_or_default());
            }
        }
        if let Some(n) = &new {
            e.typed.set(n);
        }
        let (typed, _) = ui.input(id((k, "typed")), rect(x, y + 80.0, 216.0, 36.0), &mut e.typed, "#RRGGBB", 14.0, None);
        if let Some(c) = look::parse_color(e.typed.text.trim()).filter(|_| typed) {
            new = Some(look::hex_of(c));
            e.hsv = look::to_hsv(c);
        }
        // The one it comes with, and the cover's two.
        let f = Font::new(13.0, 600);
        let (lit, own) = (look::from_cover(v), look::own_color(v).unwrap_or("").to_string());
        let numbered = |n: usize| format!("{} {n}", t("Dynamic Color"));
        for (i, (n, words, c)) in [(0, t(name).to_string(), auto), (1, numbered(1), cover[0]), (2, numbered(2), cover[1])].into_iter().enumerate() {
            let top = y + 126.0 + 32.0 * i as f32;
            let on = if n == 0 { look::untouched(v) } else { lit == n };
            ui.g.circle(x + 9.0, top + 12.0, 8.0, c);
            ui.g.edge(rect(x + 0.5, top + 3.5, 17.0, 17.0), 8.5, 1.0, p.text.alpha(0.25));
            ui.g.text_mid(&words, rect(x + 27.0, top, 142.0, 24.0), &f, p.text);
            if !ui.toggle(id((k, "switch", n)), x + 176.0, top, on) {
                continue;
            }
            // (Their own color waits: in the box, or behind the cover's.)
            let typed = look::parse_color(e.typed.text.trim()).map(look::hex_of);
            new = Some(match (n, on) {
                (0, false) => String::new(),
                (_, false) => format!("dynamic{n}{}", if own.is_empty() { typed.unwrap_or_default() } else { own.clone() }),
                (_, true) => {
                    // Without one, the color stays as it is now.
                    let c = typed.unwrap_or_else(|| {
                        let c = look::picked(v, auto, cover);
                        look::hex_of(p.window.mix(c.alpha(1.0), c.a))
                    });
                    e.typed.set(&c);
                    e.hsv = look::to_hsv(look::parse_color(&c).unwrap_or_default());
                    c
                }
            });
        }
        let y = y + 126.0 + 96.0 + 4.0;
        let small = Font { line: 16.0, ..Font::new(12.0, 500) }.wrap(0);
        let about = t(if name == "Automatic" { "Automatic goes with your theme, dark or light. The dynamic ones come from the song's cover." } else { "The dynamic ones come from the song's cover." });
        let high = ui.g.text(about, rect(self.x + 69.0, y, self.w - 69.0 - 21.0, 60.0), &small, p.faint).1;
        self.y = y + high + 14.0;
        let hit = new.is_some_and(|n| n != *v && { *v = n; true });
        hit
    }

    pub fn words(&mut self, ui: &mut Ui, text: &str, left: f32, top: f32, c: Color) {
        let f = Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(0);
        self.y += top;
        self.y += ui.g.text(text, rect(self.x + left, self.y, self.w - left - 20.0, 400.0), &f, c).1;
    }
}

/// What a color is as long as none was picked.
#[derive(Clone, Copy)]
pub enum Normal {
    /// One of the look's, which goes along with the theme.
    Automatic(Color),
    /// The end of a fade that lets go of it, and what that's called.
    Fades(Color, &'static str),
}

pub fn segments_width(ui: &mut Ui, all: &[(&str, &str)]) -> f32 {
    let f = Font::new(13.0, 600);
    all.iter().map(|c| ui.g.measure(t(c.1), &f, 0.0).0 + 28.0).sum::<f32>() + 6.0
}

pub fn segments(ui: &mut Ui, k: Id, x: f32, y: f32, at: &mut String, all: &[(&str, &str)]) -> bool {
    let p = ui.p;
    let f = Font::new(13.0, 600);
    let widths: Vec<f32> = all.iter().map(|c| ui.g.measure(t(c.1), &f, 0.0).0 + 28.0).collect();
    let b = rect(x, y, widths.iter().sum::<f32>() + 6.0, 36.0);
    ui.g.fill(b, 12.0, p.raised);
    let on = all.iter().position(|c| c.0 == *at);
    if let Some(on) = on {
        let mark = ui.glide(k ^ 1, widths[..on].iter().sum(), 260.0);
        let mw = ui.glide(k ^ 2, widths[on], 260.0);
        ui.g.fill(rect(b.x + 3.0 + mark, b.y + 3.0, mw, 30.0), 9.0, p.accent);
    }
    let (mut x, mut hit) = (b.x + 3.0, false);
    ui.slide(k ^ 8, (b.x, b.y), p.raised, false);
    for (n, (key, name)) in all.iter().enumerate() {
        let c = rect(x, b.y + 3.0, widths[n], 30.0);
        let i = id((k, n));
        let got = ui.press(i, c);
        let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.light(i, c, 9.0, got.hover && Some(n) != on);
        if got.clicked && Some(n) != on {
            *at = key.to_string();
            hit = true;
        }
        ui.g.text_mid(t(name), c, &f.center(), if Some(n) == on { p.on_accent } else { p.subtle.mix(p.text, h) });
        x += widths[n];
    }
    ui.slide_end();
    hit
}

// ---------------------------------------------------------------- the window

pub fn draw(app: &mut App, ui: &mut Ui) {
    // (Where there's room, what the settings do is seen next to them.)
    let r = rect(0.0, 0.0, ui.w, ui.h).center((ui.w * 0.89).min(1140.0), (ui.h * 0.84).min(720.0));
    let r = crate::bar::make_room(app, ui, r);
    frame(ui, r);
    let p = ui.p;
    pages(app, ui, rect(r.x + 1.0, r.y + 1.0, 232.0, r.h - 2.0));
    // The page lies on the frame, which shows all around it.
    let view = rect(r.x + 234.0, r.y + 8.0, r.w - 242.0, r.h - 16.0);
    ui.g.fill(view, 13.0, if p.glass { p.sheet.fade(0.5) } else { p.sheet });
    ui.pane_edge(view, 13.0);
    ui.g.push_round(view, 13.0, 1.0);
    settings_page(app, ui, view);
    ui.g.pop_layer();
    let c = p.subtle;
    if ui.icon_button_in(id("settings close"), &icons::CLOSE, rect(view.right() - 45.0, view.y + 15.0, 30.0, 30.0), 11.0, "", c, 9.0) {
        app.overlay = Overlay::None;
    }
    crate::fonts::notice(app, ui, r);
}

/// What the settings lie on: black, or a frostier glass.
pub fn frame(ui: &mut Ui, r: Rect) {
    let p = ui.p;
    ui.wall(r);
    ui.hit(id("settings frame"), r);
    match (p.glass, p.light) {
        (false, false) => ui.pane(r, 18.0, Color::hex(0xFF030303), 1.0),
        (false, true) => ui.pane(r, 18.0, Color::hex(0xFFDEDFDB), 1.0),
        (true, light) => {
            ui.pane(r, 18.0, Color::hex(if light { 0xB8E9EAF0 } else { 0xB808080C }), 1.0);
            // Frost: a milky veil, thicker towards the top.
            let v = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a * if light { 3.0 } else { 1.0 });
            ui.g.fill_fade(r.inset(1.0), 17.0, (r.x, r.y), (r.x + r.w * 0.3, r.bottom()), &[(0.0, v(0.13)), (0.5, v(0.07)), (1.0, v(0.1))]);
        }
    }
}

fn settings_page(app: &mut App, ui: &mut Ui, view: Rect) {
    let p = ui.p;
    let at = PAGES.iter().position(|p| p.0 == app.settings_page).unwrap_or(0);
    let page = &PAGES[at];
    let since = ui.since(id("settings page"), at as u64);
    let mut top = view.y;
    // A column on the right for the preview and the page's sections, so the settings have all of the height.
    let column = if view.w >= 880.0 { (view.w - 652.0).clamp(272.0, 400.0) } else { 0.0 };
    let beside = if column > 0.0 { previews::high_beside(page.0, column) } else { 0.0 };
    let known = app.heads.page == page.0 && app.heads.all.len() > 2;
    let column = if beside > 0.0 || known && page.0 != "you" { column } else { 0.0 };
    if !page.2.is_empty() {
        let mut head = rows(page.0, view, 0.0, false);
        head.since = since;
        head.y = view.y + 20.0;
        head.rise(ui);
        ui.g.text(t(page.1), rect(view.x + 28.0, view.y + 20.0, 500.0, 32.0), &Font { display: true, ..Font::new(22.0, 800) }, p.text);
        let about = Font { line: 17.0, ..Font::new(13.0, 500) }.wrap(0);
        let h = ui.g.text(t(page.2), rect(view.x + 28.0, view.y + 54.0, view.w - 100.0, 60.0), &about, p.subtle).1;
        head.settle(ui);
        top = view.y + 54.0 + h + 12.0;
        // Without that room it's above them, and stays there while they scroll.
        let high = if beside > 0.0 { 0.0 } else { previews::high(app, page.0, view.bottom() - top) };
        if high > 0.0 {
            head.y = top;
            head.rise(ui);
            previews::draw(app, ui, rect(view.x + 28.0, top + 2.0, view.w - 58.0, high));
            head.settle(ui);
            top += high + 12.0;
        }
        if beside > 0.0 {
            head.y = top;
            head.rise(ui);
            previews::draw(app, ui, rect(view.right() - 24.0 - column, top + 4.0, column, beside.min(view.bottom() - top - 24.0)));
            head.settle(ui);
        }
    }
    let whole = view;
    // (The scroll bar is in the middle between the cards and the line along the sections.)
    let view = rect(view.x, top, view.w - if column > 0.0 { column + 28.0 } else { 0.0 }, view.bottom() - top);
    let narrow = |tall: bool| tall && column == 0.0;
    ui.clip(view);
    let sid = Ui::scroll_id(("settings", page.0), false);
    let tall = ui.sizes.get(&sid).copied();
    if tall.is_none() {
        // The first time, once out of sight: that says how high the cards are.
        ui.clip(rect(view.x, view.y, 0.0, 0.0));
        let mut rows = rows(page.0, view, 0.0, narrow(true));
        body(app, ui, &mut rows);
        ui.unclip();
        ui.sizes.insert(sid, rows.y - view.y + 14.0);
        app.heads = Heads { page: page.0, all: rows.heads };
        ui.busy = true;
    }
    let tall = ui.sizes[&sid];
    let off = ui.scroll(sid, view, tall);
    ui.fade(sid, view);
    let mut rows = rows(page.0, view, off, narrow(tall > view.h));
    rows.since = since;
    body(app, ui, &mut rows);
    ui.unfade();
    app.previews.follow(ui, page.0, view, &rows.parts);
    ui.sizes.insert(sid, rows.y + off - view.y + 14.0);
    ui.unclip();
    ui.scrollbar(sid, view);
    app.heads = Heads { page: page.0, all: rows.heads.into_iter().map(|(name, y)| (name, y + off - view.y)).collect() };
    if column > 0.0 {
        let y = top + 4.0 + if beside > 0.0 { beside + 14.0 } else { 0.0 };
        sections(app, ui, rect(whole.right() - 24.0 - column, y, column, whole.bottom() - y - 14.0), sid, (off, view.h, tall));
    }
}

/// The page's sections next to it. The one that's being looked at is marked, and a click goes to another one.
fn sections(app: &App, ui: &mut Ui, r: Rect, page: Id, (off, high, tall): (f32, f32, f32)) {
    let (p, all) = (ui.p, &app.heads.all);
    const STEP: f32 = 30.0;
    if all.len() < 2 || r.h < STEP * 2.0 {
        return;
    }
    // At the bottom of the page it's the last one, however short that is.
    let last = all.iter().rposition(|h| h.1 <= off + 60.0).unwrap_or(0);
    let on = if tall > high && off + high >= tall - 2.0 { all.len() - 1 } else { last };
    let fits = ((r.h / STEP) as usize).min(all.len());
    let from = on.saturating_sub(fits / 2).min(all.len() - fits);
    ui.slide(id(("sections", page)), (r.x, r.y), p.raised, false);
    // A line along them, lit where the page is.
    ui.g.fill(rect(r.x + 5.0, r.y + 6.0, 2.0, fits as f32 * STEP - 12.0), 1.0, p.divider);
    let at = ui.glide(id(("section at", page)), (on - from) as f32, 260.0);
    ui.g.fill(rect(r.x + 5.0, r.y + 7.0 + at * STEP, 2.0, STEP - 14.0), 1.0, p.accent);
    for (n, (name, y)) in all.iter().enumerate().skip(from).take(fits) {
        let b = rect(r.x + 14.0, r.y + (n - from) as f32 * STEP, r.w - 14.0, STEP);
        let k = id(("section", page, n));
        let got = ui.press(k, b);
        let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let lit = ui.glide(k ^ 1, if n == on { 1.0 } else { 0.0 }, 220.0);
        ui.light(k, b, 9.0, got.hover);
        ui.g.text_mid(name, rect(b.x + 10.0, b.y, b.w - 16.0, b.h), &Font::new(12.5, 600), p.faint.mix(p.subtle, h).mix(p.text, lit));
        if got.clicked {
            ui.scroll_to(page, (y - 8.0).clamp(0.0, (tall - high).max(0.0)), false);
        }
    }
    ui.slide_end();
}

fn rows(page: &'static str, view: Rect, off: f32, scrolls: bool) -> Rows {
    let lead = if page == "you" { 26.0 } else { 4.0 };
    Rows { x: view.x + 28.0, y: view.y - off + lead, w: view.w - 48.0 - if scrolls { 10.0 } else { 0.0 }, page, card: None, rows: 0, n: 0, off: false, heavy: false, since: (100.0, true), rising: false, view, shut: false, parts: vec![], within: 0, heads: vec![] }
}

fn body(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    r.rise(ui);
    match r.page {
        "you" => crate::you::draw(app, ui, r),
        "equalizer" => crate::equalizer::page(app, ui, r),
        "lyrics" => lyrics(app, ui, r),
        "shortcuts" => shortcuts(app, ui, r),
        "mini" => mini(app, ui, r),
        "appearance" => appearance(app, ui, r),
        "sidebar" => crate::sidebar::page(app, ui, r),
        "bar" => crate::bar::page(app, ui, r),
        "icons" => crate::sidebar::icons_page(app, ui, r),
        "fonts" => crate::fonts::page(app, ui, r),
        "covers" => covers(app, ui, r),
        "config" => crate::config::page(app, ui, r),
        "taste" => taste(app, ui, r),
        "local" => files(app, ui, r),
        "import" => import(app, ui, r),
        "discord" => discord(app, ui, r),
        "sync" => crate::sync::page(app, ui, r),
        "carry" => crate::carry::page(app, ui, r),
        "connection" => crate::proxy::page(app, ui, r),
        "storage" => storage(app, ui, r),
        "check" => crate::check::page(app, ui, r),
        "about" => about(app, ui, r),
        _ => playback(app, ui, r),
    }
    r.end(ui);
    r.settle(ui);
}

fn pages(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let x = r.x + 12.0;
    let mut e = std::mem::take(&mut app.settings_find);
    ui.input(id("settings find"), rect(x, r.y + 14.0, 208.0, 34.0), &mut e, t("Search settings…"), 13.0, Some(&icons::SEARCH));
    let words: Vec<String> = e.text.to_lowercase().split_whitespace().map(Into::into).collect();
    app.settings_find = e;
    let list = rect(r.x, r.y + 50.0, r.w, r.h - 62.0);
    ui.clip(list);
    if !words.is_empty() {
        let mut y = list.y + 10.0;
        ui.slide(id("settings found"), (list.x, list.y), p.raised, false);
        for (n, (page, name, more)) in FINDS.iter().enumerate() {
            let place = PAGES.iter().find(|p| p.0 == *page).map_or("", |p| p.1);
            let all = format!("{} {name} {more} {} {}", t(name), t(more), t(place)).to_lowercase();
            if !words.iter().all(|w| all.contains(w)) {
                continue;
            }
            let b = rect(x, y, 208.0, 48.0);
            let k = id(("find", n));
            let got = ui.press(k, b);
            ui.light(k, b, 9.0, got.hover);
            ui.g.text(t(name), rect(b.x + 10.0, b.y + 7.0, 190.0, 18.0), &Font::new(13.0, 600), p.text);
            ui.g.text(t(place), rect(b.x + 10.0, b.y + 25.0, 190.0, 16.0), &Font::new(11.5, 500), p.subtle);
            if got.clicked {
                app.settings_page = page.to_string();
            }
            y += 48.0;
        }
        if y == list.y + 10.0 {
            ui.g.text(t("No setting like that"), rect(x + 10.0, y + 6.0, 190.0, 20.0), &Font::new(13.0, 500), p.faint);
        }
        ui.unclip();
        return;
    }
    let sid = Ui::scroll_id("settings pages", false);
    let groups = 5.0 * 38.0 + (PAGES.len() + 1) as f32 * 30.0 + 44.0;
    let mut y = list.y - ui.scroll(sid, list, groups);
    ui.fade(sid, list);
    let label = |ui: &mut Ui, text: &str, y: f32| {
        ui.g.text(t(text), rect(x + 10.0, y + 9.0, 190.0, 16.0), &Font::new(11.5, 600), p.faint);
    };
    let mut item = |ui: &mut Ui, n: usize, icon: &Icon, name: &str, on: bool, y: f32| {
        let b = rect(x + 5.0, y, 198.0, 30.0);
        let k = id(("page", n));
        let got = ui.press(k, b);
        let lit = ui.glide(k, if on { 1.0 } else { 0.0 }, 220.0);
        let h = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 140.0);
        ui.mark(k, b, 9.0, p.tab, on);
        ui.light(k, b, 9.0, got.hover && !on);
        let c = p.subtle.mix(p.text, lit.max(h));
        ui.g.icon(icon, rect(b.x + 10.0, b.y, 14.0, b.h), 13.0, c);
        ui.g.text_mid(name, rect(b.x + 34.0, b.y, 160.0, b.h), &Font::new(13.0, 600), c);
        got.clicked
    };
    // Yourself, above everything else.
    {
        let b = rect(x, y + 8.0, 208.0, 40.0);
        let k = id("page you");
        let got = ui.press(k, b);
        let on = app.settings_page == "you";
        let lit = ui.glide(k, if on { 1.0 } else { 0.0 }, 220.0);
        let h = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 140.0);
        ui.plate(b, 12.0, p.group.mix(p.tab, lit.max(h * 0.4)));
        let c = p.subtle.mix(p.text, lit.max(h));
        ui.g.icon(&icons::ARTIST, rect(b.x + 15.0, b.y, 14.0, b.h), 13.0, c);
        ui.g.text_mid(t("You"), rect(b.x + 39.0, b.y, 120.0, b.h), &Font::new(13.0, 700), c);
        if got.clicked {
            app.settings_page = "you".into();
        }
        y += 44.0;
    }
    let top = y;
    for g in 0..GROUPS.len() {
        let n = PAGES.iter().filter(|p| p.4 as usize == g).count() as f32;
        ui.plate(rect(x, y + 28.0, 208.0, n * 30.0 + 10.0), 12.0, p.group);
        y += 38.0 + n * 30.0;
    }
    ui.plate(rect(x, y + 28.0, 208.0, 70.0), 12.0, p.group);
    y = top;
    ui.slide(id("settings list"), (x, top), p.raised, false);
    for (g, name) in GROUPS.iter().enumerate() {
        label(ui, name, y);
        y += 28.0;
        let inside: Vec<(usize, &Page)> = PAGES.iter().enumerate().filter(|p| p.1.4 as usize == g).collect();
        y += 5.0;
        for (n, page) in inside {
            if item(ui, n, page.3, t(page.1), app.settings_page == page.0, y) {
                app.settings_page = page.0.into();
            }
            y += 30.0;
        }
        y += 5.0;
    }
    label(ui, "Help", y);
    if item(ui, 90, &icons::DOCS, t("Docs"), false, y + 33.0) {
        crate::win::open("https://github.com/YesD3v/Yield#readme");
    }
    if item(ui, 91, &icons::HELP, t("Support"), false, y + 63.0) {
        crate::win::open("https://github.com/YesD3v/Yield/issues");
    }
    ui.slide_end();
    ui.unfade();
    ui.unclip();
}

// ---------------------------------------------------------------- Playback

pub fn just_this(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    r.card(ui);
    let about = match &app.current {
        Some(s) if app.own_sound() => tf("What you change here stays with “{0}”", &[&s.title]),
        Some(s) => tf("Give “{0}” a speed, pitch, effects and equalizer of its own", &[&s.title]),
        None => t("Play a song first").into(),
    };
    let mut on = app.own_sound();
    let can = app.current.is_some();
    if r.only(ui, can).switch(ui, &icons::NOTE, "Just for this song", &about, &mut on) {
        app.set_own_sound(on);
    }
}

fn playback(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    just_this(app, ui, r);
    let mut s = app.set.clone();
    let mut sound = false;
    r.label(ui, "Speed and effects");
    r.card(ui);
    let mut style = crate::sound::style(&s).to_string();
    if r.choice(ui, &icons::ALBUM, "Style", "The usual edits, in one click", &mut style, &crate::sound::STYLES) {
        crate::sound::set_style(&mut s, &style);
        sound = true;
    }
    let detail = if s.pitch_follows { "The pitch goes along with it" } else { "The pitch stays as it is" };
    sound |= r.slide(ui, &icons::SPEED, "Speed", detail, &mut s.speed, (0.5, 2.0, 0.05), |v| format!("{}×", (v * 100.0).round() / 100.0));
    sound |= r.switch(ui, &icons::LINK, "Pitch follows the speed", "Like a record: slower is deeper, faster is higher", &mut s.pitch_follows);
    sound |= r.slide(ui, &icons::SORT, "Pitch", "In semitones. The speed stays as it is", &mut s.semitones, (-12.0, 12.0, 1.0), |v| if v == 0.0 { "0".into() } else { format!("{v:+.0}") });
    let off = t("Off");
    sound |= r.slide(ui, &icons::ECHO, "Reverb", "How much of a room is around the music", &mut s.reverb, (0.0, 100.0, 1.0), |v| if v == 0.0 { off.into() } else { format!("{v:.0}%") });
    let on = s.reverb > 0.0;
    sound |= r.only(ui, on).choice(ui, &icons::HOME, "Room size", "", &mut s.room, &crate::sound::ROOMS);
    sound |= r.switch(ui, &icons::HEADPHONES, "8D audio", "The music circles around your head. Made for headphones", &mut s.orbit);
    let on = s.orbit;
    sound |= r.only(ui, on).slide(ui, &icons::AGAIN, "Rotation time", "", &mut s.orbit_seconds, (3.0, 30.0, 1.0), |v| tf("{0} s", &[&format!("{v:.0}")]));
    let high = crate::places::high(r.w() - 28.0, 5);
    r.line(ui, 20.0);
    if let Some(to) = crate::places::grid(app, ui, "playback", rect(r.x() + 14.0, r.y() + 12.0, r.w() - 28.0, high), 5, &s.scene) {
        s.scene = to.into();
        sound = true;
    }
    r.go(high + 20.0);
    let on = !s.scene.is_empty();
    sound |= r.only(ui, on).slide(ui, &icons::ECHO, "How much of the effect", "", &mut s.scene_much, (10.0, 100.0, 5.0), |v| format!("{v:.0}%"));
    let changed = crate::sound::changed(&s);
    if r.only(ui, changed).button(ui, &icons::UNDO, "Back to normal", "Speed, pitch and effects as they came", (Some(&icons::UNDO), "Reset")) {
        crate::sound::set_style(&mut s, "normal");
        sound = true;
    }
    r.label(ui, "Between songs");
    r.card(ui);
    sound |= r.slide(ui, &icons::CROSSFADE, "Crossfade", "The next song fades in while the last one fades out", &mut s.crossfade, (0.0, crate::blend::MOST, 1.0), |v| if v == 0.0 { t("Off").into() } else { tf("{0} s", &[&format!("{v:.0}")]) });
    r.label(ui, "Loudness");
    r.card(ui);
    sound |= r.switch(ui, &icons::SAME_LEVEL, "Same loudness for every song", "Loud songs are turned down and quiet ones up, so you can leave the volume alone", &mut s.same_loudness);
    let on = s.same_loudness;
    sound |= r.only(ui, on).choice(ui, &icons::VOLUME, "Loudness level", "Quiet keeps the most punch. Loud is closest to how most songs are made", &mut s.loudness_level, &[("quiet", "Quiet"), ("normal", "Normal"), ("loud", "Loud")]);
    r.label(ui, "Speakers and headphones");
    r.card(ui);
    let name = s.output_name.clone().filter(|_| s.output_device.is_some()).unwrap_or_else(|| t(SAME).into());
    r.pick(app, ui, &icons::SPEAKER, "Output device", "", &name, |_| {
        let mut all = vec![Item::Do(&icons::SPEAKER, t(SAME).into(), Box::new(|a: &mut App| {
            (a.set.output_device, a.set.output_name) = (None, None);
            a.other_output();
        }))];
        all.extend(crate::audio::outputs().into_iter().map(|(i, n)| {
            let name = n.clone();
            Item::Do(&icons::HEADPHONES, n, Box::new(move |a: &mut App| {
                (a.set.output_device, a.set.output_name) = (Some(i), Some(name));
                a.other_output();
            }))
        }));
        all
    });
    sound |= r.switch(ui, &icons::HEADPHONES, "Pause when headphones are unplugged", "Or switched off, instead of going on through the speakers", &mut s.pause_on_unplug);
    let on = s.pause_on_unplug;
    sound |= r.only(ui, on).switch(ui, &icons::PLAY, "Go on when they're back", "", &mut s.play_on_replug);
    r.label(ui, "Song lists");
    r.card(ui);
    sound |= r.choice(ui, &icons::PLAY, "Double-click on a song", "Play goes on through the list from there", &mut s.double_click, &[("play", "Plays it"), ("only", "Plays only it"), ("next", "Puts it next"), ("queue", "Queues it")]);
    r.label(ui, "Window");
    r.card(ui);
    let mut close = if s.close_to_tray { "stay" } else { "quit" }.to_string();
    if r.choice(ui, &icons::CLOSE, "When you close the window", if s.close_to_tray { crate::lang::here("Yield stays next to the clock, and the music goes on", "Its window goes, and the music goes on") } else { "Yield quits, and the music stops" }, &mut close, &[("stay", "Keeps playing"), ("quit", "Quits Yield")]) {
        s.close_to_tray = close == "stay";
        sound = true;
    }
    r.label(ui, "Streaming");
    r.card(ui);
    let mut quality = if matches!(s.audio_quality.as_str(), "saver" | "high") { s.audio_quality.clone() } else { "normal".to_string() };
    let detail = match quality.as_str() {
        "high" if !*crate::opus::AVAILABLE => "This PC's Windows can't play Opus, so songs play at Normal quality",
        "high" => "Opus, about 150 kbps: the best YouTube gives. Songs kept on disk stay as they were downloaded.",
        "saver" => "Opus, about 50 kbps: a third of the data. Songs kept on disk stay as they were downloaded.",
        _ => "AAC, 128 kbps. Songs kept on disk stay as they were downloaded.",
    };
    if r.choice(ui, &icons::VOLUME, "Music quality", detail, &mut quality, &[("high", "High"), ("normal", "Normal"), ("saver", "Data saver")]) {
        s.audio_quality = quality;
        sound = true;
    }
    let n = crate::local::lossless_files();
    let detail = match n {
        0 => t("Plays your own FLAC, ALAC or WAV of a song instead of the stream, and leaves it as it is. You have none yet: add some in Settings, Your files. YouTube itself has no lossless music").to_string(),
        1 => t("Plays your own lossless file of a song instead of the stream, and leaves it as it is. You have one. YouTube itself has no lossless music").into(),
        _ => tf("Plays your own lossless files of a song instead of the stream, and leaves them as they are. You have {0}. YouTube itself has no lossless music", &[&n]),
    };
    sound |= r.switch(ui, &icons::LOSSLESS, "Lossless", &detail, &mut s.lossless);
    if sound {
        s.volume = app.set.volume;
        app.set = s;
        app.apply_sound();
    }
}

// ---------------------------------------------------------------- Lyrics

fn lyrics(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    r.part("side");
    r.card(ui);
    let first = r.choice(ui, &icons::SEARCH, "Preferred lyrics source", "Best takes whichever is timed best. Each song can have its own, under its lyrics", &mut s.lyrics_first, &[("auto", "Best"), ("netease", "NetEase"), ("lrclib", "LRCLIB"), ("youtube", "YouTube")]);
    let again = r.switch(ui, &icons::TRANSLATE, "Translate lyrics", "Shown under each line. The words are sent to Google Translate, nothing else", &mut s.translate_lyrics);
    let now = LANGUAGES.iter().find(|l| l.0 == s.translate_to).map_or("English", |l| l.1);
    r.pick(app, ui, &icons::GLOBE, "Translate to", "", now, |_| LANGUAGES.iter().map(|(code, name, _)| Item::Do(&icons::GLOBE, name.to_string(), Box::new(move |a: &mut App| {
        a.set.translate_to = code.to_string();
        a.save_settings();
        a.translate();
    }))).collect());
    r.label(ui, "Current song");
    r.card(ui);
    let some = app.now_song().is_some() && !app.lyrics.is_empty();
    r.only(ui, some);
    let (right, mid) = r.row(ui, &icons::CLOCK, "Timing", "Nudge the lyrics when they run ahead or behind. It's remembered", 136.0);
    r.faint(ui, right, mid, 136.0);
    lyric_view::shift_buttons(app, ui, right - 130.0, mid - 14.0, "set");
    r.clear(ui);
    r.done(ui, ());
    let from = app.lyrics.get(app.lyrics_pick).map_or(t("None").to_string(), |l| l.from.clone());
    r.only(ui, some).pick(app, ui, &icons::GLOBE, "Lyrics source", "Wrong or badly timed? Try another place's", &from, |a| lyric_view::sources(a));
    let mut look = false;
    for (title, l) in [("In the side panel", &mut s.side_lyrics), ("In cinema", &mut s.cinema_lyrics)] {
        r.part(if title == "In cinema" { "cinema" } else { "side" });
        let y = r.label(ui, title);
        let w = ui.small_width(t("Reset"), true);
        if ui.icon_words(id((title, "reset")), &icons::UNDO, t("Reset"), rect(r.x + r.w - w + 4.0, y - 4.0, w, 28.0)) {
            *l = Default::default();
            look = true;
        }
        r.card(ui);
        let said = |v: f64| format!("{v:.0}%");
        look |= r.slide(ui, &icons::TEXT_SIZE, "Text size", "", &mut l.size, (60.0, 160.0, 5.0), said);
        look |= r.slide(ui, &icons::QUEUE, "Distance between lines", "", &mut l.gap, (20.0, 300.0, 5.0), said);
        look |= r.slide(ui, &icons::SHOW, "Blur", "On the lines not being sung", &mut l.blur, (0.0, 200.0, 5.0), said);
    }
    if look || again || first {
        (app.set.side_lyrics, app.set.cinema_lyrics, app.set.translate_lyrics, app.set.lyrics_first) = (s.side_lyrics, s.cinema_lyrics, s.translate_lyrics, s.lyrics_first);
        app.save_settings();
        if first {
            app.order_lyrics();
        }
        if again || first {
            app.translate();
        }
    }
}

// ---------------------------------------------------------------- Shortcuts

fn shortcuts(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    for (playing, title) in [(true, "Playing"), (false, "Getting around")] {
        // (The first label sits closer to the words above.)
        if playing {
            r.y -= 5.0;
        }
        r.label(ui, title);
        r.card(ui);
        for (n, k) in crate::keys::ALL.iter().enumerate().filter(|k| k.1.playing == playing) {
            let (keys, everywhere, changed) = crate::keys::of(&app.set, k.id);
            let waiting = app.recording == Some(n);
            let words = if waiting { t("Press the keys…").to_string() } else { keys.clone().unwrap_or_else(|| t("None").into()) };
            let f = Font::new(12.5, 600);
            let w = (ui.g.measure(&words, &f, 0.0).0 + 26.0).max(104.0);
            let problem = app.key_problem.as_ref().filter(|q| q.0 == n).map(|q| q.1.clone()).unwrap_or_default();
            let (right, mid) = r.row(ui, k.icon, k.name, &problem, w + 42.0 + if changed { 34.0 } else { 0.0 });
            let g = rect(right - 28.0, mid - 16.0, 32.0, 32.0);
            if ui.icon_button(id(("everywhere", n)), &icons::GLOBE, g, 15.0, t("Also while another app or a game is in front"), everywhere) {
                app.set.shortcuts.entry(k.id.into()).or_insert_with(|| crate::app::Shortcut { keys: keys.clone(), everywhere: false }).everywhere = !everywhere;
                app.keys_changed();
            }
            let b = rect(right - 38.0 - w, mid - 16.0, w, 32.0);
            let i = id(("keys", n));
            let got = ui.press(i, b);
            let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
            ui.g.fill(b, 10.0, p.raised);
            ui.g.fill(b, 10.0, p.hover.fade(h));
            if waiting {
                ui.g.edge(b, 10.0, 1.0, p.accent);
            }
            ui.g.text_mid(&words, b, &f.center(), if waiting { p.accent } else { p.text });
            if got.clicked {
                app.recording = if waiting { None } else { Some(n) };
                app.key_problem = None;
            }
            if changed && ui.icon_button(id(("keys back", n)), &icons::UNDO, rect(b.x - 34.0, mid - 14.0, 28.0, 28.0), 12.0, t("Back to how it came"), false) {
                app.set.shortcuts.remove(k.id);
                app.keys_changed();
            }
        }
        if !playing {
            let (right, mid) = r.row(ui, &icons::CLOSE, "Close or go back", "", 60.0);
            let b = rect(right - 50.0, mid - 15.0, 50.0, 30.0);
            ui.g.fill(b, 9.0, p.raised);
            ui.g.text_mid("Esc", b, &Font::new(12.5, 600).center(), p.subtle);
        }
    }
    r.end(ui);
    let words = t("Back to how they came");
    let w = ui.small_width(words, true);
    if ui.small_sure(id("keys reset"), words, t("Reset them all?"), Some(&icons::UNDO), rect(r.x, r.y, w, 36.0), false) {
        app.set.shortcuts.clear();
        app.keys_changed();
    }
    r.y += 50.0;
}

// ---------------------------------------------------------------- Miniplayer

fn mini(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    // Three to start from.
    r.card(ui);
    let gap = 12.0;
    let w = (r.w - 42.0 - 2.0 * gap) / 3.0;
    let mut hit = false;
    for (n, (key, name, about)) in [("legacy", "Legacy", "The whole player"), ("lyrics", "Lyrics", "No background, three lines"), ("basic", "Basic", "Player, lyrics on black")].into_iter().enumerate() {
        let c = rect(r.x + 21.0 + n as f32 * (w + gap), r.y + 18.0, w, 118.0);
        let i = id(("mini preset", key));
        let got = ui.press(i, rect(c.x, c.y, c.w, c.h + 46.0));
        let on = ui.glide(i ^ 1, if crate::mini::is_preset(&s, key) { 1.0 } else { 0.0 }, 260.0);
        let h = ui.glide(i, if got.hover { 1.0 } else { 0.0 }, 200.0);
        mini_mock(app, ui, c, key, h);
        ui.g.edge(c.inset(-3.0), 15.0, 2.0, ui.p.accent.fade(on));
        let p = ui.p;
        ui.g.text(t(name), rect(c.x + 2.0, c.bottom() + 9.0, c.w, 19.0), &Font::new(13.5, 700), p.text);
        ui.g.text(t(about), rect(c.x + 2.0, c.bottom() + 28.0, c.w, 17.0), &Font::new(12.0, 500), p.subtle);
        if got.clicked {
            crate::mini::preset(&mut s, key);
            hit = true;
        }
    }
    r.y += 118.0 + 46.0 + 32.0;
    r.label(ui, "Miniplayer");
    r.card(ui);
    hit |= r.choice(ui, &icons::MINI, "Layout", "The buttons, or only the cover, title, artist and album", &mut s.mini_style, &[("full", "Everything"), ("small", "Just the song")]);
    hit |= r.choice(ui, &icons::PICTURE, "Background", "", &mut s.mini_back, &[("none", "Off"), ("colors", "Cover's colors"), ("cover", "Blurred cover"), ("plain", "Plain")]);
    let on = s.mini_back != "none";
    hit |= r.only(ui, on).slide(ui, &icons::PALETTE, "How solid it is", "", &mut s.mini_fill, (10.0, 100.0, 5.0), |v| format!("{v:.0}%"));
    let on = s.mini_style != "small";
    hit |= r.only(ui, on).switch(ui, &icons::MORE, "Buttons only under the pointer", "Just the cover and the song the rest of the time", &mut s.mini_quiet);
    hit |= r.slide(ui, &icons::SHOW, "Opacity", "Of all of it, while the pointer is somewhere else", &mut s.mini_opacity, (20.0, 100.0, 5.0), |v| format!("{v:.0}%"));
    r.label(ui, "Lyrics below it");
    r.card(ui);
    hit |= r.switch(ui, &icons::LYRICS, "Lyrics", "They move along with the song. Songs without timed lyrics don't show any", &mut s.mini_lyrics);
    let on = s.mini_lyrics;
    let mut lines = s.mini_lyric_lines as f64;
    hit |= r.only(ui, on).slide(ui, &icons::LIST, "Lines", "", &mut lines, (1.0, 7.0, 1.0), |v| format!("{v:.0}"));
    s.mini_lyric_lines = lines as u32;
    hit |= r.only(ui, on).slide(ui, &icons::LETTERS, "Text size", "", &mut s.mini_lyric_size, (12.0, 34.0, 1.0), |v| format!("{v:.0}"));
    hit |= r.only(ui, on).choice(ui, &icons::PICTURE, "Lyrics background", "", &mut s.mini_lyric_back, &[("none", "Off"), ("darker", "Darker"), ("black", "Black"), ("colors", "Cover's colors")]);
    let back = on && s.mini_lyric_back != "none";
    hit |= r.only(ui, back).slide(ui, &icons::PALETTE, "How solid the lyrics are", "", &mut s.mini_lyric_fill, (10.0, 100.0, 5.0), |v| format!("{v:.0}%"));
    let floats = s.mini_lyric_shape == "attached" && s.mini_back == "none" && !s.mini_lyric_bleed;
    hit |= r.only(ui, back).choice(ui, &icons::MINI, "Shape", if floats { "It floats for now: the miniplayer has no background to hang on" } else { "A pill floating under the miniplayer, or hanging on its background" }, &mut s.mini_lyric_shape, &[("pill", "Pill"), ("attached", "Attached")]);
    hit |= r.only(ui, on).switch(ui, &icons::LAYERS, "One background for both", "The miniplayer's goes on under the lyrics. If it has none, the lyrics' goes up over it", &mut s.mini_lyric_bleed);
    r.label(ui, "Window");
    r.card(ui);
    hit |= r.switch(ui, &icons::PIN, "Stay on top", "Of every other window", &mut s.mini_on_top);
    hit |= r.choice(ui, &icons::MOUSE, "Let clicks pass through", "To the game or app under it, so it never takes you out of a game. Hold Ctrl over it to use it", &mut s.mini_clicks, &[("never", "Never"), ("games", "In full screen"), ("always", "Always")]);
    hit |= r.switch(ui, &icons::FULL_SCREEN, "Snap to the screen's edges", "When you let go of it near one", &mut s.mini_snap);
    hit |= r.switch(ui, &icons::MINIMIZE, "Open when Yield is minimized", "Or closed, and close again when it's back", &mut s.mini_auto);
    hit |= r.switch(ui, &icons::TASKBAR, "Show in the taskbar", "", &mut s.mini_taskbar);
    r.end(ui);
    let c = ui.p.subtle;
    r.words(ui, t("The mouse wheel over it changes the volume, and a double-click on the cover plays or pauses."), 4.0, -2.0, c);
    let words = t(if app.mini { "Close the miniplayer" } else { "Open the miniplayer" });
    let w = ui.small_width(words, true);
    if ui.small(id("open mini"), words, Some(&icons::MINI), rect(r.x, r.y + 14.0, w, 36.0), false, false) {
        app.mini = !app.mini;
    }
    r.y += 66.0;
    if hit {
        app.set = s;
        app.save_settings();
        app.mini_changed = true;
    }
}

/// A preset, small, over something like a desktop.
fn mini_mock(app: &mut App, ui: &mut Ui, r: Rect, which: &str, over: f32) {
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    let p = ui.p;
    let (a, b) = app.mood().map_or((Color::hex(0xFF3A3A44), Color::hex(0xFF17171B)), |m| (m.a, m.b));
    ui.g.push_round(r, 12.0, 1.0);
    ui.g.fill_fade(r, 0.0, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, p.accent.mix(Color::hex(0xFF4A5568), 0.72)), (1.0, p.accent.mix(Color::hex(0xFF1B1E26), 0.86))]);
    let song = app.current.clone();
    let face = |app: &mut App, ui: &mut Ui, c: Rect| match &song {
        Some(s) => crate::screens::song_cover(app, ui, s, c, 4.0),
        None => ui.note(c, 4.0, c.h * 0.4),
    };
    let line = |ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, a: f32| ui.g.fill(rect(x, y, w, h), h / 2.0, white(a));
    let (cx, cy) = r.mid();
    ui.g.push_move(scaled(1.0 + 0.05 * over, cx, cy));
    match which {
        "lyrics" => {
            let x = cx - 58.0;
            face(app, ui, rect(x, cy - 36.0, 24.0, 24.0));
            line(ui, x + 31.0, cy - 32.0, 62.0, 6.0, 0.95);
            line(ui, x + 31.0, cy - 21.0, 42.0, 4.5, 0.6);
            for (n, (w, a)) in [(78.0, 0.35), (108.0, 1.0), (64.0, 0.35)].into_iter().enumerate() {
                line(ui, x, cy + 1.0 + n as f32 * 13.0, w, 7.0, a);
            }
        }
        "basic" => {
            let low = b;
            let b = rect(cx - 66.0, cy - 42.0, 132.0, 44.0);
            ui.g.fill(rect(b.x, b.bottom() - 9.0, b.w, 50.0), 9.0, Color::hex(0xFF000000));
            ui.g.fill_fade(b, 9.0, (b.x, b.y), (b.right(), b.bottom()), &[(0.0, a), (1.0, low)]);
            face(app, ui, rect(b.x + 6.0, b.y + 6.0, 32.0, 32.0));
            line(ui, b.x + 45.0, b.y + 10.0, 58.0, 6.0, 0.95);
            line(ui, b.x + 45.0, b.y + 20.0, 38.0, 4.5, 0.6);
            line(ui, b.x + 45.0, b.y + 32.0, 78.0, 2.5, 0.35);
            for (n, (w, a)) in [(60.0, 0.3), (92.0, 1.0), (50.0, 0.3)].into_iter().enumerate() {
                line(ui, cx - w / 2.0, b.bottom() + 6.0 + n as f32 * 11.0, w, 5.5, a);
            }
        }
        _ => {
            let c = rect(cx - 41.0, cy - 49.0, 82.0, 98.0);
            ui.g.fill_fade(c, 9.0, (c.x, c.y), (c.right(), c.bottom()), &[(0.0, a), (1.0, b)]);
            face(app, ui, rect(cx - 25.0, c.y + 8.0, 50.0, 50.0));
            line(ui, cx - 26.0, c.y + 64.0, 52.0, 5.5, 0.95);
            line(ui, cx - 17.0, c.y + 73.0, 34.0, 4.0, 0.6);
            line(ui, cx - 31.0, c.y + 82.0, 62.0, 2.5, 0.35);
            for x in [-12.0, 0.0, 12.0] {
                ui.g.circle(cx + x, c.y + 91.0, if x == 0.0 { 3.6 } else { 2.2 }, white(0.95));
            }
        }
    }
    ui.g.pop_move();
    ui.g.pop_layer();
}

// ---------------------------------------------------------------- Appearance

pub const THEMES: [(&str, &str, &str, &str); 9] = [
    ("mint", "Mint", "#DFF5CB", "#0A2410"),
    ("lemon", "Lemon", "#FFDE59", "#2B1C05"),
    ("peach", "Peach", "#FFB27A", "#2B1207"),
    ("coral", "Coral", "#FF7A6B", "#260A12"),
    ("rose", "Rose", "#FFA3C4", "#240A1E"),
    ("lavender", "Lavender", "#CDB8FF", "#0E0B22"),
    ("sky", "Sky", "#9CCBFF", "#07142B"),
    ("aqua", "Aqua", "#8FEBDD", "#04201B"),
    ("snow", "Snow", "#F2F2F0", "#141418"),
];

/// The top color of Liquid glass's background for a theme.
pub fn glass_top(main: Color) -> Color {
    let (h, s, l) = look::to_hsl(main);
    look::from_hsl(h, if s < 0.2 { s * 0.5 } else { s.clamp(0.35, 0.72) }, l.min(0.42))
}

pub fn use_theme(set: &mut Settings, theme: Option<&ColorTheme>) {
    match theme {
        Some(th) => {
            set.theme_id = Some(th.id.clone());
            (set.look_color_mode, set.look_color) = ("theme".into(), th.main.clone());
            set.backdrop_mode = "color".into();
            set.backdrop_color1 = look::hex_of(glass_top(look::parse_color(&th.main).unwrap_or_default()));
            set.backdrop_color2 = th.second.clone();
        }
        None => (set.theme_id, set.look_color_mode, set.backdrop_mode) = (Some("dynamic".into()), "cover".into(), "album".into()),
    }
}

/// A small window in the colors of a look and a theme.
pub fn preview(ui: &mut Ui, all: Rect, halftone: bool, light: bool, (main, second): (Color, Color), pick: f32) {
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    let black = |a: f32| Color::rgb(0.0, 0.0, 0.0).alpha(a);
    let dark_ink = Color::hex(0xFF141418);
    let ink = |a: f32| if light { dark_ink.alpha(a) } else { white(a) };
    let on_light = ui.p.light;
    let round_ink = |a: f32| if on_light { dark_ink.alpha(a) } else { white(a) };
    let b = all.inset(4.0);
    let u = b.h / 100.0;
    let side_w = b.w * 0.25;
    let side_x = b.x + 7.0 * u;
    let page = rect(b.x + side_w + 4.0 * u, b.y + 6.0 * u, b.w - side_w - 9.0 * u, b.h - 29.0 * u);
    let player = rect(b.x + 5.0 * u, b.bottom() - 19.0 * u, b.w - 10.0 * u, 14.0 * u);
    let accent = look::accent_from_choice(main, light);
    let lit = if halftone { accent } else { ink(0.95) };
    ui.g.push_round(b, 11.0, 1.0);
    if halftone {
        ui.g.fill(b, 0.0, Color::hex(if light { 0xFFEAEBE7 } else { 0xFF070807 }));
        let (from, to) = if light { (accent.mix(white(1.0), 0.68), Color::hex(0xFFFBFBF9)) } else { (accent.mix(black(1.0), 0.66), Color::hex(0xFF0E0F0E)) };
        ui.g.fill_fade(page, 6.0 * u, (page.x, page.y), (page.x + page.w * 0.17, page.bottom()), &[(0.0, from), (1.0, to)]);
    } else {
        let (mut from, mut to) = (glass_top(main), second);
        if light {
            (from, to) = (from.mix(white(1.0), 0.58), to.mix(white(1.0), 0.74));
        }
        ui.g.fill_fade(b, 0.0, (b.x, b.y), (b.right(), b.bottom()), &[(0.0, from), (1.0, to)]);
        ui.g.fill(page, 6.0 * u, if light { white(0.5) } else { black(0.2) });
        ui.g.edge(page, 6.0 * u, 0.8, white(if light { 0.8 } else { 0.2 }));
    }
    for (i, c) in [0xFFFF5F57, 0xFFFEBC2E, 0xFF28C840].into_iter().enumerate() {
        ui.g.circle(b.x + (9.0 + 7.0 * i as f32) * u, b.y + 10.0 * u, 2.2 * u, Color::hex(c));
    }
    for (i, w) in [0.62, 0.5, 0.7, 0.44].into_iter().enumerate() {
        let y = b.y + (24.0 + i as f32 * 12.0) * u;
        ui.g.circle(side_x + 4.0 * u, y + 2.2 * u, 2.4 * u, if i == 0 { lit } else { ink(0.4) });
        ui.g.fill(rect(side_x + 10.0 * u, y, (side_w - 18.0 * u) * w / 0.7, 4.4 * u), 2.2 * u, if i == 0 { lit } else { ink(0.3) });
    }
    ui.g.fill(rect(page.x + 7.0 * u, page.y + 8.0 * u, page.w * if halftone { 0.36 } else { 0.4 }, 8.0 * u), 2.4 * u, lit);
    if halftone {
        // The visualizer's cloud of dots.
        let (mx, my) = (page.right() - 29.0 * u, page.y + 13.0 * u);
        for (x, y) in (-4..=4).flat_map(|y| (-4..=4).map(move |x| (x as f32, y as f32))) {
            let away = (x * x + y * y).sqrt();
            if away <= 4.2 {
                ui.g.circle(mx + x * 3.1 * u, my + y * 3.1 * u, 1.35 * u * (1.1 - away / 5.0), accent);
            }
        }
    }
    let gap = 5.0 * u;
    let size = (page.w - 14.0 * u - 2.0 * gap) / 3.0;
    let top = page.y + 25.0 * u;
    let high = size.min(page.bottom() - top - 5.0 * u).max(4.0);
    for i in 0..3 {
        let c = rect(page.x + 7.0 * u + i as f32 * (size + gap), top, size, high);
        let tone = if halftone { accent.mix(Color::hex(if light { 0xFFF0F1EE } else { 0xFF161716 }), 0.35 + 0.2 * i as f32) } else { ink(0.34 - 0.07 * i as f32) };
        ui.g.fill(c, 3.5 * u, tone);
    }
    let back = match (halftone, light) {
        (true, false) => Color::hex(0xFF181918),
        (true, true) => white(1.0),
        (false, true) => white(0.6),
        _ => black(0.3),
    };
    ui.g.fill(player, 5.0 * u, back);
    ui.g.fill(rect(player.x + 4.0 * u, player.y + 3.5 * u, 7.0 * u, 7.0 * u), 1.6 * u, ink(0.45));
    ui.g.circle(player.mid().0, player.mid().1, 3.4 * u, lit);
    ui.g.fill(rect(player.right() - 22.0 * u, player.y + 6.0 * u, 17.0 * u, 2.4 * u), 1.2 * u, ink(0.3));
    ui.g.pop_layer();
    ui.g.edge(b, 11.0, 1.0, round_ink(0.13));
    if pick > 0.01 {
        ui.g.edge(b.inset(-3.3), 14.0, 2.2, round_ink(0.95 * pick));
        let (x, y) = (b.right() - 14.0, b.y + 14.0);
        ui.g.push_move(scaled(pick, x, y));
        ui.g.circle(x, y, 8.5, round_ink(1.0));
        let c = if on_light { white(1.0) } else { Color::hex(0xFF101014) };
        ui.g.line((x - 3.6, y + 0.2), (x - 1.0, y + 2.8), 2.0, c);
        ui.g.line((x - 1.0, y + 2.8), (x + 3.8, y - 2.6), 2.0, c);
        ui.g.pop_move();
    }
}

/// A wheel (hue around, stronger toward the rim) and a bar beside it for how bright.
fn wheel(ui: &mut Ui, k: Id, at: (f32, f32), c: &mut [f32; 3]) {
    const D: f32 = 168.0;
    const RING: f32 = 8.0;
    let (x, y) = at;
    let reach = D / 2.0 - 1.0 - RING;
    let (mx, my) = (x + D / 2.0, y + D / 2.0);
    ui.g.color_wheel(rect(x, y, D, D));
    if c[2] < 1.0 {
        ui.g.circle(mx, my, D / 2.0 - 1.0, Color::rgb(0.0, 0.0, 0.0).alpha(1.0 - c[2]));
    }
    let bar = rect(x + D + 20.0, y, 16.0, D);
    ui.g.fill_fade(bar, 8.0, (0.0, bar.y), (0.0, bar.bottom()), &[(0.0, look::from_hsv([c[0], c[1], 1.0])), (1.0, Color::hex(0xFF000000))]);
    let got = ui.press(k, rect(x, y, D + 10.0, D));
    if got.down {
        let (dx, dy) = (ui.mouse.0 - mx, ui.mouse.1 - my);
        let far = dx.hypot(dy);
        if far > 0.5 {
            c[0] = (dy.atan2(dx).to_degrees() + 360.0) % 360.0;
        }
        c[1] = (far / reach).clamp(0.0, 1.0);
    }
    if ui.press(k ^ 1, rect(bar.x - 8.0, y, 32.0, D)).down {
        c[2] = 1.0 - ((ui.mouse.1 - y - RING) / (D - 2.0 * RING)).clamp(0.0, 1.0);
    }
    let color = look::from_hsv(*c);
    let knob = |ui: &mut Ui, kx: f32, ky: f32, r: f32| {
        ui.g.circle(kx, ky, r + 2.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.5));
        ui.g.circle(kx, ky, r + 1.1, Color::rgb(1.0, 1.0, 1.0));
        ui.g.circle(kx, ky, r - 1.1, color);
    };
    let a = c[0].to_radians();
    knob(ui, mx + a.cos() * c[1] * reach, my + a.sin() * c[1] * reach, RING);
    knob(ui, bar.x + 8.0, y + RING + (1.0 - c[2]) * (D - 2.0 * RING), RING - 1.0);
}

/// Making or changing a theme. None while that goes on; then whether the settings changed.
fn theme_editor(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings, e: &mut crate::app::ThemeEdit, light: bool) -> Option<bool> {
    let p = ui.p;
    r.y += 8.0;
    r.line(ui, 16.0);
    let (x, y) = (r.x + 17.0, r.y + 14.0);
    let colors = (look::from_hsv(e.main), look::from_hsv(e.second));
    preview(ui, rect(x - 4.0, y, 194.0, 118.0), s.halftone(), light, colors, 0.0);
    let (_, enter) = ui.input(id("theme name"), rect(x, y + 128.0, 190.0, 36.0), &mut e.name, t("Name"), 14.0, None);
    let (a, b) = (ui.small_width(t("Save"), true), ui.small_width(t("Cancel"), false));
    let save = ui.small(id("theme save"), t("Save"), Some(&icons::CHECK), rect(x, y + 176.0, a, 36.0), true, false);
    let cancel = ui.small(id("theme cancel"), t("Cancel"), None, rect(x + a + 6.0, y + 176.0, b, 36.0), false, false);
    let delete = e.id.is_some() && ui.icon_button(id("theme delete"), &icons::REMOVE, rect(x + a + b + 8.0, y + 177.0, 34.0, 34.0), 14.0, t("Delete this theme"), false);
    ui.g.text(t("Main color"), rect(x + 216.0, y, 200.0, 18.0), &Font::new(12.5, 500), p.subtle);
    wheel(ui, id("wheel main"), (x + 216.0, y + 27.0), &mut e.main);
    let mut high = 214.0;
    if !s.halftone() {
        // Beside it, where there's room; else under it.
        let wide = r.w > 670.0;
        let (wx, wy) = if wide { (x + 444.0, y) } else { (x + 216.0, y + 214.0) };
        ui.g.text(t("Gradient end color"), rect(wx, wy, 200.0, 18.0), &Font::new(12.5, 500), p.subtle);
        wheel(ui, id("wheel second"), (wx, wy + 27.0), &mut e.second);
        if !wide {
            high += 200.0;
        }
    }
    r.y = y + high;
    if save || enter {
        let name = e.name.text.trim().chars().take(24).collect::<String>();
        let name = if name.is_empty() { tf("Theme {0}", &[&(s.own_themes.len() + 1)]) } else { name };
        let theme = ColorTheme { id: e.id.clone().unwrap_or_else(|| format!("{:016x}{:016x}", crate::app::dice(), crate::app::dice())), name, main: look::hex_of(colors.0), second: look::hex_of(colors.1), is_own: true };
        match s.own_themes.iter_mut().find(|o| o.id == theme.id) {
            Some(o) => *o = theme.clone(),
            None => s.own_themes.push(theme.clone()),
        }
        use_theme(s, Some(&theme));
        return Some(true);
    }
    if delete {
        s.own_themes.retain(|o| Some(&o.id) != e.id.as_ref());
        if s.theme_id == e.id {
            use_theme(s, None);
        }
        return Some(true);
    }
    let _ = app;
    cancel.then_some(false)
}

/// What Liquid Glass is like.
fn glass(ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    let pc = |v: f64| format!("{v:.0}%");
    r.label(ui, "Liquid glass");
    r.card(ui);
    let mut hit = r.slide(ui, &icons::DROP, "Frost", "Clear like a window, or milky like ice", &mut s.glass_frost, (0.0, 100.0, 5.0), pc);
    hit |= r.slide(ui, &icons::LAYERS, "Depth", "How thick it is: a thick rim bends more of what's behind it", &mut s.glass_depth, (0.0, 100.0, 5.0), pc);
    hit |= r.slide(ui, &icons::SPARK, "Edge light", "It comes in at the top and leaves at the bottom", &mut s.glass_light, (0.0, 100.0, 5.0), pc);
    hit |= r.slide(ui, &icons::MOON, "Darkness", "Darker is easier to read, clearer shows more of the background", &mut s.glass_dark, (0.0, 100.0, 5.0), pc);
    hit |= r.slide(ui, &icons::ROUNDED, "Corners", "", &mut s.glass_round, (6.0, 28.0, 1.0), |v| format!("{v:.0}"));
    let came = Settings::default();
    let of = |s: &Settings| [s.glass_frost, s.glass_depth, s.glass_light, s.glass_dark, s.glass_round];
    let changed = of(s) != of(&came);
    if r.only(ui, changed).button(ui, &icons::UNDO, "Reset to default", "Restores the original settings of this section", (Some(&icons::UNDO), "Reset")) {
        [s.glass_frost, s.glass_depth, s.glass_light, s.glass_dark, s.glass_round] = of(&came);
        hit = true;
    }
    hit
}

/// Which colors come from the cover, and how they come out.
fn cover_colors(ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    r.label(ui, "Colors from the cover");
    r.card(ui);
    let mut hit = r.choice(ui, &icons::PALETTE, "Preferred color", "", &mut s.cover_color, &[("most", "Main"), ("vivid", "Most vivid"), ("bright", "Brightest"), ("deep", "Darkest")]);
    hit |= r.slide(ui, &icons::DROP, "Saturation", "0% is gray", &mut s.cover_colorful, (0.0, 200.0, 5.0), |v| format!("{v:.0}%"));
    hit |= r.slide(ui, &icons::SUN, "Brightness", "", &mut s.cover_bright, (-100.0, 100.0, 5.0), |v| if v == 0.0 { "0".into() } else { format!("{v:+.0}") });
    let came = Settings::default();
    let changed = (s.cover_color.as_str(), s.cover_colorful, s.cover_bright) != (came.cover_color.as_str(), came.cover_colorful, came.cover_bright);
    if r.only(ui, changed).button(ui, &icons::UNDO, "Reset to default", "Restores the original settings of this section", (Some(&icons::UNDO), "Reset")) {
        (s.cover_color, s.cover_colorful, s.cover_bright) = (came.cover_color, came.cover_colorful, came.cover_bright);
        hit = true;
    }
    hit
}

fn appearance(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    let mut s = app.set.clone();
    let mut hit = false;
    r.part("look");
    r.end(ui);
    // The one big choice.
    let light = app.is_light();
    let accent = app.accent(false);
    let mood = app.mood().map(|m| (m.main.map_or(accent, |c| accent.mix(c.0, c.1)), m.b));
    let dynamic = mood.unwrap_or((Color::hex(0xFFB9A8FF), Color::hex(0xFF16122A)));
    let color = |c: &str| look::parse_color(c).unwrap_or_default();
    let themes: Vec<(Option<ColorTheme>, (Color, Color))> = std::iter::once((None, dynamic))
        .chain(THEMES.iter().map(|c| (Some(ColorTheme { id: c.0.into(), name: t(c.1).into(), main: c.2.into(), second: c.3.into(), is_own: false }), (color(c.2), color(c.3)))))
        .chain(s.own_themes.iter().map(|c| (Some(c.clone()), (color(&c.main), color(&c.second)))))
        .collect();
    let picked = if s.look_color_mode != "theme" && s.backdrop_mode != "color" { 0 } else { themes.iter().position(|c| c.0.as_ref().is_some_and(|c| Some(&c.id) == s.theme_id.as_ref())).unwrap_or(0) };
    let box_ = rect(r.x, r.y, r.w, 206.0);
    ui.plate(box_, 18.0, p.card);
    let w = (r.w - 10.0) / 2.0;
    let at = ui.glide(id("look at"), if s.halftone() { 0.0 } else { w }, 260.0);
    ui.g.fill(rect(r.x + 5.0 + at, r.y + 5.0, w, 196.0), 14.0, p.selected);
    ui.slide(id("looks"), (r.x, r.y), p.raised, false);
    for (n, (key, name)) in [("halftone", "Halftone"), ("glass", "Liquid glass")].into_iter().enumerate() {
        let b = rect(r.x + 5.0 + n as f32 * w, r.y + 5.0, w, 196.0);
        let k = id(("look", n));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let pick = ui.glide(k ^ 1, if s.look == key { 1.0 } else { 0.0 }, 240.0);
        preview(ui, rect(b.x + 5.0, b.y + 5.0, w - 10.0, 156.0), n == 0, light, themes[picked].1, pick);
        ui.g.text(t(name), rect(b.x, b.y + 168.0, w, 22.0), &Font::new(14.0, 700).center(), p.text);
        if got.clicked && s.look != key {
            s.look = key.into();
            hit = true;
        }
    }
    ui.slide_end();
    r.y += 221.0;
    r.card(ui);
    hit |= r.choice(ui, &icons::SUN, "Dark or light", "Cinema and the miniplayer stay dark", &mut s.light_mode, &[("dark", "Dark"), ("light", "Light"), ("windows", SAME)]);
    let now = LANGUAGES.iter().find(|l| l.0 == s.language).map_or(t(SAME), |l| l.1);
    r.pick(app, ui, &icons::GLOBE, "Language", "", now, |_| {
        std::iter::once(("windows", t(SAME))).chain(LANGUAGES.iter().map(|l| (l.0, l.1))).map(|(code, name)| Item::Do(&icons::GLOBE, name.to_string(), Box::new(move |a: &mut App| {
            a.set.language = code.to_string();
            crate::lang::set(code);
            a.save_settings();
        }))).collect()
    });
    r.label(ui, "Color theme");
    r.card(ui);
    let cell = (r.w - 18.0) / 4.0;
    let place = |n: usize, y: f32| rect(r.x + 9.0 + (n % 4) as f32 * cell, y + 4.0 + (n / 4) as f32 * 126.0, cell, 126.0);
    ui.slide(id("themes"), (r.x, r.y), p.raised, false);
    for (n, (theme, colors)) in themes.iter().enumerate() {
        let b = place(n, r.y);
        let k = id(("theme", n));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let pick = ui.glide(k ^ 1, if n == picked { 1.0 } else { 0.0 }, 240.0);
        preview(ui, rect(b.x + 5.0, b.y + 5.0, cell - 10.0, 88.0), s.halftone(), light, *colors, pick);
        ui.g.text(theme.as_ref().map_or(t("Dynamic"), |c| &c.name), rect(b.x + 10.0, b.y + 97.0, cell - 40.0, 18.0), &Font::new(12.5, 600), p.text);
        let own = theme.as_ref().filter(|t| t.is_own);
        if let Some(o) = own.filter(|_| ui.icon_button(k ^ 3, &icons::EDIT, rect(b.right() - 30.0, b.y + 95.0, 22.0, 22.0), 10.0, t("Edit this theme"), false)) {
            let mut e = crate::app::ThemeEdit { id: Some(o.id.clone()), main: look::to_hsv(colors.0), second: look::to_hsv(colors.1), ..Default::default() };
            e.name.set(&o.name);
            app.theme_edit = Some(e);
        } else if got.clicked {
            use_theme(&mut s, theme.as_ref());
            hit = true;
        }
    }
    // The last one makes a new theme, starting from the one in use.
    let b = place(themes.len(), r.y);
    let k = id("theme new");
    let got = ui.press(k, b);
    ui.light(k, b, 14.0, got.hover);
    ui.slide_end();
    let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 80.0);
    ui.g.fill(c, 11.0, p.text.alpha(0.05));
    ui.g.edge(c, 11.0, 1.2, p.text.alpha(0.2));
    let (mx, my) = c.mid();
    ui.g.line((mx - 8.0, my), (mx + 8.0, my), 2.4, p.text.alpha(0.85));
    ui.g.line((mx, my - 8.0), (mx, my + 8.0), 2.4, p.text.alpha(0.85));
    ui.g.text(t("New theme"), rect(b.x + 10.0, b.y + 97.0, cell - 20.0, 18.0), &Font::new(12.5, 600), p.text);
    if got.clicked {
        app.theme_edit = Some(crate::app::ThemeEdit { main: look::to_hsv(themes[picked].1.0), second: look::to_hsv(themes[picked].1.1), ..Default::default() });
    }
    r.y += (themes.len() + 1).div_ceil(4) as f32 * 126.0 + 4.0;
    // The last one stays until it's folded away.
    let editing = app.theme_edit.is_some();
    let there = ui.glide(id("theme unfolds"), if editing { 1.0 } else { 0.0 }, FOLD);
    if let Some(mut e) = app.theme_edit.take().or_else(|| app.theme_left.take()).filter(|_| editing || there > 0.0) {
        let out = r.unfold(ui, id("theme editor"), there, editing, |r, ui| theme_editor(app, ui, r, &mut s, &mut e, light));
        if editing && out.is_none() { app.theme_edit = Some(e) } else { app.theme_left = Some(e) }
        hit |= out.unwrap_or(false);
    }
    r.end(ui);
    r.fold(ui, "glass", !s.halftone(), |r, ui| {
        hit |= glass(ui, r, &mut s);
        r.end(ui);
    });
    let of_cover = if s.halftone() { s.look_color_mode != "theme" } else { true };
    r.fold(ui, "cover colors", of_cover, |r, ui| {
        hit |= cover_colors(ui, r, &mut s);
        r.end(ui);
    });
    r.fold(ui, "background", !s.halftone(), |r, ui| {
        r.label(ui, "Background");
        r.card(ui);
        let pc = |v: f64| format!("{v:.0}%");
        let of_cover = s.backdrop_mode != "color";
        r.fold(ui, "tint", of_cover, |r, ui| hit |= r.slide(ui, &icons::PALETTE, "Tint", "How strongly the cover's own colors tint it", &mut s.backdrop_tint, (0.0, 100.0, 1.0), pc));
        hit |= r.slide(ui, &icons::SUN, "Brightness", "Darker is easier to read; brighter shows more of the cover", &mut s.backdrop_brightness, (0.0, 100.0, 1.0), pc);
        // (There's no cover behind a theme's two colors.)
        hit |= r.only(ui, of_cover).heavy().switch(ui, &icons::LAYERS, "Motion", "The cover turns slowly in 3D behind everything", &mut s.backdrop_motion);
        let on = s.backdrop_motion && of_cover;
        hit |= r.only(ui, on).slide(ui, &icons::SPEED, "Motion frame rate", "Lower saves power; higher is smoother", &mut s.backdrop_motion_fps, (5.0, 120.0, 5.0), |v| format!("{v:.0} FPS"));
        if r.button(ui, &icons::UNDO, "Reset to default", "Restores the original settings of this section", (Some(&icons::UNDO), "Reset")) {
            (s.backdrop_tint, s.backdrop_brightness, s.backdrop_motion, s.backdrop_motion_fps) = (50.0, 50.0, false, 30.0);
            hit = true;
        }
        r.end(ui);
    });
    r.part("look");
    r.label(ui, "Animations");
    r.card(ui);
    hit |= r.choice(ui, &icons::TUNE, "Visualizer on Home", "Moves with what plays, in your color", &mut s.home_visual, &[("wave", "Waves"), ("bars", "Bars"), ("dots", "Dots")]);
    r.part("mark");
    hit |= r.choice(ui, &icons::VOLUME, "Playing indicator", "In lists and in the queue", &mut s.playing_mark, &[("wave", "Waveform"), ("bars", "Bars"), ("speaker", "Speaker")]);
    r.part("library");
    r.label(ui, "Library");
    r.card(ui);
    hit |= r.choice(ui, &icons::SORT, "Order", "Drag playlists and albums in your Library to put them in your own order", &mut s.library_order, &[("own", "Your order"), ("az", "A to Z"), ("added", "Newest first")]);
    let mut as_ = if s.library_list { "list" } else { "grid" }.to_string();
    if r.choice(ui, &icons::GRID, "View", "", &mut as_, &[("grid", "Grid"), ("list", "List")]) {
        s.library_list = as_ == "list";
        hit = true;
    }
    let some = !s.library_custom.is_empty();
    if r.only(ui, some).sure(ui, &icons::UNDO, "Forget your order", "Everything goes back to where the Library puts it by itself", (Some(&icons::UNDO), "Reset"), "Sure?") {
        s.library_custom.clear();
        hit = true;
    }
    if hit {
        s.language = app.set.language.clone();
        app.set = s;
        app.reload_look();
    }
}

// ---------------------------------------------------------------- Covers

fn covers(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    r.part("mixes");
    r.label(ui, "Mixes");
    r.card(ui);
    let mut hit = r.switch(ui, &icons::DOTS, "Dotted", "The picture as dots in one color. Off shows it in full", &mut s.mix_dots);
    hit |= r.switch(ui, &icons::PALETTE, "Dynamic Color", "In the background's color, changing along with it", &mut s.mix_dynamic);
    hit |= r.switch(ui, &icons::LETTERS, "Name on the cover", "The mix's name in big letters", &mut s.mix_names);
    let mut own = s.mix_own;
    if r.switch(ui, &icons::PICTURE, "Your own picture", "One picture of yours on every mix", &mut own) {
        if own {
            app.actions.push(crate::app::WindowAction::PickMix);
        } else {
            s.mix_own = false;
            hit = true;
        }
    }
    r.part("lists");
    r.label(ui, "Playlists without a picture");
    r.card(ui);
    hit |= r.switch(ui, &icons::DOTS, "Dotted", "Yield's covers as dots, like the mixes", &mut s.list_dots);
    hit |= r.switch(ui, &icons::PALETTE, "Dynamic Color", "In the background's color, changing along with it", &mut s.list_dynamic);
    hit |= r.switch(ui, &icons::LETTERS, "Name on the cover", "The playlist's name in big letters", &mut s.list_names);
    r.part("genres");
    r.label(ui, "Genre cards, in Explore");
    r.card(ui);
    hit |= r.switch(ui, &icons::DOTS, "Dotted", "Drawn in dots. Off is a plain color", &mut s.genre_dots);
    hit |= r.switch(ui, &icons::PALETTE, "Dynamic Color", "In the background's color instead of each genre's own", &mut s.genre_dynamic);
    hit |= r.switch(ui, &icons::GLOBE, "Icons", "A picture of the genre, like a guitar for Blues", &mut s.genre_icons);
    hit |= r.switch(ui, &icons::LETTERS, "Names", "The genre's name in big letters", &mut s.genre_names);
    r.part("corner");
    r.label(ui, "Library");
    r.card(ui);
    hit |= r.switch(ui, &icons::PICTURE, "Logo of the service on covers", "In the corner of playlists and albums that came from another app", &mut s.service_corner);
    if hit {
        app.set = s;
        app.save_settings();
    }
}

// ---------------------------------------------------------------- Recommendations

fn taste(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.taste.clone();
    let p = ui.p;
    r.card(ui);
    let fresh = |v: f64| t(if v == 0.0 { "Only known" } else if v < 35.0 { "Familiar" } else if v <= 65.0 { "Balanced" } else if v < 100.0 { "Mostly new" } else { "Only new" }).to_string();
    let depth = |v: f64| t(if v < 20.0 { "Hits only" } else if v < 45.0 { "Hits" } else if v <= 55.0 { "Balanced" } else if v <= 80.0 { "Deeper" } else { "Deep cuts" }).to_string();
    let mut hit = r.slide(ui, &icons::SPARK, "Familiar or new", "How much of your mixes you haven't heard yet", &mut s.fresh, (0.0, 100.0, 5.0), fresh);
    hit |= r.slide(ui, &icons::SORT, "Hits or deep cuts", "What everybody plays, or songs and artists fewer people know", &mut s.depth, (0.0, 100.0, 5.0), depth);
    hit |= r.choice(ui, &icons::GLOBE, "Discovery range", "Close stays with artists much like yours. Far goes on to the ones like those", &mut s.reach, &[("close", "Close"), ("normal", "Normal"), ("far", "Far")]);
    hit |= r.choice(ui, &icons::ARTIST, "Artist repeats in a mix", "How often the same artist may appear", &mut s.repeats, &[("little", "Rarely"), ("normal", "Normal"), ("lots", "Often")]);
    hit |= r.choice(ui, &icons::CLOCK, "Adapts to your taste", "Quickly: this week counts most. Slowly: the last few months do", &mut s.pace, &[("slow", "Slowly"), ("normal", "Normal"), ("quick", "Quickly")]);
    let mut n = s.mix_length as f64;
    hit |= r.slide(ui, &icons::PLAYLIST, "Songs in a mix", "", &mut n, (15.0, 100.0, 5.0), |v| tf("{0} songs", &[&(v as usize)]));
    s.mix_length = n as usize;
    hit |= r.switch(ui, &icons::NOTE, "Explicit songs", "Off keeps them out of mixes, radio and Explore", &mut s.explicit);
    r.label(ui, "AI music");
    r.card(ui);
    let mut ai = r.switch(ui, &icons::NOT_INTERESTED, "Hide AI music", "Out of Search, Explore, Home, mixes and radio. In your playlists, albums and library it's gray and doesn't play", &mut s.ai_hide);
    ai |= r.switch(ui, &icons::NOTE, "Show the AI tag", "A small AI next to the title, like the E for explicit songs", &mut s.ai_tag);
    ai |= r.switch(ui, &icons::HELP, "Also use a community list", "People keep it by hand. It can be wrong", &mut s.ai_list);
    r.line(ui, 16.0);
    r.words(ui, t("Yield doesn't guess: it asks YouTube whether a song has its AI label. YouTube hasn't come to every song yet, so some are missing."), 21.0, 11.0, p.subtle);
    let (asked, made, wait) = crate::ai::so_far();
    if asked > 0 && (s.ai_hide || s.ai_tag) {
        r.y -= 8.0;
        let mut words = tf("{0} songs asked about so far, {1} have the label.", &[&asked, &made]);
        if let Some(m) = wait {
            words += " ";
            words += &tf("Yield asks slowly: it goes on in {0} min.", &[&m]);
        }
        r.words(ui, &words, 21.0, 11.0, p.subtle);
    }
    r.y += 8.0;
    hit |= ai;
    if hit {
        app.set.taste = s.clone();
        app.taste_changed = Some(std::time::Instant::now());
        app.save_settings();
        hit = false;
    }
    if ai {
        app.ai_changed();
    }
    styles(app, ui, r);
    turned_down(app, ui, r);
    skipped(app, ui, r);
    new_music(app, ui, r);
    s = app.set.taste.clone();
    r.label(ui, "Recommendations are based on");
    r.card(ui);
    hit |= r.switch(ui, &icons::PLAY, "Songs you play", "A whole song counts more than half of one", &mut s.use_plays);
    hit |= r.switch(ui, &icons::NEXT, "Songs you skip", "A song you skip again and again isn't picked anymore. An artist only counts less if you skip most of their songs", &mut s.use_skips);
    hit |= r.switch(ui, &icons::HEART, "Liked Songs", "", &mut s.use_liked);
    hit |= r.switch(ui, &icons::PLAYLIST, "Your playlists", "", &mut s.use_playlists);
    if r.sure(ui, &icons::HISTORY, "Listening history", "Kept on this PC only. It also keeps shuffle fresh", (Some(&icons::REMOVE), "Clear"), "Forget it all?") {
        let old = std::mem::take(&mut app.listening);
        let months = crate::month::forget();
        store::save("listening.json", &app.listening);
        let cleared = app.sync_cleared(store::now_iso());
        app.offer(t("Listening history cleared. Click to undo"), move |a| {
            crate::month::remember(months);
            a.listening = old;
            a.sync_cleared(cleared);
            store::save("listening.json", &a.listening);
        });
    }
    r.label(ui, "Sections on Home");
    r.card(ui);
    hit |= r.choice(ui, &icons::AGAIN, "New picks", "The round arrow on Home gets new ones any time", &mut s.new_picks, &[("daily", "Every day"), ("start", "Every start"), ("asked", "When I ask")]);
    for (n, (key, name, about)) in crate::home::ROWS.iter().enumerate() {
        r.line(ui, 20.0);
        let on = !s.hidden_rows.iter().any(|h| h == key);
        ui.g.text(t(name), rect(r.x + 21.0, r.y + 11.0, r.w - 120.0, 20.0), &Font::new(14.0, 700), p.text);
        ui.g.text(t(about), rect(r.x + 21.0, r.y + 32.0, r.w - 120.0, 18.0), &Font::new(12.5, 500), p.subtle);
        if ui.toggle(id(("row", n)), r.x + r.w - 61.0, r.y + 19.0, on) {
            if on { s.hidden_rows.push(key.to_string()) } else { s.hidden_rows.retain(|h| h != key) }
            hit = true;
        }
        r.y += 62.0;
    }
    r.label(ui, "Explore and autoplay");
    r.card(ui);
    let now = if s.charts.len() == 2 { t(explore::country_name(&s.charts)).to_string() } else { t(SAME).into() };
    r.pick(app, ui, &icons::GLOBE, "Charts", "Whose top albums and artists Explore shows", &now, |_| {
        std::iter::once(("", SAME)).chain(explore::COUNTRIES).map(|(code, name)| Item::Do(&icons::GLOBE, t(name).into(), Box::new(move |a: &mut App| {
            a.set.taste.charts = code.into();
            a.save_settings();
            a.load_explore();
        }))).collect()
    });
    let mut plain = r.switch(ui, &icons::NEXT, "Keep playing", "When the queue runs out, songs picked for you go on", &mut s.keep_playing);
    plain |= r.switch(ui, &icons::SHUFFLE, "Fresh shuffle", "Songs you haven't heard lately come first. Off is pure chance", &mut s.fresh_shuffle);
    plain |= r.switch(ui, &icons::BOLT, "Smart shuffle", "Click shuffle twice, and songs like the ones in the list are mixed in", &mut s.smart_shuffle);
    let mut every = s.smart_every.to_string();
    let on = s.smart_shuffle;
    if r.only(ui, on).choice(ui, &icons::SORT, "Songs mixed in", "One in every few songs comes from outside the list", &mut every, &[("2", "1 in 3"), ("3", "1 in 4"), ("4", "1 in 5")]) {
        s.smart_every = every.parse().unwrap_or(2);
        plain = true;
    }
    r.end(ui);
    let words = t("Back to how it came");
    let w = ui.small_width(words, true);
    if ui.small_sure(id("taste reset"), words, t("Reset it all?"), Some(&icons::UNDO), rect(r.x, r.y, w, 36.0), false) {
        s = Default::default();
        hit = true;
    }
    r.y += 50.0;
    if hit || plain {
        s.charts = app.set.taste.charts.clone();
        app.set.taste = s;
        app.save_settings();
        if hit {
            app.learn_habits();
            app.taste_changed = Some(std::time::Instant::now());
        }
    }
}

/// A small chip that can be clicked away. Returns whether it was, and where the next one goes.
fn chip_row(ui: &mut Ui, r: &mut Rows, chips: &[(String, String, bool)], key: &str, close: bool) -> Option<usize> {
    let p = ui.p;
    let f = Font::new(12.5, 600);
    let (mut x, mut hit) = (r.x + 21.0, None);
    for (n, (name, detail, off)) in chips.iter().enumerate() {
        let nw = ui.g.measure(name, &f, 0.0).0.min(300.0);
        let dw = if detail.is_empty() { 0.0 } else { ui.g.measure(detail, &f, 0.0).0.min(200.0) + 6.0 };
        let w = nw + dw + 26.0 + if close { 17.0 } else { 0.0 };
        if x + w > r.x + r.w - 14.0 && x > r.x + 21.0 {
            x = r.x + 21.0;
            r.y += 37.0;
        }
        let b = rect(x, r.y, w, 31.0);
        let k = id((key, n));
        let got = ui.press(k, b);
        let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let o = if *off { 0.45 } else { 1.0 };
        ui.g.fill(b.inset(1.0), 9.0, p.chip.fade(o));
        ui.g.fill(b.inset(1.0), 9.0, p.hover.fade(h));
        ui.pane_edge(b, 10.0);
        ui.g.text_mid(name, rect(x + 13.0, b.y, nw + 1.0, b.h), &f, p.text.fade(o));
        if *off {
            ui.g.fill(rect(x + 12.0, b.mid().1, nw + 2.0, 1.2), 0.6, p.text.fade(0.6));
        }
        if dw > 0.0 {
            ui.g.text_mid(detail, rect(x + 19.0 + nw, b.y, dw - 5.0, b.h), &f, p.subtle);
        }
        if close {
            ui.g.icon(&icons::CLOSE, rect(b.right() - 24.0, b.y, 12.0, b.h), 7.5, p.subtle);
        }
        if got.clicked {
            hit = Some(n);
        }
        x += w + 6.0;
    }
    r.y += 37.0;
    hit
}

fn styles(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    app.learn_styles();
    let p = ui.p;
    r.label(ui, "Types of music");
    r.card(ui);
    let share = |app: &App, s: &str| app.style_shares.get(s).copied().unwrap_or(0.0);
    // Yours first; anything you've asked for more or less of stays with them.
    let mut mine: Vec<&str> = tastes::STYLES.into_iter().filter(|s| share(app, s) >= 0.02 || matches!(app.style_state(s).as_str(), "more" | "less")).collect();
    mine.sort_by(|a, b| share(app, b).total_cmp(&share(app, a)));
    mine.truncate(8);
    const STATES: [(&str, &str); 4] = [("never", "Never"), ("less", "Less"), ("normal", "Normal"), ("more", "More")];
    let w = segments_width(ui, &STATES);
    for s in &mine {
        let part = share(app, s);
        let about = if part >= 0.005 { tf("{0}% of what you play", &[&((part * 100.0).round().max(1.0) as i32)]) } else { t("Not in what you play").into() };
        ui.g.text(t(s), rect(r.x + 21.0, r.y + 11.0, 250.0, 20.0), &Font::new(14.0, 700), p.text);
        ui.g.text(&about, rect(r.x + 21.0, r.y + 32.0, 250.0, 18.0), &Font::new(12.5, 500), p.subtle);
        let mut at = app.style_state(s);
        if segments(ui, id(("style", *s)), r.x + r.w - 21.0 - w, r.y + 13.0, &mut at, &STATES) {
            app.set_style(s, &at);
        }
        r.y += 61.0;
        r.line(ui, 20.0);
    }
    if app.styles_busy && mine.is_empty() {
        r.words(ui, t("Finding out what your artists make…"), 21.0, 12.0, p.subtle);
        r.y += 4.0;
    }
    r.words(ui, t("Click any of these to leave it out of everything picked for you"), 21.0, 13.0, p.subtle);
    r.y += 10.0;
    let others: Vec<&str> = tastes::STYLES.into_iter().filter(|s| !mine.contains(s)).collect();
    let chips: Vec<(String, String, bool)> = others.iter().map(|s| (t(s).to_string(), String::new(), app.style_state(s) == "never")).collect();
    if let Some(n) = chip_row(ui, r, &chips, "other style", false) {
        app.set_style(others[n], if chips[n].2 { "normal" } else { "never" });
    }
    r.y += 2.0;
}

fn turned_down(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    let y = r.label(ui, "Not interested");
    let all: Vec<tastes::Entry> = tastes::entries();
    if !all.is_empty() {
        let words = t("Allow all again");
        let w = ui.small_width(words, true);
        if ui.small_sure(id("allow all"), words, t("Allow it all?"), Some(&icons::UNDO), rect(r.x + r.w - w, y - 8.0, w, 32.0), true) {
            app.allow_all();
        }
    }
    r.card(ui);
    let said = if all.is_empty() { t("Nothing yet. Right-click a song, album, artist or mix and open Not Interested").to_string() } else { tf("{0} kept out of everything Yield picks. Click one to allow it again", &[&all.len()]) };
    r.words(ui, &said, 21.0, 12.0, p.subtle);
    r.y += 11.0;
    // (Types of music have their own place above.)
    let shown: Vec<tastes::Entry> = all.into_iter().filter(|e| e.kind != tastes::Not::Style).collect();
    if !shown.is_empty() {
        let chips: Vec<(String, String, bool)> = shown.iter().map(|e| (e.shown().to_string(), e.detail.clone(), false)).collect();
        if let Some(n) = chip_row(ui, r, &chips, "not", true) {
            app.allow_again(&shown[n]);
        }
        r.y += 2.0;
    }
}

/// What's left out because it was skipped too often.
fn skipped(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let all = crate::habits::now().list();
    if all.is_empty() {
        return;
    }
    r.label(ui, "Skipped too often");
    r.card(ui);
    r.words(ui, t("Yield doesn't pick these for now, because you keep skipping them. Click one to give it another chance"), 21.0, 12.0, ui.p.subtle);
    r.y += 11.0;
    let chips: Vec<(String, String, bool)> = all.iter().take(40).map(|(_, name, who)| (name.clone(), who.clone(), false)).collect();
    if let Some(n) = chip_row(ui, r, &chips, "skipped", true) {
        app.another_chance(&all[n].0);
    }
    r.y += 2.0;
}

fn new_music(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    r.label(ui, "New music");
    r.card(ui);
    let (mut on, mut from) = (app.set.new_music, app.set.new_music_from.clone());
    let mut hit = r.switch(ui, &icons::BELL, "Notify me about new music", "An album, EP or single by an artist you follow. Yield looks every few hours", &mut on);
    hit |= r.only(ui, on).choice(ui, &icons::ARTIST, "From", "", &mut from, &[("followed", "Artists I follow"), ("played", "Also who I play a lot")]);
    if hit {
        (app.set.new_music, app.set.new_music_from) = (on, from);
        app.save_settings();
        if on {
            app.check_releases(false);
        }
    }
    let (a, b) = (ui.small_width(t("Check now"), true), ui.small_width(t("Show"), false));
    let (right, mid) = r.row(ui, &icons::ALBUM, "New releases", "Everything found so far, on one page", a + b + 8.0);
    let busy = app.releases.busy;
    let ab = rect(right - a - b - 8.0, mid - 18.0, a, 36.0);
    if ui.small(id("look now"), t("Check now"), Some(&icons::AGAIN), ab, false, false) && !busy {
        app.check_releases(true);
    }
    if ui.small(id("show releases"), t("Show"), None, rect(right - b, mid - 18.0, b, 36.0), false, false) {
        app.go(crate::app::View::Releases);
    }
    r.line(ui, 20.0);
    let who: Vec<(String, String)> = app.releases.artists.iter().filter(|a| a.is_chosen).map(|a| (a.id.clone(), a.name.clone())).collect();
    if who.is_empty() {
        r.words(ui, t("You don't follow anyone yet. The bell on an artist's page does it"), 21.0, 12.0, p.subtle);
        r.y += 11.0;
    } else {
        r.y += 12.0;
        let chips: Vec<(String, String, bool)> = who.iter().map(|w| (w.1.clone(), String::new(), false)).collect();
        if let Some(n) = chip_row(ui, r, &chips, "followed", true) {
            app.unfollow(&who[n].0);
        }
        r.y += 2.0;
    }
}

// ---------------------------------------------------------------- Your files, Import, Discord

fn files(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    r.card(ui);
    let n = app.locals.len();
    if n == 0 {
        r.row(ui, &icons::NOTE, "Your music", "No songs yet. Add some, or drop them in the folder: MP3, M4A, AAC, FLAC, OGG or WAV.", 0.0);
    } else {
        let about = if n == 1 { t("1 song").into() } else { tf("{0} songs", &[&n]) };
        if r.button(ui, &icons::NOTE, "Your music", &about, (Some(&icons::NOTE), "Show songs")) {
            app.go(crate::app::View::Local);
        }
    }
    let (a, b) = (ui.small_width(t("A folder…"), true), ui.small_width(t("Choose files…"), true));
    let (right, mid) = r.row(ui, &icons::ADD, "Add songs", "They're copied into the folder. You can also drop files or folders anywhere on Yield", a + b + 8.0);
    if ui.small(id("add folder"), t("A folder…"), Some(&icons::FOLDER), rect(right - b - 8.0 - a, mid - 18.0, a, 36.0), false, false) {
        app.actions.push(crate::app::WindowAction::PickMusic(true));
    }
    if ui.small(id("add files"), t("Choose files…"), Some(&icons::ADD), rect(right - b, mid - 18.0, b, 36.0), true, false) {
        app.actions.push(crate::app::WindowAction::PickMusic(false));
    }
    if r.button(ui, &icons::FOLDER, "Music folder", &local::folder().to_string_lossy(), (Some(&icons::OPEN), "Open")) {
        let _ = std::fs::create_dir_all(local::folder());
        crate::win::open(&local::folder().to_string_lossy());
    }
}

fn import(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    r.card(ui);
    let mut e = std::mem::take(&mut app.import);
    let link = links::parse(&e.text);
    let bw = ui.small_width(t("Import"), true);
    let y = r.y + 13.0;
    let words = e.text.trim().to_string();
    let good = (!words.is_empty()).then_some(link.is_some());
    let (_, enter) = ui.input_link(id("import"), rect(r.x + 21.0, y + 1.0, r.w - 53.0 - bw, 38.0), &mut e, t("Paste a link"), 14.0, good);
    app.import = e;
    let b = rect(r.x + r.w - 21.0 - bw, y, bw, 40.0);
    if link.is_none() {
        ui.off = true;
        ui.g.push_opacity(b.inset(-2.0), 0.45);
    }
    let go = ui.small(id("import go"), t("Import"), Some(&icons::DOWNLOAD), b, true, false);
    if link.is_none() {
        ui.g.pop_layer();
        ui.off = false;
    }
    r.y += 64.0;
    let hint = match &link {
        Some(l) => t(l.describe()).to_string(),
        None if words.is_empty() => t("Playlists and albums are added to your library. Songs play right away.").into(),
        None => t("That isn't a link Yield can open. Copy the share link of a playlist, album or song.").into(),
    };
    // (The service's logo stands before what was recognized.)
    let on = ui.glide(id("import service"), if link.is_some() { 1.0 } else { 0.0 }, 260.0);
    if let Some(l) = &link {
        ui.g.icon(l.service().small(), rect(r.x + 21.0, r.y - 1.0, 18.0, 20.0), 14.5, p.accent.fade(on));
    }
    r.words(ui, &hint, 22.0 + 25.0 * on, 0.0, if link.is_some() { p.accent } else { p.subtle });
    r.y += 12.0;
    if (go || enter) && link.is_some() {
        app.import();
    }
    r.label(ui, "Songs that weren't found");
    r.card(ui);
    let mut on = app.set.import_check;
    if r.switch(ui, &icons::CHECKS, "Verify songs after an import", "Each one is looked up on YouTube, and the ones that aren't there are listed here", &mut on) {
        app.set.import_check = on;
        app.save_settings();
    }
    let n = app.missing.len();
    if n == 0 {
        r.line(ui, 68.0);
        r.words(ui, t("None so far. Songs an import can't find show up here, so you can look for them yourself."), 15.0, 12.0, p.subtle);
        r.y += 12.0;
    } else {
        // All of them in one go, or from any of them on.
        let words = if n == 1 { t("1 song couldn't be found").to_string() } else { tf("{0} songs couldn't be found", &[&n]) };
        let (go, clear) = (ui.small_width(t("Review them"), true), 36.0);
        let (right, mid) = r.row(ui, &icons::SEARCH, &words, "Pick the right one for each, one after the other", go + clear + 8.0);
        if ui.small(id("missing go"), t("Review them"), Some(&icons::PLAY), rect(right - go, mid - 18.0, go, 36.0), true, false) {
            app.fix_missing(0);
        }
        if ui.icon_button(id("missing clear"), &icons::REMOVE, rect(right - go - 8.0 - clear, mid - 18.0, clear, 36.0), 14.0, t("Clear the list"), false) {
            let all = std::mem::take(&mut app.missing);
            store::save("missing-songs.json", &app.missing);
            app.offer(t("The list is empty. Click to bring it back"), move |a| {
                a.missing.splice(0..0, all);
                store::save("missing-songs.json", &a.missing);
            });
        }
        r.line(ui, 15.0);
        r.y += 6.0;
    }
    ui.slide(id("missing songs"), (r.x, r.y), p.raised, false);
    for (i, m) in app.missing.clone().iter().enumerate() {
        let b = rect(r.x + 8.0, r.y, r.w - 16.0, 54.0);
        r.y += 54.0;
        if !ui.sees(&b) {
            continue;
        }
        let k = id(("missing", i));
        let got = ui.press(k, b);
        ui.light(k, b, 12.0, ui.inside(&b));
        crate::screens::song_cover(app, ui, &m.track, rect(b.x + 11.0, b.y + 7.0, 40.0, 40.0), 8.0);
        ui.g.text(&m.track.title, rect(b.x + 63.0, b.y + 9.0, b.w - 180.0, 20.0), &Font::new(14.0, 700).of(Text::Songs), p.text);
        let line = if m.from.is_empty() { m.track.artist.clone() } else { format!("{} · {}", m.track.artist, tf("from “{0}”", &[&m.from])) };
        ui.g.text(&line, rect(b.x + 63.0, b.y + 29.0, b.w - 180.0, 18.0), &Font::new(12.0, 500), p.subtle);
        let at = |n: usize| rect(b.right() - 80.0 + 36.0 * n as f32, b.y + 11.0, 32.0, 32.0);
        let find = ui.icon_button(id(("missing search", i)), &icons::SEARCH, at(0), 13.0, t("Find the right one"), false);
        if ui.icon_button(id(("missing forget", i)), &icons::CLOSE, at(1), 10.0, t("Take it off the list"), false) {
            app.missing.remove(i);
            store::save("missing-songs.json", &app.missing);
            break;
        }
        if find || got.clicked {
            app.fix_missing(i);
        }
    }
    ui.slide_end();
    if n > 0 {
        r.y += 4.0;
    }
    if !app.linked.is_empty() {
        accounts(app, ui, r);
    }
}

/// Accounts at other services from when they could be linked: they can still be unlinked.
fn accounts(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    r.label(ui, "Linked accounts");
    r.card(ui);
    for l in app.linked.clone() {
        let many = if l.lists.len() == 1 { t("1 playlist").to_string() } else { tf("{0} playlists", &[&l.lists.len()]) };
        let words = t("Unlink");
        let w = ui.small_width(words, false);
        let name = if l.name.is_empty() { &l.service } else { &l.name };
        let (right, mid) = r.row(ui, l.service().map_or(&icons::LINK, |s| s.small()), name, &format!("{} · {many}", l.service), w);
        if ui.small_sure(id(("unlink", &l.who)), words, t("Sure? Its playlists go too"), None, rect(right - w, mid - 18.0, w, 36.0), true) {
            app.unlink(&l.who);
        }
    }
}

fn discord(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    let mut s = app.set.clone();
    r.card(ui);
    // The account it shows on, as soon as Discord has said which that is.
    app.meet_discord();
    let who = app.discord_account.clone();
    let top = r.y;
    let line = who.as_ref().map(|a| tf("Shows on {0}'s profile what you're listening to", &[&a.name]));
    let mut hit = r.switch(ui, if who.is_some() { &icons::NOTHING } else { &icons::DISCORD }, "Discord status", line.as_deref().unwrap_or("Shows what you’re listening to on your Discord profile"), &mut s.discord_rpc);
    if let Some(a) = who {
        let b = rect(r.x + 19.0, (top + r.y) / 2.0 - 18.0, 36.0, 36.0);
        crate::screens::cover(app, ui, Some(&a.picture), b, 18.0);
        // Whether it's on right now.
        let c = (b.right() - 4.5, b.bottom() - 4.5);
        let lit = ui.glide(id("discord on"), if s.discord_rpc { 1.0 } else { 0.0 }, 240.0);
        ui.g.circle(c.0, c.1, 7.5, p.floor);
        ui.g.circle(c.0, c.1, 5.0, p.faint.mix(Color::hex(0xFF35C46A), lit));
    }
    let on = s.discord_rpc;
    for (icon, title, about, v) in [
        (&icons::NOTE, "Show the song", "The title and artist", &mut s.discord_show_song),
        (&icons::PICTURE, "Show the album cover", "Off (or with the song hidden), just Yield’s icon", &mut s.discord_show_cover),
        (&icons::CLOCK, "Show the progress", "How far into the song you are, as a bar with the time", &mut s.discord_show_progress),
        (&icons::ALBUM, "Show the album", "Its name, under the artist", &mut s.discord_show_album),
        (&icons::ARTIST, "Show the artist's picture", "Small, in the corner of the cover. Off, Yield's icon is there", &mut s.discord_show_artist),
        (&icons::LINK, "Buttons", "Links to the song and to Yield. Discord shows them to others, not to you", &mut s.discord_buttons),
        (&icons::PAUSE, "Stay while paused", "Off, it goes away until the music plays again", &mut s.discord_while_paused),
    ] {
        hit |= r.only(ui, on).switch(ui, icon, title, about, v);
    }
    hit |= r.only(ui, on).choice(ui, &icons::ARTIST, "Next to your name", "In the lists of friends and members: listening to…", &mut s.discord_status, &[("app", "Yield"), ("song", "The song"), ("artist", "The artist")]);
    if hit {
        app.set = s;
        app.save_settings();
        app.show_discord();
    }
}

// ---------------------------------------------------------------- Storage and About

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{mb:.0} MB") }
}

fn storage(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    r.card(ui);
    let mut on = app.set.offline_mode;
    if r.switch(ui, &icons::OFFLINE, "Offline mode", "Only what's on this PC plays: downloads, your files and cached songs. Nothing is asked of the internet", &mut on) {
        app.set_offline(on);
    }
    app.measure_storage();
    let parts = [("Downloads", app.storage[0], 1.0), ("Your files", app.storage[1], 0.75), ("Song cache", app.storage[2], 0.55), ("Covers", app.storage[3], 0.38)];
    let total: u64 = parts.iter().map(|p| p.1).sum();
    r.card(ui);
    ui.g.text(t("On this PC"), rect(r.x + 21.0, r.y + 12.0, 300.0, 20.0), &Font::new(14.0, 700), p.text);
    ui.g.text(&size(total), rect(r.x + r.w - 221.0, r.y + 12.0, 200.0, 20.0), &Font::new(13.5, 700).right(), p.text);
    let bar = rect(r.x + 21.0, r.y + 43.0, r.w - 42.0, 12.0);
    ui.g.fill(bar, 6.0, p.raised);
    ui.g.push_round(bar, 6.0, 1.0);
    let (mut x, mut lx) = (bar.x, bar.x);
    for (name, bytes, tone) in parts.into_iter().filter(|p| p.1 > 0) {
        let w = bar.w * (bytes as f64 / total.max(1) as f64) as f32;
        ui.g.fill(rect(x, bar.y, w, bar.h), 0.0, p.accent.alpha(tone));
        x += w;
    }
    ui.g.pop_layer();
    for (name, bytes, tone) in parts.into_iter().filter(|p| p.1 > 0) {
        ui.g.circle(lx + 4.5, r.y + 75.0, 4.5, p.accent.alpha(tone));
        let n = ui.g.text(t(name), rect(lx + 17.0, r.y + 66.0, 160.0, 18.0), &Font::new(13.0, 500), p.subtle).0;
        let v = ui.g.text(&size(bytes), rect(lx + 23.0 + n, r.y + 66.0, 90.0, 18.0), &Font::new(13.0, 600), p.text).0;
        lx += n + v + 45.0;
    }
    r.y += 95.0;
    r.card(ui);
    let kept = offline::songs().len();
    if kept == 0 {
        r.row(ui, &icons::DOWNLOAD, "Downloaded songs", "None yet. Download a song from its menu, or a whole playlist with the arrow at the top of its page.", 0.0);
    } else if r.button(ui, &icons::DOWNLOAD, "Downloaded songs", &tf("{0} songs", &[&kept]), (Some(&icons::NOTE), "Show songs")) {
        app.go(crate::app::View::Downloads);
    }
    let mut on = app.set.download_lyrics;
    if r.switch(ui, &icons::LYRICS, "Download lyrics too", "Songs you download keep their lyrics, so they show without the internet", &mut on) {
        app.set.download_lyrics = on;
        app.save_settings();
        if on {
            app.download_lyrics(); // also for the ones that are here already
        }
    }
    if kept > 0 && r.sure(ui, &icons::REMOVE, "Remove all downloads", "The songs stay in your playlists, and play from the internet again", (Some(&icons::REMOVE), "Remove all"), "Remove them all?") {
        app.remove_downloads(&offline::songs());
    }
    let folder = offline::dir().to_string_lossy().replace('/', "\\");
    if r.button(ui, &icons::FOLDER, "Downloads folder", &folder, (Some(&icons::OPEN), "Open")) {
        let _ = std::fs::create_dir_all(&folder);
        crate::win::open(&folder);
    }
    let moved = crate::place::moved_to();
    let (a, b) = (if moved.is_some() { ui.small_width(t("Move back"), false) + 8.0 } else { 0.0 }, ui.small_width(t("Choose a folder…"), true));
    let (right, mid) = r.row(ui, &icons::STORAGE, "Change storage location", "Downloads, your files and the song cache move to a folder or drive of your choice, and Yield starts again", a + b);
    if moved.is_some() && ui.small(id("move back"), t("Move back"), None, rect(right - b - a, mid - 18.0, a - 8.0, 36.0), false, false) {
        app.move_storage(None);
    }
    if ui.small(id("move storage"), t("Choose a folder…"), Some(&icons::FOLDER), rect(right - b, mid - 18.0, b, 36.0), false, false) {
        app.actions.push(crate::app::WindowAction::PickStorage);
    }
    r.label(ui, "Song cache (managed automatically, without your downloads)");
    r.card(ui);
    const STEPS: [i64; 14] = [0, 5, 10, 25, 50, 100, 250, 500, 1024, 2048, 5120, 10240, 20480, 51200];
    let limit = app.set.cache_limit_mb;
    let about = if limit <= 0 { t("Off: songs play from memory and nothing is written to disk").to_string() } else { tf("{0} of {1} · keeps the songs you play most and the next one up", &[&size(app.storage[2]), &size(limit as u64 * (1 << 20))]) };
    if r.button(ui, &icons::HISTORY, "Recently played songs", &about, (Some(&icons::REMOVE), "Clear")) {
        crate::place::clear_cache();
        app.storage_at = None;
        app.done(t("Song cache cleared"));
    }
    let mut at = STEPS.iter().position(|s| *s >= limit).unwrap_or(13) as f64;
    if r.slide(ui, &icons::STORAGE, "Maximum size", "More lets the songs you replay start instantly", &mut at, (0.0, 13.0, 1.0), |v| if v == 0.0 { t("Off").into() } else { size(STEPS[v as usize] as u64 * (1 << 20)) }) {
        app.set.cache_limit_mb = STEPS[at as usize];
        crate::place::set_limit(app.set.cache_limit_mb);
        app.save_settings();
    }

    r.label(ui, "Cover and page cache");
    r.card(ui);
    // One of a few sizes. (A size of somebody's own, from the file, is the next one up.)
    let step = |r: &mut Rows, ui: &mut Ui, icon: &Icon, name: &str, about: &str, v: &mut i64, all: &[i64], none: &str| -> bool {
        let mut at = all.iter().position(|s| s == v).or_else(|| all.iter().position(|s| *s > *v)).unwrap_or(all.len() - 1) as f64;
        let none = t(none);
        let hit = r.slide(ui, icon, name, about, &mut at, (0.0, all.len() as f64 - 1.0, 1.0), |v| if all[v as usize] == 0 { none.into() } else { size(all[v as usize] as u64 * (1 << 20)) });
        if hit {
            *v = all[at as usize];
        }
        hit
    };
    let mut hit = step(r, ui, &icons::PICTURE, "Covers on disk", "Pages open faster with them. The ones fetched first go first", &mut app.set.covers_limit_mb, &crate::pages::COVERS, "No limit");
    hit |= step(r, ui, &icons::LAYERS, "Covers in memory", "More scrolls through long pages without covers coming back in, and takes more memory", &mut app.set.covers_held_mb, &crate::pages::HELD, "");
    hit |= step(r, ui, &icons::DOCS, "Pages on disk", "Albums, artists and playlists you opened show at once when you go back, also without the internet", &mut app.set.pages_limit_mb, &crate::pages::PAGES, "Off");
    if hit {
        app.use_limits();
        app.save_settings();
    }
    if r.button(ui, &icons::REMOVE, "Clear covers and pages", "They come back as you open them", (Some(&icons::REMOVE), "Clear")) {
        let _ = std::fs::remove_dir_all(store::LOCAL.join("covers"));
        let _ = std::fs::remove_dir_all(crate::pages::folder());
        app.images.clear();
        app.storage_at = None;
        app.done(t("Covers and pages cleared"));
    }
    let came = Settings::default();
    let changed = (app.set.covers_limit_mb, app.set.covers_held_mb, app.set.pages_limit_mb) != (came.covers_limit_mb, came.covers_held_mb, came.pages_limit_mb);
    if r.only(ui, changed).button(ui, &icons::UNDO, "Reset to default", "Restores the original settings of this section", (Some(&icons::UNDO), "Reset")) {
        (app.set.covers_limit_mb, app.set.covers_held_mb, app.set.pages_limit_mb) = (came.covers_limit_mb, came.covers_held_mb, came.pages_limit_mb);
        app.use_limits();
        app.save_settings();
    }
}

/// The license and the notices are carried inside the program, and opened as text files.
fn legal(name: &str, text: &str) {
    let file = store::LOCAL.join("legal").join(name);
    let _ = std::fs::create_dir_all(store::LOCAL.join("legal"));
    if std::fs::write(&file, text.replace("\r\n", "\n").replace('\n', "\r\n")).is_ok() {
        crate::win::open(&file.to_string_lossy());
    }
}

fn about(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    emblem(ui, r);
    r.card(ui);
    if r.button(ui, &icons::HEART_FULL, "Support me on Patreon", "Yield is free for everybody. Your support gives me more time to work on it", (Some(&icons::OPEN), "Open Patreon")) {
        crate::win::open(crate::welcome::PATREON);
    }
    r.card(ui);
    crate::update::settings(app, ui, r);
    let mut on = app.set.show_stats;
    if r.switch(ui, &icons::NUMBERS, "Stats for nerds", "What the playing song is made of and what's done to it, in a corner of the window", &mut on) {
        app.set.show_stats = on;
        app.save_settings();
    }
    if r.button(ui, &icons::SPARKLE, "The welcome tour", "What Yield can do, in slow previews", (Some(&icons::PLAY), "Watch it")) {
        crate::welcome::open(app);
    }
    r.card(ui);
    r.y += 9.0;
    for w in [
        "Music: YouTube Music. Imports read the public pages of Spotify, Apple Music, YouTube Music, Amazon Music, SoundCloud and Deezer. Charts: Apple Music.",
        "Lyrics: NetEase Cloud Music (word by word), LRCLIB and YouTube Music.",
        "Copyright © 2026 YesD3v. All rights reserved. Under the Yield License 3.0: look at the code and change it for yourself, but don't publish, rebrand or sell it. With absolutely no warranty.",
    ] {
        r.words(ui, w, 21.0, 0.0, p.subtle);
        r.y += 9.0;
    }
}

/// Yield's own card: black, with its mark all over, turned by 45 degrees so that each one's arm reaches into the next.
/// `k`: how large the marks are.
pub fn all_over(ui: &mut Ui, b: Rect, round: f32, k: f32) {
    ui.g.fill(b, round, Color::hex(0xFF060606));
    ui.g.push_round(b, round, 1.0);
    // The mark is 172 by 158 in its own size; an arm fits into the hollow of the next one 152 further on.
    let step = 153.0 * k;
    let turn = std::f32::consts::FRAC_PI_4;
    let (cx, cy) = b.mid();
    for i in -16i32..=16 {
        for j in -16i32..=16 {
            // Three ways: straight up, and to both sides of straight down.
            let (gx, gy) = ((i as f32) * step * 0.866, (j as f32) * step + (i as f32) * step * 0.5);
            let (x, y) = (cx + gx * turn.cos() - gy * turn.sin(), cy + gx * turn.sin() + gy * turn.cos());
            if x < b.x - 40.0 || x > b.right() + 40.0 || y < b.y - 40.0 || y > b.bottom() + 40.0 {
                continue;
            }
            // Around the pointer they light up.
            let near = (1.0 - (ui.mouse.0 - x).hypot(ui.mouse.1 - y) / 130.0).max(0.0);
            let lit = if b.has(ui.mouse.0, ui.mouse.1) { near * near } else { 0.0 };
            ui.g.push_move(turned(45.0, x, y));
            // (Its middle, not that of its box, is what it turns round.)
            ui.g.mark(rect(x - 86.0 * k, y - 94.0 * k, 172.0 * k, 158.0 * k), Color::hex(0xFF1A1A1B).mix(Color::hex(0xFF4A4A4E), lit));
            ui.g.pop_move();
        }
    }
    // Dark behind the words.
    let black = |a: f32| Color::rgb(0.02, 0.02, 0.02).alpha(a);
    ui.g.fill_fade(b, 0.0, (b.x, 0.0), (b.right(), 0.0), &[(0.0, black(0.86)), (0.45, black(0.62)), (0.85, black(0.0)), (1.0, black(0.0))]);
    ui.g.fill_fade(b, 0.0, (0.0, b.y), (0.0, b.bottom()), &[(0.0, black(0.0)), (0.55, black(0.1)), (1.0, black(0.75))]);
    ui.g.pop_layer();
    ui.g.edge(b, round, 1.0, Color::rgb(1.0, 1.0, 1.0).alpha(0.09));
}

fn emblem(ui: &mut Ui, r: &mut Rows) {
    const HIGH: f32 = 276.0;
    r.rise(ui);
    let b = rect(r.x, r.y, r.w, HIGH);
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    all_over(ui, b, 18.0, 0.36);
    ui.g.mark(rect(b.x + 28.0, b.y + 28.0, 48.0, 44.0), white(1.0));
    ui.g.text("Yield", rect(b.x + 25.0, b.y + 84.0, 400.0, 60.0), &Font { stretch: 1.24, ..Font::heading(42.0) }.of(Text::Fixed), white(1.0));
    ui.g.text(&format!("{} {}", t("Version"), crate::update::VERSION), rect(b.x + 28.0, b.y + 137.0, 300.0, 18.0), &Font::new(13.0, 600), white(0.75));
    ui.g.text(t("A native music player. No ads, unlimited skips, and nothing you play leaves this PC."), rect(b.x + 28.0, b.y + 159.0, 440.0, 40.0), &Font::new(13.0, 500).wrap(2), white(0.6));
    let was = std::mem::replace(&mut ui.p, ui.dark);
    let mut x = b.x + 28.0;
    for (n, (icon, words)) in [(&icons::GLOBE, "Website"), (&icons::DOCS, "License"), (&icons::DOCS, "Third-party notices"), (&icons::OPEN, "Open the log")].into_iter().enumerate() {
        let w = ui.small_width(t(words), true);
        let at = rect(x, b.bottom() - 24.0 - 36.0, w, 36.0);
        ui.g.fill(at, 12.0, Color::hex(0xFF1D1D1F));
        if ui.small(id(("about", n)), t(words), Some(icon), at, false, false) {
            match n {
                0 => crate::win::open("https://yesdev.net/yield/"),
                1 => legal("Yield license.txt", concat!(include_str!("../LICENSE"), "\n\n\n", include_str!("../NOTICE.md"))),
                2 => legal("Yield third-party notices.txt", NOTICES),
                _ => crate::win::open(&store::LOCAL.join("logs").join("yield.log").to_string_lossy()),
            }
        }
        x += w + 8.0;
    }
    ui.p = was;
    r.settle(ui);
    r.y += HIGH + 14.0;
}
