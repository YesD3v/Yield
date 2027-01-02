// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Everything Yield knows and does: the queue, the library, the pages, the settings. It lives on the window's
//! thread; slow work runs elsewhere and posts back what it found.

use crate::audio::{Event, Player};
use crate::dsp::Fx;
use crate::gfx::{Color, Image, Rect};
use crate::icon_sets::{IconEdit, IconLook, IconSet, OwnIcon};
use crate::icons::{self, Icon};
use crate::images::{self, Images};
use crate::lang::{t, tf};
use crate::look::{self, Mood};
use crate::lyrics::{self, Lyrics};
use crate::model::*;
use crate::net::{self, Error};
use crate::ui::Edit;
use crate::yt::{Candidate, Quality, YT};
use crate::{explore, home, links, local, offline, place, releases, store, taste, ytm};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- work elsewhere

type Task = Box<dyn FnOnce(&mut App) + Send>;
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
static WAKE: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);
/// Jobs under way (the picture tests wait for them).
pub static RUNNING: AtomicUsize = AtomicUsize::new(0);

pub fn set_wake(f: impl Fn() + Send + 'static) {
    *WAKE.lock().unwrap() = Some(Box::new(f));
}

/// Does something on the window's thread.
pub fn post(f: impl FnOnce(&mut App) + Send + 'static) {
    TASKS.lock().unwrap().push(Box::new(f));
    if let Some(w) = &*WAKE.lock().unwrap() {
        w();
    }
}

pub fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
    RUNNING.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let found = work();
        post(move |app| then(app, found));
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    });
}

/// A number that's different every time.
pub fn dice() -> u64 {
    use std::hash::{BuildHasher, Hasher, RandomState};
    RandomState::new().build_hasher().finish()
}

pub fn shuffle<T>(v: &mut [T]) {
    for i in (1..v.len()).rev() {
        v.swap(i, (dice() % (i as u64 + 1)) as usize);
    }
}

// ---------------------------------------------------------------- what's saved

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct LyricsLook {
    pub size: f64,
    pub gap: f64,
    pub blur: f64,
}

impl Default for LyricsLook {
    fn default() -> Self {
        LyricsLook { size: 100.0, gap: 100.0, blur: 100.0 }
    }
}

/// (The names are written like this in the file.)
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    pub volume: f64,
    pub show_lyrics: bool,
    pub show_queue: bool,
    pub right_panel_width: f64,
    pub sidebar_collapsed: bool,
    /// The sidebar's buttons in their order, and the ones that were taken away ("Fold" opens and closes it).
    pub sidebar_order: Vec<String>,
    pub sidebar_hidden: Vec<String>,
    /// How wide it is when it's closed.
    pub sidebar_width: f64,
    /// How its icons look, and the ones next to the player.
    pub sidebar_icons: IconLook,
    pub player_icons: IconLook,
    /// The same for play and the ones around it, and the heart: only their size and thickness.
    pub control_icons: IconLook,
    /// The player bar: how big it is in percent, how thick its line is, and whether it's all one progress bar instead.
    pub bar_size: f64,
    pub bar_line: f64,
    pub bar_fills: bool,
    /// The progress bar shows how loud the song is, all along.
    pub bar_wave: bool,
    /// The buttons at its right end: the order somebody gave them, and the ones that aren't wanted.
    pub bar_order: Vec<String>,
    pub bar_hidden: Vec<String>,
    /// How much of play's button its circle takes, in percent.
    pub play_circle: f64,
    /// Whether there's a circle behind it at all: "auto" (not on Liquid Glass), "circle" or "plain".
    pub play_look: String,
    pub icon_set: String,
    /// How Yield's logo above it is drawn, and how big, in percent.
    pub logo: String,
    pub logo_size: f64,
    /// How many letters, dots or stripes it's made of, in percent of the most there's room for.
    pub logo_detail: f64,
    /// "flat", "fade" or "colorful", and the colors for those ("" is the one it comes with, "dynamic1" and "dynamic2" are
    /// the cover's; see `look::picked`).
    pub logo_fill: String,
    pub logo_color: String,
    pub logo_colors: Vec<String>,
    pub logo_fade_from: String,
    /// "" fades away, down to `logo_fade_rest` percent.
    pub logo_fade_to: String,
    pub logo_fade_rest: f64,
    pub logo_fade_way: String,
    /// Where it's halfway, in percent.
    pub logo_fade_middle: f64,
    pub own_icon_sets: Vec<IconSet>,
    pub own_icons: Vec<OwnIcon>,
    /// What each kind of text is written in, the fonts people have, and the files of ones they took away: those go with the
    /// next start.
    pub text_looks: crate::fonts::TextLooks,
    pub own_fonts: Vec<crate::fonts::OwnFont>,
    pub fonts_gone: Vec<String>,
    pub window_place: Option<Vec<f64>>,
    pub window_maximized: bool,
    // the look
    pub look: String,
    pub look_color_mode: String,
    pub look_color: String,
    pub light_mode: String,
    pub language: String,
    pub backdrop_tint: f64,
    /// Which of a cover's colors are taken ("most", "vivid", "bright" or "deep"), how colorful they get in percent, and how
    /// much brighter or darker (-100 to 100).
    pub cover_color: String,
    pub cover_colorful: f64,
    pub cover_bright: f64,
    /// Liquid Glass: how frosted it is, how dark, how much it bends what's behind its rim, and how strong the light in there
    /// is, in percent. And how round its corners are.
    pub glass_frost: f64,
    pub glass_dark: f64,
    pub glass_depth: f64,
    pub glass_light: f64,
    pub glass_round: f64,
    pub backdrop_brightness: f64,
    pub home_visual: String,
    /// What stands next to the playing song in lists: "wave", "bars" or "speaker".
    pub playing_mark: String,
    // the sound
    pub audio_quality: String,
    /// Your own lossless files are played instead of the stream of the same song, and left as they are.
    pub lossless: bool,
    pub speed: f64,
    pub semitones: f64,
    pub pitch_follows: bool,
    pub reverb: f64,
    pub room: String,
    pub orbit: bool,
    pub orbit_seconds: f64,
    pub eq_enabled: bool,
    pub eq_gains: Vec<f64>,
    /// The bass booster, in percent.
    pub bass: f64,
    /// The equalizer and the bass are kept for every pair of headphones and speakers by itself.
    pub sound_by_device: bool,
    pub device_sounds: Vec<crate::blend::DeviceSound>,
    /// How many seconds one song takes to go over into the next. 0: they don't.
    pub crossfade: f64,
    /// Where the music seems to come from ("water", see `scene`; "" is nowhere), and how much of that, in percent.
    pub scene: String,
    pub scene_much: f64,
    pub same_loudness: bool,
    pub loudness_level: String,
    pub output_device: Option<String>,
    pub output_name: Option<String>,
    pub pause_on_unplug: bool,
    // lyrics
    pub side_lyrics: LyricsLook,
    pub cinema_lyrics: LyricsLook,
    /// Cinema's bar: whether it goes when the mouse rests, and after how many seconds.
    pub cinema_bar_hides: bool,
    /// How big the song is there, with its cover and controls, in percent of the most there's room for.
    pub cinema_cover: f64,
    pub cinema_bar_seconds: f64,
    /// The song's video behind it all, and how soft that is, in percent.
    pub cinema_video: bool,
    pub cinema_video_blur: f64,
    /// The cover turns in space behind it, in both looks. (Behind the window that's `backdrop_motion`.)
    pub cinema_motion: bool,
    pub translate_lyrics: bool,
    pub translate_to: String,
    // the rest
    pub recent_searches: Vec<String>,
    pub saved_collections: Vec<Collection>,
    pub pinned_library: Vec<String>,
    /// Albums that are only in the Library because of your songs, and were taken out of it (see `screens::away`).
    pub hidden_albums: Vec<String>,
    pub library_order: String,
    pub library_list: bool,
    /// How Home, mixes and what plays next are picked.
    pub taste: home::Taste,
    pub hot_list: Option<String>,
    pub close_to_tray: bool,
    /// Said once, the first time the window is closed: it's still running.
    pub told_running: bool,
    /// The welcome tour was seen, or left.
    pub welcomed: bool,
    /// The version that ran last: another one says what's new.
    pub last_version: String,
    // covers
    pub mix_dots: bool,
    pub mix_dynamic: bool,
    pub mix_names: bool,
    /// The covers of playlists without a picture.
    pub list_dots: bool,
    pub list_dynamic: bool,
    pub list_names: bool,
    pub mix_own: bool,
    pub mix_image: Option<String>,
    pub genre_dots: bool,
    pub genre_icons: bool,
    pub genre_names: bool,
    pub genre_dynamic: bool,
    // colors
    pub theme_id: Option<String>,
    pub own_themes: Vec<ColorTheme>,
    pub backdrop_mode: String,
    pub backdrop_color1: String,
    pub backdrop_color2: String,
    pub backdrop_motion: bool,
    pub backdrop_motion_fps: f64,
    // playing
    pub lyrics_first: String,
    pub double_click: String,
    pub play_on_replug: bool,
    pub eq_own: Vec<EqCurve>,
    pub offline_mode: bool,
    /// How the internet is reached: "system", "none" or "own"; that one's address; and whether only YouTube goes through it.
    pub proxy_mode: String,
    pub proxy: String,
    pub proxy_only_youtube: bool,
    /// Songs that are downloaded get their lyrics too.
    pub download_lyrics: bool,
    /// Updates are fetched without asking; and the one that isn't wanted.
    pub updates_auto: bool,
    pub skipped_update: Option<String>,
    pub import_check: bool,
    /// The service's logo in the corner of what came from it.
    pub service_corner: bool,
    /// The song cache, in MB. 0 keeps none.
    pub cache_limit_mb: i64,
    /// The same for pages that were opened, covers on the disk (0 is no limit there), and covers in memory.
    pub pages_limit_mb: i64,
    pub covers_limit_mb: i64,
    pub covers_held_mb: i64,
    pub shortcuts: HashMap<String, Shortcut>,
    pub library_custom: Vec<String>,
    // Discord
    pub discord_rpc: bool,
    pub discord_show_song: bool,
    pub discord_show_cover: bool,
    pub discord_show_progress: bool,
    pub discord_show_album: bool,
    pub discord_while_paused: bool,
    pub discord_buttons: bool,
    pub discord_status: String,
    pub discord_show_artist: bool,
    // the miniplayer
    pub mini_left: Option<f64>,
    pub mini_top: Option<f64>,
    pub mini_width: f64,
    pub mini_height: f64,
    pub mini_on_top: bool,
    pub mini_opacity: f64,
    /// "full", or "small": just the song.
    pub mini_style: String,
    /// How solid its background is.
    pub mini_fill: f64,
    /// The lyrics under it, and what they're on.
    pub mini_lyrics: bool,
    pub mini_lyric_lines: u32,
    pub mini_lyric_size: f64,
    pub mini_lyric_back: String,
    pub mini_lyric_fill: f64,
    /// "pill" or "attached".
    pub mini_lyric_shape: String,
    pub mini_lyric_bleed: bool,
    pub mini_quiet: bool,
    pub mini_snap: bool,
    pub mini_taskbar: bool,
    pub mini_auto: bool,
    pub mini_back: String,
    pub mini_clicks: String,
    // new music
    pub new_music: bool,
    pub new_music_from: String,
    pub show_stats: bool,
    /// What a newer version keeps here stays as it is.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ColorTheme {
    pub id: String,
    pub name: String,
    pub main: String,
    pub second: String,
    pub is_own: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct EqCurve {
    pub name: String,
    pub gains: Vec<f64>,
}

/// Keys picked for something: "Ctrl+Shift+Right".
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Shortcut {
    pub keys: Option<String>,
    pub everywhere: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let s = |s: &str| s.to_string();
        Settings {
            volume: 0.8,
            show_lyrics: true,
            show_queue: false,
            right_panel_width: 340.0,
            sidebar_collapsed: false,
            sidebar_order: vec![],
            sidebar_hidden: vec![],
            sidebar_width: 72.0,
            sidebar_icons: IconLook::default(),
            player_icons: IconLook::default(),
            control_icons: IconLook::default(),
            bar_size: 100.0,
            bar_line: 4.0,
            bar_fills: false,
            bar_wave: false,
            bar_order: vec![],
            bar_hidden: vec![],
            play_circle: 100.0,
            play_look: s("auto"),
            icon_set: s("yield"),
            logo: s("plain"),
            logo_size: 100.0,
            logo_detail: 100.0,
            logo_fill: s("flat"),
            logo_color: s(""),
            logo_colors: vec![],
            logo_fade_from: s(""),
            logo_fade_to: s(""),
            logo_fade_rest: 10.0,
            logo_fade_way: s("down"),
            logo_fade_middle: 50.0,
            own_icon_sets: vec![],
            own_icons: vec![],
            text_looks: Default::default(),
            own_fonts: vec![],
            fonts_gone: vec![],
            window_place: None,
            window_maximized: false,
            look: s("glass"),
            look_color_mode: s("cover"),
            look_color: s("#DFF5CB"),
            light_mode: s("dark"),
            language: s("windows"),
            backdrop_tint: 50.0,
            cover_color: s("most"),
            cover_colorful: 100.0,
            cover_bright: 0.0,
            glass_frost: 35.0,
            glass_dark: 50.0,
            glass_depth: 60.0,
            glass_light: 60.0,
            glass_round: 18.0,
            backdrop_brightness: 50.0,
            home_visual: s("wave"),
            playing_mark: s("wave"),
            audio_quality: s("normal"),
            lossless: false,
            speed: 1.0,
            semitones: 0.0,
            pitch_follows: false,
            reverb: 0.0,
            room: s("hall"),
            orbit: false,
            orbit_seconds: 10.0,
            eq_enabled: false,
            eq_gains: vec![0.0; crate::dsp::BANDS.len()],
            bass: 0.0,
            scene: s(""),
            scene_much: 80.0,
            same_loudness: false,
            loudness_level: s("normal"),
            sound_by_device: false,
            device_sounds: vec![],
            crossfade: 0.0,
            output_device: None,
            output_name: None,
            pause_on_unplug: true,
            side_lyrics: Default::default(),
            cinema_lyrics: Default::default(),
            cinema_bar_hides: true,
            cinema_cover: 75.0,
            cinema_bar_seconds: 2.5,
            cinema_video: true,
            cinema_motion: false,
            cinema_video_blur: 15.0,
            translate_lyrics: false,
            translate_to: s("en"),
            recent_searches: vec![],
            saved_collections: vec![],
            pinned_library: vec![],
            hidden_albums: vec![],
            library_order: s("own"),
            library_list: false,
            taste: home::Taste::default(),
            hot_list: None,
            close_to_tray: true,
            told_running: false,
            welcomed: false,
            last_version: String::new(),
            mix_dots: true,
            mix_dynamic: false,
            mix_names: true,
            list_dots: false,
            list_dynamic: false,
            list_names: true,
            mix_own: false,
            mix_image: None,
            genre_dots: true,
            genre_icons: true,
            genre_names: true,
            genre_dynamic: false,
            theme_id: None,
            own_themes: vec![],
            backdrop_mode: s("album"),
            backdrop_color1: s("#3A2A8C"),
            backdrop_color2: s("#0E0B22"),
            backdrop_motion: false,
            backdrop_motion_fps: 30.0,
            lyrics_first: s("auto"),
            double_click: s("play"),
            play_on_replug: false,
            eq_own: vec![],
            offline_mode: false,
            proxy_mode: s("system"),
            proxy: String::new(),
            proxy_only_youtube: false,
            download_lyrics: true,
            updates_auto: false,
            skipped_update: None,
            import_check: true,
            cache_limit_mb: 0,
            pages_limit_mb: 25,
            covers_limit_mb: 500,
            covers_held_mb: 28,
            shortcuts: HashMap::new(),
            library_custom: vec![],
            discord_rpc: true,
            discord_show_song: true,
            discord_show_cover: true,
            discord_show_progress: true,
            discord_show_album: true,
            discord_while_paused: false,
            discord_buttons: true,
            discord_status: s("app"),
            discord_show_artist: true,
            mini_left: None,
            mini_top: None,
            mini_width: 320.0,
            mini_height: 320.0,
            mini_on_top: true,
            mini_opacity: 100.0,
            mini_style: s("full"),
            mini_fill: 100.0,
            mini_lyrics: false,
            mini_lyric_lines: 3,
            mini_lyric_size: 18.0,
            mini_lyric_back: s("darker"),
            mini_lyric_fill: 100.0,
            mini_lyric_shape: s("attached"),
            mini_lyric_bleed: false,
            service_corner: true,
            mini_quiet: false,
            mini_snap: true,
            mini_taskbar: false,
            mini_auto: false,
            mini_back: s("colors"),
            mini_clicks: s("never"),
            new_music: true,
            new_music_from: s("followed"),
            show_stats: false,
            other: Default::default(),
        }
    }
}

impl Settings {
    /// What 2026.12.25 kept differently: a logo written in letters, and one "dynamic", where it depended on the place
    /// which of the cover's colors that was.
    pub fn from_before(&mut self) {
        if self.home_visual == "circle" {
            self.home_visual = "wave".into(); // there was a ring once
        }
        if self.logo == "ascii" {
            self.logo = "plain".into();
        }
        // Five bands were all there was until 2026.12.28.
        for gains in std::iter::once(&mut self.eq_gains).chain(self.eq_own.iter_mut().map(|c| &mut c.gains)) {
            *gains = crate::dsp::widen(gains).to_vec();
        }
        let firsts = [&mut self.logo_color, &mut self.logo_fade_from];
        let icons = [&mut self.sidebar_icons, &mut self.player_icons].map(|i| ([&mut i.color, &mut i.on, &mut i.back], &mut i.fade_to));
        let (mut one, mut two) = (Vec::from(firsts), vec![&mut self.logo_fade_to]);
        for (first, second) in icons {
            one.extend(first);
            two.push(second);
        }
        for (n, c) in self.logo_colors.iter_mut().enumerate() {
            if n == 0 { &mut one } else { &mut two }.push(c);
        }
        for (all, now) in [(one, "dynamic1"), (two, "dynamic2")] {
            all.into_iter().filter(|v| *v == "dynamic").for_each(|v| *v = now.into());
        }
    }

    pub fn fx(&self) -> Fx {
        Fx {
            speed: self.speed.clamp(0.5, 2.0),
            semitones: self.semitones.clamp(-12.0, 12.0),
            pitch_follows: self.pitch_follows,
            reverb: (self.reverb / 100.0).clamp(0.0, 1.0),
            room: match self.room.as_str() {
                "room" => 0,
                "space" => 2,
                _ => 1,
            },
            orbit: self.orbit,
            orbit_seconds: self.orbit_seconds.clamp(3.0, 30.0),
            eq_on: self.eq_enabled,
            eq: crate::dsp::widen(&self.eq_gains),
            bass: (self.bass / 100.0).clamp(0.0, 1.0),
            scene: crate::scene::number(&self.scene),
            scene_much: (self.scene_much / 100.0).clamp(0.0, 1.0),
            level: self.same_loudness,
            level_target: match self.loudness_level.as_str() {
                "quiet" => -19.0,
                "loud" => -11.0,
                _ => -14.0,
            },
        }
    }

    pub fn halftone(&self) -> bool {
        self.look == "halftone"
    }

    fn sound(&self) -> Sound {
        Sound {
            speed: self.speed,
            semitones: self.semitones,
            pitch_follows: self.pitch_follows,
            reverb: self.reverb,
            room: self.room.clone(),
            orbit: self.orbit,
            orbit_seconds: self.orbit_seconds,
            eq_enabled: self.eq_enabled,
            eq_gains: self.eq_gains.clone(),
            bass: self.bass,
            scene: self.scene.clone(),
            scene_much: self.scene_much,
        }
    }

    fn take_sound(&mut self, s: Sound) {
        (self.speed, self.semitones, self.pitch_follows, self.reverb, self.room) = (s.speed, s.semitones, s.pitch_follows, s.reverb, s.room);
        (self.orbit, self.orbit_seconds, self.eq_enabled, self.eq_gains) = (s.orbit, s.orbit_seconds, s.eq_enabled, s.eq_gains);
        (self.bass, self.scene, self.scene_much) = (s.bass, s.scene, s.scene_much);
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Session {
    context: Vec<Song>,
    order: Vec<usize>,
    order_pos: i64,
    up_next: Vec<Song>,
    history: Vec<Song>,
    current: Option<Song>,
    position_seconds: f64,
    shuffle: bool,
    smart_shuffle: bool,
    picks: Vec<usize>,
    repeat: u8,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Stats {
    pub since: String,
    pub seconds: f64,
    pub plays: u64,
    pub songs: HashSet<String>,
}

/// What was set for one song only.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct SongPref {
    pub title: String,
    pub artist: String,
    pub sound: Option<Sound>,
    /// How much later its lyrics show, in milliseconds.
    pub lyrics_shift: i64,
    /// Where they come from ("netease", "lrclib"...), if that was picked.
    pub lyrics_from: Option<String>,
    pub video: Option<String>,
}

/// Speed, pitch, effects and the equalizer: the ones for every song, or one song's own.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Sound {
    speed: f64,
    semitones: f64,
    pitch_follows: bool,
    reverb: f64,
    room: String,
    orbit: bool,
    orbit_seconds: f64,
    eq_enabled: bool,
    eq_gains: Vec<f64>,
    bass: f64,
    scene: String,
    scene_much: f64,
}

impl Default for Sound {
    fn default() -> Self {
        Settings::default().sound()
    }
}

/// "NetEase" and "NetEase (lines)" are both "netease" in what's saved.
fn source_key(from: &str) -> &'static str {
    if from.starts_with("NetEase") { "netease" } else if from.starts_with("LRCLIB") { "lrclib" } else { "youtube" }
}

// ---------------------------------------------------------------- what's on screen

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Home,
    Explore,
    Library,
    Liked,
    Downloads,
    Local,
    Mine(String),
    Kept(String),
    Album(String),
    Playlist(String),
    /// All of an artist's songs: the playlist's id, and the artist.
    Songs(String, String),
    Artist(String),
    Browse(String, Option<String>, String),
    Mix(String),
    Link(String),
    /// What came out by the artists you follow.
    Releases,
    /// An album known by its name: (album, artist).
    Named(String, String),
    NamedArtist(String),
}

#[derive(Default)]
pub struct Open {
    pub page: Shared<Page>,
    /// The page's songs as they're listed, and for which page, words and order that was worked out.
    lists: RefCell<Option<Lists>>,
    pub loading: bool,
    pub error: Option<String>,
    pub filter: Edit,
    pub filtering: bool,
    /// 0 as it is, 1 title, 2 artist, 3 album, 4 length, 5 newest first; and whether it's turned round.
    pub sort: u8,
    pub sort_down: bool,
    pub progress: Option<(usize, usize)>,
    /// The picture of what was clicked to get here: the background has its colors before the page is there.
    back: Option<String>,
    /// And its name, so what stands in for the page while it loads has its width.
    pub name: String,
    pub number: u64,
    /// The rows whose rest was asked for already.
    asked: HashSet<String>,
}

struct Lists {
    of: Shared<Page>,
    words: String,
    order: (u8, bool),
    shown: Arc<Vec<Song>>,
    all: Arc<Vec<Song>>,
    seconds: f64,
}

impl Open {
    /// What the search field finds, and all of the page's songs (what plays, and what's queued and downloaded), in the order
    /// picked; and how long all of them take.
    pub fn songs(&self) -> (Arc<Vec<Song>>, Arc<Vec<Song>>, f64) {
        let mut lists = self.lists.borrow_mut();
        let order = (self.sort, self.sort_down);
        match &*lists {
            Some(l) if l.of.same(&self.page) && l.order == order && l.words == self.filter.text => return (l.shown.clone(), l.all.clone(), l.seconds),
            _ => {}
        }
        let q = self.filter.text.trim().to_lowercase();
        let all = Arc::new(self.sorted());
        let shown = if q.is_empty() { all.clone() } else { Arc::new(all.iter().filter(|t| [&t.title, &t.artist, &t.album].iter().any(|x| x.to_lowercase().contains(&q))).cloned().collect()) };
        let seconds = all.iter().map(|s| s.duration).sum();
        *lists = Some(Lists { of: self.page.clone(), words: self.filter.text.clone(), order, shown: shown.clone(), all: all.clone(), seconds });
        (shown, all, seconds)
    }

    fn sorted(&self) -> Vec<Song> {
        let mut all: Vec<Song> = self.page.songs.to_vec();
        match self.sort {
            1 => all.sort_by_key(|t| t.title.to_lowercase()),
            2 => all.sort_by_key(|t| (t.primary_artist().to_lowercase(), t.album.to_lowercase())),
            3 => all.sort_by_key(|t| t.album.to_lowercase()),
            4 => all.sort_by(|a, b| a.duration.total_cmp(&b.duration)),
            5 => all.reverse(), // songs go in at the end
            _ => {}
        }
        if self.sort_down {
            all.reverse();
        }
        all
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Search,
    Settings,
    Editor,
    Wrong,
    /// Songs of an import that may be the wrong ones.
    Review,
    Update,
    /// The tour a first start opens with.
    Welcome,
    /// What an update brought.
    News,
    /// What a month was like.
    Month,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Busy,
    Done,
    Bad,
}

pub struct Notice {
    pub text: String,
    pub tone: Tone,
    pub part: Option<f32>,
    pub until: Option<Instant>,
    pub click: Option<Box<dyn FnOnce(&mut App) + Send>>,
    /// What a click on it does, in words.
    pub tip: &'static str,
    pub number: u64,
}

pub type Act = Box<dyn FnOnce(&mut App)>;

pub enum Item {
    Do(&'static Icon, String, Act),
    /// Asks first, in place: what it says then, and what the second click does.
    Sure(&'static Icon, String, &'static str, Act),
    /// Opens more choices beside it.
    More(&'static Icon, String, Box<dyn FnOnce(&mut App) -> Vec<Item>>),
    Line,
}

pub struct Menu {
    pub at: (f32, f32),
    pub items: Vec<Item>,
    pub number: u64,
    pub room: Option<Rect>,
    /// What its items open beside it (made the first time), which one is open, and what the pointer is on since when.
    pub subs: Vec<(usize, Menu)>,
    pub open: Option<usize>,
    pub over: Option<(usize, f64)>,
    /// The entry that asks "Sure?".
    pub asked: Option<usize>,
}

impl Menu {
    pub fn new(at: (f32, f32), items: Vec<Item>, number: u64) -> Menu {
        Menu { at, items, number, room: None, subs: vec![], open: None, over: None, asked: None }
    }
}

#[derive(Default)]
pub struct Search {
    pub edit: Edit,
    pub songs: Vec<Song>,
    pub mine: Vec<Song>,
    pub tiles: Vec<Tile>,
    /// The songs aren't here yet, or artists, albums and playlists aren't.
    pub busy: bool,
    pub tiles_busy: bool,
    /// Why there are none: songs, artists, albums, playlists. (People asked why a song everybody knows wasn't found: YouTube
    /// had turned them away.)
    pub silent: [Option<net::Silent>; 4],
    pub number: u64,
    pub asked: String,
    pub since: Option<Instant>,
    /// The songs of it were asked for, and since when the rest waits: whoever is still typing doesn't need it.
    rest: Option<Instant>,
    whole: bool,
    /// Which tabs were asked for (All, Songs, Artists...), how many answers are still on their way, and whether the tiles are already
    /// this search's.
    have: [bool; 5],
    waits: usize,
    new: bool,
    pub filter: u8,
    /// Where the arrow keys went, and the picture of the best match (the background takes its colors).
    pub pick: Option<usize>,
    pub back: Option<String>,
    /// What's made with AI is wanted this time, though it's usually hidden.
    pub ai: bool,
}

#[derive(Default)]
pub struct Editor {
    pub id: Option<String>,
    pub name: Edit,
    pub about: Edit,
    pub pages: crate::presets::Pages,
    /// Songs that go in when it's made.
    pub songs: Vec<Song>,
}

/// What was searched for is kept this long: the same words again aren't another question.
const SEARCHED: Duration = Duration::from_secs(6 * 3600);

/// Why a part of a search isn't there.
fn unanswered(what: &str, e: Option<&Error>) -> Option<net::Silent> {
    e.map(|e| {
        store::log(&format!("search: no {what}: {e}"));
        e.silent()
    })
}

/// An imported song YouTube doesn't seem to have, kept so it can be looked for by hand.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Missing {
    pub track: Song,
    /// The playlist or album it came in with.
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub when: String,
}

/// An imported song it isn't sure about.
#[derive(Clone)]
pub struct Doubtful {
    pub song: Song,
    pub why: String,
    pub choices: Vec<Candidate>,
    /// The one that plays for it.
    pub pick: Option<String>,
    pub settled: bool,
}

/// A color theme of your own being made.
#[derive(Default)]
pub struct ThemeEdit {
    pub id: Option<String>,
    pub name: Edit,
    /// Hue, strength and brightness of both colors.
    pub main: [f32; 3],
    pub second: [f32; 3],
}

#[derive(Default)]
pub struct Wrong {
    pub song: Option<Song>,
    pub choices: Vec<Candidate>,
    pub busy: bool,
    /// The one that's marked, until it's confirmed.
    pub pick: Option<String>,
    /// Songs an import couldn't find, to go through one after the other; which one it is now, and how many have a match.
    pub list: Vec<Song>,
    pub at: usize,
    pub fixed: usize,
    /// What there is for them, as far as it's known: the next one is looked for while this one is looked at.
    found: HashMap<String, Vec<Candidate>>,
    asked: HashSet<String>,
    /// Why there are none, for the one that's shown.
    pub silent: Option<net::Silent>,
    /// Somebody's own words to look for instead, since when they're there, and which search the last one was.
    pub words: Edit,
    pub typed: Option<Instant>,
    number: u64,
    /// Decided: where it goes once this one is off to the side.
    pub out: Option<Way>,
    pub came_back: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// It has a match now, or it's left as it is; on to the next one.
    Take,
    Skip,
    Back,
}

/// Listening to a song before it's picked. It has a player of its own: the queue, Discord and what's counted never notice.
#[derive(Default)]
pub struct Sample {
    player: Option<Arc<Player>>,
    /// Which video.
    pub id: Option<String>,
    /// It's still being fetched.
    pub busy: bool,
    number: u64,
    length: f64,
    /// The music was on before, and goes on after.
    resume: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

pub struct App {
    pub set: Settings,
    pub images: Images,
    pub player: Arc<Player>,
    // the library
    pub liked: Vec<Song>,
    pub liked_keys: HashSet<String>,
    pub playlists: Vec<UserPlaylist>,
    pub imported: HashMap<String, Vec<Song>>,
    /// The accounts at other services, and when they were last looked at.
    pub linked: Vec<crate::account::Linked>,
    pub linked_look: Option<Instant>,
    pub locals: Vec<Song>,
    pub listening: Vec<Listen>,
    pub stats: Stats,
    pub prefs: HashMap<String, SongPref>,
    // what plays
    context: Vec<Song>,
    order: Vec<usize>,
    order_pos: i64,
    pub up_next: Vec<Song>,
    pub history: Vec<Song>,
    pub current: Option<Song>,
    picks: HashSet<String>,
    pub shuffle: bool,
    pub smart: bool,
    pub repeat: Repeat,
    pub resolving: bool,
    /// Paused while it was still loading: it waits once it's here.
    pub hold: bool,
    /// For pictures of the app: the visualizer moves as if something played.
    pub pretend: bool,
    /// Nothing that moves with the sound is drawn: for the website's pictures, which move their own.
    pub bare: bool,
    /// How strong the sound is now, for the small marks that move with it.
    /// Playlist names as they're broken into lines on their covers.
    pub broken: HashMap<String, String>,
    /// The welcome tour, while it's on.
    pub tour: Option<crate::welcome::Tour>,
    /// What the window about an update says: added, changes, fixed.
    pub news: [Vec<&'static str>; 3],
    pub pulse: crate::waves::Pulse,
    /// Whose Discord it is, once it has said so.
    pub discord_account: Option<crate::discord::Account>,
    pub length: f64,
    play_number: u64,
    resume_at: f64,
    listening_to: Option<Song>,
    failures: u32,
    picked_up: bool,
    exhausted: bool,
    /// Songs like the playing one are being found, as nothing comes after it: for which start, and whether they were
    /// asked for yet. `wanted`: it's already over, so the first one plays once they're there.
    pub finding: Option<(u64, bool)>,
    wanted: bool,
    pub sleep_at: Option<Instant>,
    // pages
    pub views: Vec<View>,
    pub view_at: usize,
    pub open: Open,
    pub home: home::Home,
    pub home_busy: bool,
    pub explore: explore::Explore,
    /// Photos of artists, by their names in small letters.
    pub faces: HashMap<String, String>,
    faces_asked: HashSet<String>,
    pub library_filter: u8,
    pub library_search: Edit,
    pub overlay: Overlay,
    pub settings_page: String,
    pub heads: crate::settings::Heads,
    pub you: crate::you::You,
    pub settings_find: Edit,
    pub eq_name: Option<Edit>,
    pub eq_bars: crate::equalizer::Bars,
    pub import: Edit,
    pub proxy_trying: crate::proxy::Trying,
    pub search: Search,
    pub editor: Editor,
    pub wrong: Wrong,
    /// What's open came over the settings.
    back_to_settings: bool,
    pub menu: Option<Menu>,
    pub notice: Option<Notice>,
    pub pill: crate::marks::Pill,
    pub cinema: bool,
    pub full_screen: bool,
    /// How the lyrics look, under its button in cinema.
    pub cinema_look: bool,
    /// How much there is behind cinema's words that has all kinds of colors: a video, or the cover that turns.
    pub over_picture: f32,
    /// How much of a cover that turns is behind cinema.
    pub cover_turns: f32,
    /// Everything on its way to another device, or here.
    pub carry: crate::carry::Carry,
    /// Covers on their way to the queue.
    pub fly: crate::fly::Fly,
    pub shapes: crate::shape::Shapes,
    pub check: crate::check::Check,
    pub sync: crate::sync::Sync,
    pub show: crate::month::Show,
    pub picture_to: Option<String>,
    /// The player of the song before, while it still goes on under the one that's on. They take turns.
    pub before: Option<Arc<Player>>,
    /// The next song to start comes in over this many seconds.
    pub blending: Option<f64>,
    pub calm: bool,
    /// What it plays on, and what that's called.
    pub output: Option<String>,
    pub output_called: Option<(String, String)>,
    /// There: speed and effects, instead of the lyrics.
    pub cinema_sound: bool,
    /// Speed and effects, in the tile over the player bar.
    pub sound_open: bool,
    pub mini: bool,
    // lyrics
    pub lyrics: Vec<Lyrics>,
    pub lyrics_pick: usize,
    pub lyrics_busy: bool,
    /// They couldn't be asked for: nothing answered.
    lyrics_down: bool,
    /// Everybody has answered: what's here is all there is. And how often they were asked in vain.
    pub lyrics_sure: bool,
    lyrics_tries: u32,
    pub lyrics_for: Option<(String, f64)>,
    pub lyrics_number: u64,
    pub lyrics_scrolled: Option<Instant>,
    // colors
    pub mood_url: Option<String>,
    mood_tries: (u8, Instant),
    mood_again: Option<Instant>,
    pub mood_shown: String,
    pub moods: HashMap<String, Option<Mood>>,
    pub back: [Option<(Image, String)>; 2],
    pub outputs: Vec<(String, String)>,
    covers_asked: HashSet<String>,
    pub downloads: crate::downloads::Downloads,
    /// There is no network at all.
    pub no_network: bool,
    /// The song that couldn't be fetched, and how often it was tried.
    tried: (String, u32),
    /// Songs from the internet were given up on, until it's back.
    stranded: bool,
    /// YouTube refuses songs: when the one that's stuck is tried again (and for which start), and how often it was.
    again_at: Option<(Instant, u64)>,
    waited: u32,
    /// Until it lets songs through again, it goes on with what's on this PC.
    only_here: bool,
    /// The song that starts comes on by itself (the next of the list, or the same once more), nobody clicked on it.
    by_itself: bool,
    came: bool,
    /// When it was last said that it goes on with songs that need no search.
    told_known: Option<Instant>,
    /// What's whole in the song cache, and when that was looked at.
    cached: (Option<Instant>, Vec<Song>),
    /// When the song cache was last looked at, and what it depends on: nothing is worked out again while that's the same.
    cache_seen: (Option<Instant>, Option<(Option<std::time::SystemTime>, u64, usize)>),
    counted: (Option<(usize, Option<Instant>, usize)>, usize),
    pub update: crate::update::Update,
    stop_move: Arc<std::sync::atomic::AtomicBool>,
    dirty_session: Option<Instant>,
    dirty_settings: Option<Instant>,
    pub actions: Vec<WindowAction>,
    numbers: u64,
    pub drag_queue: Option<(usize, f32)>,
    /// The same for a button of the sidebar, in Settings.
    pub drag_button: Option<(usize, f32)>,
    /// The order the sidebar's buttons would have if the one that's dragged was let go of now.
    pub drag_order: Option<Vec<&'static str>>,
    /// The previews above the settings, and what's on in them instead of the real song: how far it is, and whether it plays.
    pub previews: crate::previews::Previews,
    pub staged: Option<(f64, bool)>,
    /// What texts are written in, worked out from these settings.
    pub dressed: Option<(crate::fonts::TextLooks, Vec<crate::fonts::OwnFont>, std::rc::Rc<crate::gfx::Dress>)>,
    /// The font that's being downloaded, the one that's asked about (and was last), and the kind of text whose fonts are open.
    pub font_coming: Option<usize>,
    pub font_ask: Option<usize>,
    pub font_asked: usize,
    pub font_open: Option<u64>,
    pub icon_edit: Option<IconEdit>,
    pub color_edit: Option<ColorEdit>,
    pub logo_covers: crate::logo::Covers,
    pub video: crate::video::Video,
    /// The configs, the name that's typed for the next one, one on its way into a file (what that's called, and what's in
    /// it), and which of them are what's on (with the settings that was found out for).
    pub configs: crate::config::Configs,
    pub config_name: Edit,
    pub config_out: Option<(String, String)>,
    pub config_seen: (String, Vec<bool>),
    /// The sound for every song, while one with its own plays (the settings hold that one's, then).
    pub missing: Vec<Missing>,
    pub doubtful: Vec<Doubtful>,
    /// The one that's shown is on its way out: whether what's marked was confirmed.
    pub review_out: Option<bool>,
    pub sample: Sample,
    pub review_note: String,
    pub theme_edit: Option<ThemeEdit>,
    /// The one that was being made last, while it folds away. The same for a set of icons.
    pub theme_left: Option<ThemeEdit>,
    pub icon_left: Option<IconEdit>,
    /// The storage is being moved.
    pub moving: bool,
    pub releases: releases::Releases,
    pub style_shares: HashMap<&'static str, f64>,
    pub styles_at: Option<Instant>,
    pub styles_busy: bool,
    pub started: Instant,
    /// Said by the tray icon, for when no window shows it.
    pub balloon: Option<(String, String)>,
    pub bio_open: bool,
    /// From this song of the list on, they were picked (a radio, what plays after the queue).
    picked_from: usize,
    usual: Option<Sound>,
    saving: Option<std::thread::JoinHandle<()>>,
    /// What's dragged to another place in the Library, and where it was taken hold of.
    pub drag_library: Option<(String, f32, f32)>,
    /// The shortcut that waits for its keys, and what's wrong with one.
    pub recording: Option<usize>,
    pub key_problem: Option<(usize, String)>,
    pub mini_changed: bool,
    /// It opened because the window went away, and closes when the window is back.
    pub mini_by_itself: bool,
    pub taste_changed: Option<Instant>,
    /// Downloads, your files, covers: how much they take.
    pub storage: [u64; 4],
    pub storage_at: Option<Instant>,
    loud: f64,
    pub frames: (u32, Instant, f32),
}

/// The color that's being picked in Settings: which row it is, its hue, strength and brightness, and how it's typed.
pub struct ColorEdit {
    pub row: u64,
    pub hsv: [f32; 3],
    pub typed: Edit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowAction {
    Minimize,
    Maximize,
    Close,
    Quit,
    Drag,
    FullScreen,
    PickCover,
    /// A file to make a button's icon out of.
    PickIcon,
    PickFont,
    /// A config to read, and where the one in `config_out` goes.
    PickConfig,
    SaveConfig,
    /// A file with everything (carry.rs).
    PickData,
    SaveData,
    /// The month's picture, as a file or to paste.
    SavePicture,
    WritePicture,
    CopyPicture,
    /// The picture for every mix; music files or a folder of them; the keys to listen for; the window itself.
    PickMix,
    /// Another folder for the storage; starting again.
    PickStorage,
    Restart,
    /// The update that's ready goes in, and Yield starts again.
    Update,
    PickMusic(bool),
    Keys,
    Show,
    ShowHide,
    OpenUrl(&'static str),
    Song,
    State,
}

impl App {
    pub fn new() -> App {
        // (simulate/first-time.py plays a first start.)
        let used = store::DATA.join("settings.json").exists() && std::env::var_os("YIELD_FIRST_TIME").is_none();
        let carried = carry_over();
        let mut set: Settings = store::load("settings.json");
        set.welcomed |= used; // (whoever had Yield before there was a tour knows it already)
        set.from_before();
        // (Until 2026.12.31 cinema's background moved whenever the window's did.)
        if set.backdrop_motion && !set.halftone() && store::load::<serde_json::Value>("settings.json").get("CinemaMotion").is_none() {
            set.cinema_motion = true;
        }
        crate::fonts::clear_gone(&mut set);
        crate::lang::set(&set.language);
        let player = Arc::new(Player::new(|e| post(move |app| app.on_audio(e))));
        let liked: Vec<Song> = store::load("liked.json");
        crate::ai::wants(&set.taste);
        // (Songs of albums and playlists that aren't saved any more: up to 2027.1.1 they stayed in the file, and the album was back.)
        let mut imported: HashMap<String, Vec<Song>> = store::load("library-tracks.json");
        // (Settings that couldn't be read say nothing about what's saved.)
        if !set.last_version.is_empty() {
            imported.retain(|id, _| set.saved_collections.iter().any(|c| c.id == *id));
        }
        let mut app = App {
            images: Images::default(),
            player,
            liked_keys: liked.iter().map(|t| t.key()).collect(),
            liked,
            playlists: store::load("playlists.json"),
            imported,
            linked: store::load("linked.json"),
            linked_look: None,
            locals: vec![],
            listening: store::load("listening.json"),
            stats: store::load("listening-stats.json"),
            prefs: store::load("songs.json"),
            context: vec![],
            order: vec![],
            order_pos: -1,
            up_next: vec![],
            history: vec![],
            current: None,
            picks: HashSet::new(),
            shuffle: false,
            smart: false,
            repeat: Repeat::Off,
            resolving: false,
            hold: false,
            pretend: false,
            bare: false,
            broken: HashMap::new(),
            tour: None,
            news: Default::default(),
            pulse: Default::default(),
            discord_account: None,
            length: 0.0,
            play_number: 0,
            resume_at: 0.0,
            listening_to: None,
            failures: 0,
            picked_up: false,
            exhausted: false,
            finding: None,
            wanted: false,
            sleep_at: None,
            views: vec![View::Home],
            view_at: 0,
            open: Open::default(),
            home: store::load("home-yield.json"),
            home_busy: false,
            explore: explore::Explore::default(),
            faces: store::load("artist-photos.json"),
            faces_asked: HashSet::new(),
            library_filter: 0,
            library_search: Edit::default(),
            overlay: Overlay::None,
            settings_page: "you".into(),
            heads: Default::default(),
            you: Default::default(),
            settings_find: Edit::default(),
            eq_name: None,
            eq_bars: Default::default(),
            import: Edit::default(),
            proxy_trying: Default::default(),
            search: Search::default(),
            editor: Editor::default(),
            wrong: Wrong::default(),
            back_to_settings: false,
            menu: None,
            notice: None,
            pill: Default::default(),
            cinema: false,
            full_screen: false,
            cinema_look: false,
            over_picture: 0.0,
            cover_turns: 0.0,
            carry: Default::default(),
            fly: Default::default(),
            shapes: Default::default(),
            check: Default::default(),
            sync: Default::default(),
            show: Default::default(),
            picture_to: None,
            before: None,
            blending: None,
            calm: false,
            output: None,
            output_called: None,
            cinema_sound: false,
            sound_open: false,
            mini: false,
            lyrics: vec![],
            lyrics_pick: 0,
            lyrics_busy: false,
            lyrics_down: false,
            lyrics_sure: false,
            lyrics_tries: 0,
            lyrics_for: None,
            lyrics_number: 0,
            lyrics_scrolled: None,
            mood_url: None,
            mood_tries: (0, Instant::now()),
            mood_again: None,
            mood_shown: String::new(),
            moods: HashMap::new(),
            back: [None, None],
            outputs: vec![],
            covers_asked: HashSet::new(),
            downloads: Default::default(),
            no_network: false,
            tried: Default::default(),
            stranded: false,
            again_at: None,
            waited: 0,
            only_here: false,
            by_itself: false,
            came: false,
            told_known: None,
            cached: (None, vec![]),
            cache_seen: (None, None),
            counted: (None, 0),
            update: Default::default(),
            stop_move: Default::default(),
            dirty_session: None,
            dirty_settings: None,
            actions: vec![],
            numbers: 1,
            drag_queue: None,
            drag_button: None,
            drag_order: None,
            previews: Default::default(),
            staged: None,
            dressed: None,
            font_coming: None,
            font_ask: None,
            font_asked: 0,
            font_open: None,
            icon_edit: None,
            color_edit: None,
            logo_covers: Default::default(),
            video: Default::default(),
            configs: crate::config::load(),
            config_name: Default::default(),
            config_out: None,
            config_seen: Default::default(),
            missing: store::load("missing-songs.json"),
            doubtful: vec![],
            review_out: None,
            sample: Sample::default(),
            review_note: String::new(),
            theme_edit: None,
            theme_left: None,
            icon_left: None,
            moving: false,
            releases: store::load("releases.json"),
            style_shares: HashMap::new(),
            styles_at: None,
            styles_busy: false,
            started: Instant::now(),
            balloon: None,
            bio_open: false,
            picked_from: usize::MAX,
            usual: None,
            saving: None,
            drag_library: None,
            recording: None,
            key_problem: None,
            mini_changed: false,
            mini_by_itself: false,
            taste_changed: None,
            storage: [0; 4],
            storage_at: None,
            loud: 0.5,
            frames: (0, Instant::now(), 0.0),
            set,
        };
        net::OFFLINE.store(app.set.offline_mode, Ordering::Relaxed);
        app.use_proxy();
        net::watch(|on| post(move |app| app.network(on)));
        place::set_limit(app.set.cache_limit_mb);
        app.use_limits();
        app.apply_sound();
        app.player.set_volume(app.set.volume);
        if app.set.sound_by_device {
            app.look_at_output();
        }
        app.learn_habits();
        app.restore();
        app.sync_start();
        app.know_shape();
        app.find_locals();
        if app.home.sections.is_empty() || app.set.taste.new_picks == "start" || app.set.taste.new_picks != "asked" && !app.home.is_today() {
            app.build_home();
        }
        if carried > 0 {
            app.done(t("Your library was on this PC already, so it's here too"));
        }
        if !app.set.welcomed {
            crate::welcome::open(&mut app);
        }
        app
    }

    pub fn next_number(&mut self) -> u64 {
        self.numbers += 1;
        self.numbers
    }

    /// Runs what came back from other threads. True if there was something.
    pub fn run_tasks(&mut self) -> bool {
        let tasks = std::mem::take(&mut *TASKS.lock().unwrap());
        let any = !tasks.is_empty();
        tasks.into_iter().for_each(|t| t(self));
        any
    }

    /// A few times a second.
    /// What's on the screen, roughly: it changes when something else is.
    pub fn goes_on(&self) -> (usize, u64, u8, bool, bool, bool) {
        (self.view_at, self.open.number, self.overlay as u8, self.cinema, self.set.show_lyrics, self.set.show_queue)
    }

    pub fn tick(&mut self) {
        net::AGENT.rest();
        let old = |t: &Option<Instant>, ms| t.is_some_and(|t| t.elapsed() > Duration::from_millis(ms));
        if old(&self.dirty_session, 2000) {
            self.save_session();
        }
        if old(&self.dirty_settings, 700) {
            self.dirty_settings = None;
            self.write_settings();
        }
        if self.sample.id.is_some() && (!matches!(self.overlay, Overlay::Review | Overlay::Wrong) || self.player.playing()) {
            self.stop_sample();
        }
        self.watch_releases();
        self.carry_look();
        if self.started.elapsed() > Duration::from_secs(20) {
            self.look_at_linked();
        }
        // (Not while Settings is open: more may change.)
        if old(&self.taste_changed, 1500) && self.overlay != Overlay::Settings {
            self.taste_changed = None;
            self.build_home_from(dice());
        }
        if self.notice.as_ref().is_some_and(|n| n.until.is_some_and(|u| u <= Instant::now())) {
            self.notice = None;
        }
        self.show_updating();
        self.show_downloading();
        self.sync_tick();
        if self.again_at.is_some_and(|a| a.0 <= Instant::now()) {
            let number = self.again_at.take().map(|a| a.1);
            if let Some(s) = self.current.clone().filter(|_| number == Some(self.play_number) && !self.player.loaded()) {
                let (at, hold) = (self.resume_at, self.hold);
                self.by_itself = true;
                self.start(s, at, hold);
            }
        }
        if self.sleep_at.is_some_and(|s| s <= Instant::now()) {
            self.sleep_at = None;
            self.hush();
            self.player.set_playing(false);
            self.tell(t("Sleep timer: paused"));
        }
        if self.lyrics_scrolled.is_some_and(|s| s.elapsed() > Duration::from_secs(2)) {
            self.lyrics_scrolled = None;
        }
        if self.overlay == Overlay::Search && old(&self.search.since, 380) {
            self.run_search();
        }
        if self.overlay == Overlay::Search && old(&self.search.rest, 450) {
            self.search_rest();
        }
    }

    /// How much room pages and covers may take.
    pub fn use_limits(&self) {
        crate::pages::set_limits(self.set.pages_limit_mb, self.set.covers_limit_mb);
        images::hold(self.set.covers_held_mb);
    }

    pub fn save_settings(&mut self) {
        crate::ai::wants(&self.set.taste);
        self.dirty_settings.get_or_insert(Instant::now());
    }

    pub fn write_settings(&self) {
        store::save("settings.json", &self.usual_settings());
    }

    /// The settings without what's only for the song that's playing.
    pub fn usual_settings(&self) -> Settings {
        let mut set = self.set.clone();
        if let Some(u) = &self.usual {
            set.take_sound(u.clone());
        }
        set
    }

    /// Other settings all at once. A song with a sound of its own keeps it.
    pub fn take_settings(&mut self, new: Settings) {
        let picks = |s: &Settings| serde_json::to_string(&s.taste).unwrap_or_default();
        if picks(&self.set) != picks(&new) {
            self.taste_changed = Some(Instant::now());
        }
        let own = self.usual.is_some().then(|| self.set.sound());
        self.set = new;
        if let Some(own) = own {
            self.usual = Some(self.set.sound());
            self.set.take_sound(own);
        }
        (self.icon_edit, self.color_edit, self.theme_edit) = (None, None, None);
        self.apply_sound();
        self.mini_changed = true;
        self.actions.push(WindowAction::Keys);
        self.reload_look();
    }

    // ---------------------------------------------------------------- offline, storage

    pub fn set_offline(&mut self, on: bool) {
        self.set.offline_mode = on;
        net::OFFLINE.store(on, Ordering::Relaxed);
        self.save_settings();
        if on {
            self.pause_downloads();
            // What these two show has to be fetched. What's here is in the Library.
            if matches!(self.view(), View::Home | View::Explore) {
                self.go(View::Library);
                self.library_filter = 3;
            }
        } else {
            if self.library_filter == 3 {
                self.library_filter = 0;
            }
            self.stranded = false;
            self.load_view(false);
            self.missed();
        }
        self.tell(t(if on { "Offline mode: only what's on this PC plays" } else { "Offline mode is off" }));
    }

    /// Nothing can be fetched now: there's no internet, or offline mode is on.
    pub fn cut_off(&self) -> bool {
        self.set.offline_mode || self.no_network
    }

    /// The internet is gone, or back.
    fn network(&mut self, on: bool) {
        net::LOST.store(!on, Ordering::Relaxed);
        self.sync_look_again();
        if !on && !self.no_network && crate::proxy::is_own() {
            self.fail(t("Nothing comes through your proxy. It's in Settings, Connection"), "");
        }
        if std::mem::replace(&mut self.no_network, !on) != on {
            return self.actions.push(WindowAction::State);
        }
        if on {
            let waited = std::mem::take(&mut self.stranded) || self.open.error.is_some() || self.lyrics_down;
            self.tried = Default::default();
            self.missed();
            crate::discord::AGAIN.store(true, Ordering::Relaxed);
            self.show_discord();
            if waited && !self.set.offline_mode {
                self.done(t("Back online"));
            }
        }
    }

    /// What couldn't be had without the internet is fetched now.
    fn missed(&mut self) {
        if self.cut_off() {
            return;
        }
        self.images.missed();
        if std::mem::take(&mut self.lyrics_down) {
            self.load_lyrics(self.length);
        }
        if self.open.error.is_some() {
            self.load_view(true);
        }
        if *self.view() == View::Explore {
            self.load_explore();
        }
        if self.home.sections.is_empty() {
            self.build_home();
        }
    }

    /// Looks (now and then) at what's whole in the song cache and isn't downloaded.
    pub fn look_at_cache(&mut self) {
        let asked = self.cached.0.is_none();
        if !asked && self.cache_seen.0.is_some_and(|a| a.elapsed() < Duration::from_secs(4)) {
            return;
        }
        // (It used to go through all songs there are every four seconds: that kept 1.6 MB of them in memory for good.)
        let now = (place::cache_changed(), self.every_count(), offline::count());
        let same = self.cache_seen.1 == Some(now) && now.0.is_some();
        self.cache_seen = (Some(Instant::now()), Some(now));
        if same && !asked {
            return;
        }
        self.cached.0 = Some(Instant::now());
        let videos = place::all_cached();
        // Songs played before their names were kept: from everything that's known here.
        let nameless: HashSet<&String> = videos.iter().filter(|v| place::remembered(v).is_none()).collect();
        let mut found: HashMap<String, Song> = HashMap::new();
        if !nameless.is_empty() {
            let heard = self.listening.iter().map(|l| Arc::new(Track { title: l.title.clone(), artist: l.artist.clone(), spotify_id: l.spotify_id.clone(), image_url: l.image_url.clone(), ..Default::default() }));
            let home = self.home.sections.iter().flat_map(|s| &s.items).flat_map(|i| i.tracks.iter().cloned());
            for s in self.every_song().into_iter().chain(self.history.iter().cloned()).chain(self.context.iter().cloned()).chain(self.current.iter().cloned()).chain(home).chain(heard) {
                if let Some(v) = YT.known(&s).filter(|v| nameless.contains(v)) {
                    found.entry(v).or_insert(s);
                }
            }
        }
        let mut seen = HashSet::new();
        self.cached.1 = videos.iter().filter_map(|v| place::remembered(v).or_else(|| found.remove(v))).filter(|s| !offline::has(&s.key()) && seen.insert(s.key())).collect();
    }

    /// How many that are: asked for every frame, so it's only counted when there can be others.
    pub fn count_offline(&mut self) -> usize {
        let now = (offline::count(), self.cached.0, self.cached.1.len());
        if self.counted.0 != Some(now) {
            self.counted = (Some(now), now.0 + self.cached.1.iter().filter(|s| !offline::has(&s.key())).count());
        }
        self.counted.1
    }

    /// What plays without the internet: the downloads, and after them what's whole in the cache.
    pub fn offline_songs(&self) -> Vec<Song> {
        let mut all = offline::songs();
        all.extend(self.cached.1.iter().filter(|s| !offline::has(&s.key())).cloned());
        all
    }

    /// It plays without the internet: a file of yours, a download, or kept in the cache.
    pub fn is_here(&self, s: &Track) -> bool {
        s.local_path.is_some() || offline::has(&s.key()) || local::better(s).is_some() || YT.known(s).is_some_and(|v| place::has(&v))
    }

    /// A song that can't be had right now.
    pub fn is_away(&self, s: &Track) -> bool {
        self.cut_off() && !self.is_here(s)
    }

    /// It plays while YouTube refuses: it's on this PC, or only searches are refused and this one was looked up before.
    fn still_plays(&self, s: &Track) -> bool {
        self.is_here(s) || YT.rests().is_none() && YT.known(s).is_some()
    }

    /// The next song in the queue that's on this PC; the queue goes on from there.
    fn next_here(&mut self) -> Option<Song> {
        self.next_that(Self::is_here)
    }

    fn next_that(&mut self, fits: fn(&Self, &Track) -> bool) -> Option<Song> {
        if let Some(i) = self.up_next.iter().position(|s| fits(self, s)) {
            return Some(self.up_next.remove(i));
        }
        let n = self.order.len();
        let from = ((self.order_pos + 1).max(0) as usize).min(n);
        let around = if self.repeat == Repeat::All { from } else { 0 };
        let i = (from..n).chain(0..around).find(|i| fits(self, &self.context[self.order[*i]]))?;
        self.order_pos = i as i64;
        Some(self.context[self.order[i]].clone())
    }

    /// Without the internet: on with what's on this PC, and if that's nothing, everything stops.
    fn go_on_here(&mut self) {
        self.stranded = true;
        if let Some(s) = self.next_here() {
            self.tell(t("No internet, so on to songs that are on this PC"));
            return self.start(s, 0.0, false);
        }
        self.hush();
        self.play_number = self.player.stop();
        (self.resolving, self.hold) = (false, false);
        self.actions.push(WindowAction::State);
        self.fail(t("No internet, and nothing else in the queue is on this PC. Paused"), "nothing left to play");
    }

    /// The songs of an album you saved, when its page can't be had.
    pub fn saved_from(&self, album: &str, artist: &str) -> Vec<Song> {
        use crate::screens::album_key;
        let (album, artist) = (album_key(album), album_key(artist));
        self.every_song().into_iter().filter(|s| album_key(&s.album) == album && (artist.is_empty() || s.artist.split([',', '&']).any(|a| album_key(a) == artist))).collect()
    }

    /// A song that isn't here gives way to the next one that is.
    fn play_here_instead(&mut self, away: Song) {
        if let Some(i) = self.up_next.iter().position(|s| !self.is_away(s)) {
            let s = self.up_next.remove(i);
            self.tell(&tf("“{0}” isn't on this PC, so on to the next one that is", &[&away.title]));
            return self.start(s, 0.0, false);
        }
        let from = (self.order_pos + 1).max(0) as usize;
        if let Some(i) = (from..self.order.len()).find(|i| !self.is_away(&self.context[self.order[*i]])) {
            self.order_pos = i as i64;
            let s = self.context[self.order[i]].clone();
            self.tell(&tf("“{0}” isn't on this PC, so on to the next one that is", &[&away.title]));
            return self.start(s, 0.0, false);
        }
        self.actions.push(WindowAction::State);
        self.offer(&tf("“{0}” isn't on this PC. Go online to play it?", &[&away.title]), move |a| {
            a.set_offline(false);
            a.start(away, 0.0, false);
        });
        if let Some(n) = &mut self.notice {
            n.tip = "Click to switch offline mode off";
        }
    }

    /// Counts what's kept on this PC, now and then while Settings shows it.
    pub fn measure_storage(&mut self) {
        if self.storage_at.is_some_and(|a| a.elapsed() < Duration::from_secs(20)) {
            return;
        }
        self.storage_at = Some(Instant::now());
        spawn(|| [place::size(&place::OFFLINE), place::size(&place::MUSIC), place::size(&place::CACHE), place::size(&store::LOCAL.join("covers"))], |app, s| app.storage = s);
    }

    pub fn shut_down(&mut self) {
        self.record_listen();
        if let Some(s) = self.saving.take() {
            let _ = s.join();
        }
        self.save_session();
        self.write_settings();
        self.sync_end();
        self.hush();
        self.player.stop();
    }

    // ---------------------------------------------------------------- saying things

    fn notice(&mut self, text: &str, tone: Tone, secs: Option<f32>, click: Option<Box<dyn FnOnce(&mut App) + Send>>) -> u64 {
        let number = self.next_number();
        self.notice = Some(Notice { text: text.into(), tone, part: None, until: secs.map(|s| Instant::now() + Duration::from_secs_f32(s)), click, tip: "", number });
        number
    }

    pub fn tell(&mut self, text: &str) {
        self.notice(text, Tone::Plain, Some(reading(text, 3.0)), None);
    }

    pub fn working(&mut self, text: &str) -> u64 {
        self.notice(text, Tone::Busy, None, None)
    }

    pub fn done(&mut self, text: &str) {
        self.notice(text, Tone::Done, Some(reading(text, 2.2)), None);
    }

    /// Something that can be taken back with a click.
    pub fn offer(&mut self, text: &str, click: impl FnOnce(&mut App) + Send + 'static) {
        self.notice(text, Tone::Plain, Some(reading(text, 9.0)), Some(Box::new(click)));
    }

    /// What went wrong, and why if that's worth saying. A click opens the log.
    pub fn fail_by(&mut self, text: &str, e: &Error) {
        if let (Error::Refused(_), Some(why)) = (e, e.plain()) {
            // (It's nothing about this song, and there's only room for one sentence: the one that helps.)
            return self.fail(t(why), &format!("{text}: {e}"));
        }
        let text = e.plain().map_or(text.to_string(), |why| format!("{text}: {}", t(why)));
        self.fail(&text, &e.to_string());
    }

    pub fn fail(&mut self, text: &str, why: &str) {
        store::log(&format!("{text}: {why}"));
        let open_log = |_: &mut App| crate::win::open(&store::LOCAL.join("logs").join("yield.log").to_string_lossy());
        self.notice(text, Tone::Bad, Some(reading(text, 6.5)), Some(Box::new(open_log)));
        if let Some(n) = &mut self.notice {
            n.tip = "Click to open the log";
        }
    }

    pub fn drop_notice(&mut self, number: u64) {
        if self.notice.as_ref().is_some_and(|n| n.number == number) {
            self.notice = None;
        }
    }

    // ---------------------------------------------------------------- liked songs, playlists, downloads

    pub fn is_liked(&self, s: &Track) -> bool {
        let key = s.key();
        self.far_likes(&key).unwrap_or_else(|| self.liked_keys.contains(&key))
    }

    pub fn toggle_like(&mut self, s: &Song) {
        let key = s.key();
        if self.far_likes(&key).is_some() {
            self.far_do("like", serde_json::json!({ "key": key }), |f| f.turn_liked());
            return;
        }
        if self.liked_keys.remove(&key) {
            self.liked.retain(|x| x.key() != key);
        } else {
            self.liked_keys.insert(key);
            self.liked.insert(0, self.own_copy(s));
        }
        store::save("liked.json", &self.liked);
        if *self.view() == View::Liked {
            self.load_view(false);
        }
    }

    /// With its cover, if that was looked up.
    fn own_copy(&self, s: &Song) -> Song {
        match links::cover(s) {
            Some(c) if s.image_url.is_none() => Arc::new(Track { image_url: Some(c), ..(**s).clone() }),
            _ => s.clone(),
        }
    }

    pub fn save_playlists(&self) {
        store::save("playlists.json", &self.playlists);
    }

    pub fn add_to(&mut self, id: &str, songs: &[Song]) {
        let songs: Vec<Song> = songs.iter().map(|s| self.own_copy(s)).collect();
        let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) else { return };
        // The same song from another place counts too.
        let who = |t: &Track| (squash(&clean_title(&t.title)), squash(t.primary_artist()));
        let mut have: HashSet<_> = p.tracks.iter().map(|t| who(t)).collect();
        let new: Vec<Song> = songs.into_iter().filter(|s| have.insert(who(s))).collect();
        let (n, name) = (new.len(), p.name.clone());
        p.tracks.extend(new);
        self.save_playlists();
        if n == 0 { self.done(&tf("Already in “{0}”", &[&name])) } else { self.done(&tf("Added to “{0}”", &[&name])) }
        if *self.view() == View::Mine(id.into()) {
            self.load_view(false);
        }
    }

    pub fn remove_from(&mut self, id: &str, song: &Song) {
        let Some(p) = self.playlists.iter_mut().find(|p| p.id == id) else { return };
        let Some(at) = p.tracks.iter().position(|t| Arc::ptr_eq(t, song) || t.key() == song.key()) else { return };
        let gone = p.tracks.remove(at);
        self.save_playlists();
        self.load_view(false);
        let id = id.to_string();
        self.offer(&tf("Removed “{0}”. Undo?", &[&gone.title]), move |app| {
            if let Some(p) = app.playlists.iter_mut().find(|p| p.id == id) {
                p.tracks.insert(at.min(p.tracks.len()), gone);
            }
            app.save_playlists();
            app.load_view(false);
        });
    }

    pub fn delete_playlist(&mut self, id: &str) {
        let Some(at) = self.playlists.iter().position(|p| p.id == id) else { return };
        let gone = self.playlists.remove(at);
        self.save_playlists();
        if *self.view() == View::Mine(id.into()) {
            self.go(View::Library);
        }
        self.offer(&tf("Deleted “{0}”. Undo?", &[&gone.name]), move |app| {
            app.playlists.insert(at.min(app.playlists.len()), gone);
            app.save_playlists();
        });
    }

    pub fn edit_playlist(&mut self, id: Option<String>, songs: Vec<Song>) {
        let number = dice() >> 8;
        let mut e = Editor { songs, ..Default::default() };
        if let Some(p) = id.as_ref().and_then(|i| self.playlists.iter().find(|p| p.id == *i)) {
            e.name.set(&p.name);
            e.about.set(&p.description);
            let own = p.cover_path.clone().or_else(|| p.cover_url.clone());
            let song = p.tracks.iter().find_map(|t| t.image_url.clone());
            // Without either, it has had one of Yield's all along.
            e.pages = crate::presets::Pages::open(own.or_else(|| if song.is_none() { p.cover() } else { None }), song, number);
        } else {
            e.pages = crate::presets::Pages::open(None, e.songs.iter().find_map(|s| links::cover(s)), number);
            e.pages.draw_one();
            e.name.set(&tf("My playlist {0}", &[&(self.playlists.len() + 1)]));
            e.name.select_all();
        }
        e.id = id;
        self.editor = e;
        self.overlay = Overlay::Editor;
    }

    pub fn keep_edit(&mut self) {
        let e = std::mem::take(&mut self.editor);
        let name = if e.name.text.trim().is_empty() { t("New Playlist").to_string() } else { e.name.text.trim().to_string() };
        self.overlay = Overlay::None;
        if let Some(p) = e.id.as_ref().and_then(|i| self.playlists.iter_mut().find(|p| p.id == *i)) {
            p.name = name;
            p.description = e.about.text.trim().into();
            let cover = e.pages.chosen();
            if cover != p.cover_url || cover.is_none() {
                (p.cover_path, p.cover_url) = (cover, None);
            }
            self.save_playlists();
            return self.load_view(false);
        }
        let tracks = e.songs.iter().map(|s| self.own_copy(s)).collect();
        let p = UserPlaylist { id: format!("{:016x}", dice()), name, description: e.about.text.trim().into(), cover_path: e.pages.chosen(), tracks, created: Some(store::now_iso()), ..Default::default() };
        let id = p.id.clone();
        self.playlists.insert(0, p);
        self.save_playlists();
        self.go(View::Mine(id));
    }

    pub fn is_kept(&self, id: &str) -> bool {
        self.set.saved_collections.iter().any(|c| c.id == id)
    }

    pub fn toggle_kept(&mut self) {
        let Some(c) = self.open.page.collection.clone() else { return };
        if self.is_kept(&c.id) {
            return self.unkeep(&c.id);
        }
        self.set.saved_collections.insert(0, Collection { added: Some(store::now_iso()), ..c.clone() });
        self.imported.insert(c.id.clone(), self.open.page.songs.clone());
        self.done(&tf("Added “{0}” to your library", &[&c.name]));
        store::save("library-tracks.json", &self.imported);
        self.save_settings();
    }

    pub fn toggle_pin(&mut self, key: String) {
        if self.set.pinned_library.contains(&key) { self.set.pinned_library.retain(|k| *k != key) } else { self.set.pinned_library.push(key) }
        self.save_settings();
    }

    pub fn find_locals(&mut self) {
        spawn(local::scan, |app, found| {
            app.locals = found;
            if *app.view() == View::Local {
                app.load_view(false);
            }
        });
    }

    /// Files dropped on the window go in the Music folder.
    pub fn take_files(&mut self, files: Vec<String>) {
        let (fonts, files): (Vec<String>, Vec<String>) = files.into_iter().partition(|f| crate::fonts::is_font(f));
        if !fonts.is_empty() {
            self.take_fonts(fonts);
            if files.is_empty() {
                return;
            }
        }
        let n = self.working(t("Adding your files"));
        spawn(move || local::take(&files), move |app, count| {
            app.drop_notice(n);
            if count == 0 {
                return app.done(t("No music in there that Yield can play"));
            }
            app.done(&tf("Added {0} of your own songs", &[&count]));
            app.find_locals();
        });
    }

    /// The playing song's cover is wanted in any case, also with the window closed: Discord and Windows show it too.
    pub fn want_this_cover(&mut self, s: &Song) {
        let Some(id) = s.spotify_id.clone().filter(|_| links::cover(s).is_none()) else { return };
        self.covers_asked.insert(id.clone());
        let key = s.key();
        spawn(move || (0..3).any(|n| {
            std::thread::sleep(Duration::from_secs(n * 3));
            links::find_cover(&id).is_ok()
        }), move |app, found| if found {
            links::save_covers();
            if app.current.as_ref().is_some_and(|c| c.key() == key) {
                app.actions.push(WindowAction::Song);
            }
        });
    }

    /// Covers of Spotify's songs aren't in its lists: looked up once, as they come into sight.
    pub fn want_cover(&mut self, s: &Song) {
        let Some(id) = s.spotify_id.clone().filter(|_| s.image_url.is_none()) else { return };
        if self.covers_asked.len() - links::COVERS.lock().unwrap().len().min(self.covers_asked.len()) > 24 || !self.covers_asked.insert(id.clone()) {
            return;
        }
        spawn(move || links::find_cover(&id), |app, _| {
            if app.covers_asked.len() % 12 == 0 {
                links::save_covers();
            }
        });
    }

    // ---------------------------------------------------------------- pages

    pub fn view(&self) -> &View {
        &self.views[self.view_at]
    }

    pub fn go(&mut self, v: View) {
        self.overlay = Overlay::None;
        self.cinema = false;
        if *self.view() == v {
            return;
        }
        self.views.truncate(self.view_at + 1);
        self.views.push(v);
        if self.views.len() > 60 {
            self.views.remove(0);
        }
        self.view_at = self.views.len() - 1;
        self.load_view(true);
    }

    pub fn step_view(&mut self, by: i32) {
        let to = self.view_at as i32 + by;
        if to >= 0 && (to as usize) < self.views.len() {
            self.view_at = to as usize;
            self.load_view(true);
        }
    }

    pub fn load_view(&mut self, fresh: bool) {
        use crate::pages::kept;
        const DAY: Duration = Duration::from_secs(24 * 3600);
        let number = self.next_number();
        let view = self.view().clone();
        self.bio_open &= !fresh;
        let keep = if fresh { Open::default() } else { std::mem::take(&mut self.open) };
        self.open = Open { number, loading: false, error: None, page: Default::default(), ..keep };
        let many = |n: usize| if n == 1 { t("1 song").to_string() } else { tf("{0} songs", &[&n]) };
        let show = |app: &mut App, title: String, subtitle: String, image: Option<String>, songs: Vec<Song>| {
            app.open.page = Page { title, subtitle, image, songs, ..Default::default() }.into();
        };
        match view {
            View::Home | View::Library => {}
            View::Explore => self.load_explore(),
            View::Liked => show(self, t("Liked Songs").into(), t("saved on this PC").into(), None, self.liked.clone()),
            View::Releases => {
                let items: Vec<Tile> = self.releases.found.iter().map(releases::tile).collect();
                let about = if items.is_empty() { t("Nothing yet. Follow artists with the bell on their page, and what they release shows up here.") } else { "" };
                let sections = if items.is_empty() { vec![] } else { vec![Section { items, wrap: true, ..Default::default() }] };
                self.open.page = Page { title: t("New music").into(), subtitle: t("From the artists you follow").into(), description: about.into(), sections, ..Default::default() }.into();
            }
            View::Downloads => {
                self.cached.0 = None;
                self.look_at_cache();
                let songs = self.offline_songs();
                show(self, t("Offline songs").into(), t("Play without the internet").into(), None, songs);
            }
            View::Local => show(self, t("Your own music").into(), many(self.locals.len()), None, self.locals.clone()),
            View::Mine(id) => {
                if let Some(p) = self.playlists.iter().find(|p| p.id == id).cloned() {
                    show(self, p.name.clone(), if p.author.is_empty() { t("Playlist").into() } else { p.author.clone() }, p.cover(), p.tracks.clone());
                    self.open.page.description = p.description;
                }
            }
            View::Mix(title) => {
                let mix = self.home.sections.iter().flat_map(|s| &s.items).find(|i| i.kind == TileKind::Mix && i.title == title).cloned();
                if let Some(m) = mix {
                    let about = m.description.clone();
                    show(self, m.title, m.subtitle, m.image, m.tracks);
                    self.open.page.description = about;
                }
            }
            View::Kept(id) => {
                let Some(c) = self.set.saved_collections.iter().find(|c| c.id == id).cloned() else { return };
                if let Some(songs) = self.imported.get(&id).filter(|s| !s.is_empty()) {
                    // What was there last time, at once; and what's there now, when it comes.
                    self.open.page = Page { title: c.name.clone(), subtitle: c.owner.clone(), image: c.image_url.clone(), songs: songs.clone(), collection: Some(c.clone()), ..Default::default() }.into();
                }
                if let Some(l) = links::of(&c) {
                    self.fetch(move || links::open(&l, &progress(number)));
                }
            }
            View::Album(id) => self.fetch(move || kept(&format!("album {id}"), DAY * 3, || ytm::album(&id))),
            View::Playlist(id) => self.fetch(move || kept(&format!("playlist {id}"), DAY / 48, || ytm::playlist(&id, 1000))),
            View::Songs(id, artist) => {
                let title = tf("{0}: all songs", &[&artist]);
                self.fetch(move || kept(&format!("songs {id}"), DAY / 2, || ytm::playlist(&id, 1000)).map(|p| Page { title, ..p }));
            }
            View::Artist(id) => self.fetch(move || kept(&format!("artist {id}"), DAY / 2, || ytm::artist(&id))),
            View::Browse(id, params, title) => self.fetch(move || {
                let mut p = kept(&format!("browse {id} {params:?}"), DAY / 4, || ytm::browse(&id, params.as_deref()))?;
                if p.title.is_empty() {
                    p.title = title;
                } else if title != p.title {
                    p.subtitle = title; // "Kanye West", "Albums"
                }
                // A single row on its own page shows every tile.
                if let [only] = p.sections.as_mut_slice() {
                    only.wrap = true;
                    if only.title == p.title || only.title == p.subtitle {
                        only.title.clear();
                    }
                }
                Ok(p)
            }),
            View::Link(url) => {
                if let Some(l) = links::parse(&url) {
                    self.fetch(move || links::open(&l, &progress(number)));
                }
            }
            View::Named(album, artist) if net::gone() => {
                let songs = self.saved_from(&album, &artist);
                let image = songs.iter().find_map(|s| links::cover(s));
                show(self, album, artist, image, songs);
            }
            View::Named(album, artist) => {
                let saved: Vec<Song> = self.every_song().into_iter().filter(|s| squash(&s.album) == squash(&album) && squash(s.primary_artist()) == squash(artist.split(',').next().unwrap_or(""))).collect();
                self.fetch(move || match ytm::find_album(&album, artist.split(',').next().unwrap_or("")).map(|t| t.and_then(|t| t.id)) {
                    Ok(Some(id)) => kept(&format!("album {id}"), DAY * 3, || ytm::album(&id)),
                    // (Nobody answered, and there's nothing here to show instead.)
                    Err(e) if saved.is_empty() => Err(e),
                    // Not on YouTube Music: the songs you saved from it.
                    _ => Ok(Page { title: album, subtitle: artist, image: saved.iter().find_map(|s| s.image_url.clone()), songs: saved, ..Default::default() }),
                });
            }
            View::NamedArtist(name) => self.fetch(move || match ytm::the_artist(&name)?.and_then(|t| t.id) {
                Some(id) => kept(&format!("artist {id}"), DAY / 2, || ytm::artist(&id)),
                None => net::other("YouTube Music doesn't have that artist"),
            }),
        }
    }

    fn fetch(&mut self, work: impl FnOnce() -> net::Result<Page> + Send + 'static) {
        let number = self.open.number;
        self.open.loading = true;
        spawn(work, move |app, found| {
            if app.open.number != number {
                return;
            }
            app.open.loading = false;
            app.open.progress = None;
            match found {
                Ok(p) => {
                    if let Some(c) = p.collection.as_ref().filter(|c| app.is_kept(&c.id) && !p.songs.is_empty()) {
                        app.imported.insert(c.id.clone(), p.songs.clone());
                        store::save("library-tracks.json", &app.imported);
                    }
                    let songs = p.all_songs_id.is_some() && p.is_artist;
                    app.open.page = p.into();
                    crate::memory::tidy();
                    if songs {
                        app.more_songs(100); // (the page itself comes with five)
                    }
                }
                Err(e) if app.open.page.songs.is_empty() => {
                    store::log(&format!("page: {e}"));
                    app.open.error = Some(if matches!(e, Error::Down(_)) { t("No internet right now. Try again in a moment.").into() } else { e.to_string() });
                }
                Err(e) => store::log(&format!("page: {e}")),
            }
        });
    }

    /// More of an artist's songs, added to the ones that are there.
    pub fn more_songs(&mut self, most: usize) {
        let Some(id) = self.open.page.all_songs_id.clone() else { return };
        if !self.open.asked.insert(format!("songs {most}")) {
            return;
        }
        let number = self.open.number;
        spawn(move || ytm::playlist(&id, most), move |app, found| match found {
            Ok(p) if app.open.number == number => add_songs(&mut app.open.page.songs, p.songs),
            Ok(_) => {}
            Err(e) => store::log(&format!("the artist's songs: {e}")),
        });
    }

    /// The end of a row of tiles is near: the rest of it. `explore`: it's there, not on the open page.
    pub fn more_tiles(&mut self, explore: bool, n: usize) {
        let rows = if explore { &self.explore.rows } else { &self.open.page.sections };
        let Some(s) = rows.get(n) else { return };
        let Some(id) = s.more_id.clone().filter(|_| !s.wrap && !s.items.is_empty()) else { return };
        let (params, kind, title) = (s.more_params.clone(), s.items[0].kind, s.title.clone());
        let list = id.starts_with("VL");
        if kind != TileKind::Track && (list || id.starts_with("MPREb") || params.is_none() && id.starts_with("UC")) {
            return; // (that's a page of its own, not more of these)
        }
        let number = if explore { 0 } else { self.open.number };
        let asked = if explore { &mut self.explore.asked } else { &mut self.open.asked };
        if !asked.insert(format!("{id} {params:?} {title}")) {
            return;
        }
        let work = move || if list { ytm::playlist(&id, 100).map(|p| (p.songs, vec![])) } else { ytm::browse(&id, params.as_deref()).map(|p| (vec![], p.sections.into_iter().flat_map(|s| s.items).collect::<Vec<_>>())) };
        spawn(work, move |app, found| {
            let (songs, tiles) = match found {
                Ok(f) => f,
                Err(e) => return store::log(&format!("the rest of {title}: {e}")),
            };
            if !explore && app.open.number != number {
                return;
            }
            let rows = if explore { &mut app.explore.rows } else { &mut app.open.page.sections };
            let Some(s) = rows.get_mut(n).filter(|s| s.title == title && !s.items.is_empty()) else { return };
            if kind == TileKind::Track {
                // They play on through their row, so every one knows all of them.
                let mut all = s.items[0].tracks.clone();
                let more = songs.into_iter().chain(tiles.iter().filter(|t| t.kind == kind).filter_map(|t| t.tracks.get(t.index).cloned())).collect();
                add_songs(&mut all, more);
                s.items = all.iter().enumerate().map(|(i, t)| ytm::song_tile(t, &all, i)).collect();
                return;
            }
            let by = s.items[0].by.clone();
            let mut have: HashSet<String> = s.items.iter().map(|i| i.id.clone().unwrap_or(i.title.clone())).collect();
            s.items.extend(tiles.into_iter().filter(|t| t.kind == kind && have.insert(t.id.clone().unwrap_or(t.title.clone()))).map(|mut t| {
                if t.by.is_empty() {
                    t.by = by.clone();
                }
                t
            }));
        });
    }

    /// How many songs are in the library, counted the quick way: it changes when songs come or go.
    pub fn every_count(&self) -> u64 {
        (self.liked.len() + self.playlists.iter().map(|p| p.tracks.len()).sum::<usize>() + self.imported.values().map(Vec::len).sum::<usize>() + self.locals.len()) as u64
    }

    pub fn every_song(&self) -> Vec<Song> {
        let mut seen = HashSet::new();
        self.liked.iter().chain(self.playlists.iter().flat_map(|p| &p.tracks)).chain(self.imported.values().flatten()).chain(&self.locals).filter(|s| seen.insert(s.key())).cloned().collect()
    }

    pub fn build_home(&mut self) {
        self.build_home_from(store::now_secs() as u64 / 86_400);
    }

    pub fn build_home_from(&mut self, seed: u64) {
        if std::mem::replace(&mut self.home_busy, true) {
            return;
        }
        let (heard, liked, taste) = (self.listening.clone(), self.liked.clone(), self.set.taste.clone());
        let library: Vec<Song> = self.playlists.iter().flat_map(|p| &p.tracks).chain(self.imported.values().flatten()).cloned().collect();
        spawn(move || home::build(&heard, &liked, &library, &taste, seed), |app, found| {
            app.home_busy = false;
            crate::memory::tidy(); // (Spotify's artists were read in for it)
            match found {
                Ok(h) => {
                    store::save("home-yield.json", &h);
                    app.home = h;
                }
                Err(e) if app.home.sections.is_empty() && !app.cut_off() => app.fail_by(t("Couldn't refresh Home"), &e),
                Err(e) => store::log(&format!("home: {e}")),
            }
        });
    }

    /// The artist's photo, if it's known by now; asked for once.
    pub fn face(&mut self, artist: &str) -> Option<String> {
        let name = artist.trim().to_lowercase();
        let known = self.faces.get(&name).cloned();
        // (One that isn't known takes a search: if there were many lately, it's for another time.)
        if !name.is_empty() && !self.faces_asked.contains(&name) && (known.is_some() || YT.may_look_aside()) {
            self.faces_asked.insert(name.clone());
            let (artist, had) = (artist.trim().to_string(), known.clone());
            let find = move || {
                // Only the very artist: somebody else's face would be worse than none.
                let found = had.or_else(|| ytm::find_artist(&artist).filter(|f| squash(&f.title) == squash(&artist)).and_then(|f| f.image))?;
                // Some have a picture of nothing but black there. Then it's the one on Spotify, or none ("").
                Some(if found.is_empty() || images::is_blank(&found) { home::photo_of(&artist).unwrap_or_default() } else { found })
            };
            spawn(find, |app, found| {
                if let Some(f) = found.filter(|f| app.faces.get(&name) != Some(f)) {
                    app.faces.insert(name, f);
                    store::save("artist-photos.json", &app.faces);
                    app.show_discord(); // (the picture may be the playing song's)
                }
            });
        }
        known.filter(|f| !f.is_empty())
    }

    pub fn open_tile(&mut self, tile: &Tile) {
        let (was, number) = (self.view_at, self.open.number);
        self.open_kind(tile);
        if (was, number) != (self.view_at, self.open.number) {
            self.open.name = tile.title.clone();
        }
        if self.open.page.image.is_none() && !matches!(tile.kind, TileKind::Track | TileKind::Category) {
            self.open.back = tile.image.clone();
        }
    }

    fn open_kind(&mut self, tile: &Tile) {
        match (tile.kind, tile.id.clone()) {
            (TileKind::Track, _) => if tile.tracks.get(tile.index).cloned().is_none_or(|s| !self.stays_silent(&s)) {
                self.play_list(tile.tracks.clone(), Some(tile.index), true)
            },
            (TileKind::Mix, _) => self.go(View::Mix(tile.title.clone())),
            (TileKind::Album, Some(id)) => self.go(View::Album(id)),
            (TileKind::Artist, Some(id)) => self.go(View::Artist(id)),
            (TileKind::Playlist, Some(id)) => self.go(View::Playlist(id)),
            (TileKind::SpotAlbum, Some(id)) => self.go(View::Link(format!("spotify:album:{id}"))),
            (TileKind::SpotArtist, _) => self.go(View::NamedArtist(tile.title.clone())),
            (TileKind::Named, _) => self.go(View::Named(tile.title.clone(), tile.by.clone())),
            (TileKind::Category, Some(id)) => self.go(View::Browse(id, tile.params.clone(), tile.title.clone())),
            _ => {}
        }
    }

    pub fn open_artist(&mut self, s: &Track) {
        match &s.artist_id {
            Some(id) => {
                self.go(View::Artist(id.clone()));
                self.open.name = s.primary_artist().into();
            }
            None if !s.primary_artist().is_empty() => self.go(View::NamedArtist(s.primary_artist().into())),
            None => {}
        }
    }

    /// One of a song's artists.
    pub fn open_credit(&mut self, a: &Credit) {
        match &a.id {
            Some(id) => {
                self.go(View::Artist(id.clone()));
                self.open.name = a.name.clone();
            }
            None if !a.name.is_empty() => self.go(View::NamedArtist(a.name.clone())),
            None => {}
        }
    }

    pub fn open_album(&mut self, s: &Track) {
        match &s.album_id {
            Some(id) => self.go(View::Album(id.clone())),
            None if !s.album.is_empty() && s.album != "YouTube" => self.go(View::Named(s.album.clone(), s.artist.clone())),
            None => return,
        }
        self.open.name = s.album.clone();
        self.open.back = links::cover(s);
    }

    /// A pasted link: opened, and kept if it's a playlist or an album.
    pub fn import(&mut self) {
        let text = self.import.text.trim().to_string();
        let Some(link) = links::parse(&text) else { return };
        self.import.set("");
        self.overlay = Overlay::None;
        let n = self.working(&tf("Importing: {0}", &[&t(link.describe())]));
        let view = View::Link(text);
        self.views.truncate(self.view_at + 1);
        self.views.push(view);
        self.view_at = self.views.len() - 1;
        let number = self.next_number();
        self.open = Open { number, loading: true, ..Default::default() };
        spawn(move || links::open(&link, &progress(number)), move |app, found| {
            app.drop_notice(n);
            match found {
                Ok(p) => {
                    let songs = p.songs.clone();
                    let is_list = p.collection.is_some() && !p.is_artist;
                    if app.open.number == number {
                        app.open.loading = false;
                        app.open.page = p.clone().into();
                    }
                    if let Some(c) = p.collection.filter(|c| is_list && !app.is_kept(&c.id)) {
                        app.set.saved_collections.insert(0, Collection { added: Some(store::now_iso()), ..c.clone() });
                        let kept = songs.clone();
                        app.imported.insert(c.id.clone(), songs);
                        store::save("library-tracks.json", &app.imported);
                        app.save_settings();
                        app.done(&tf("Added “{0}” to your library", &[&c.name]));
                        if app.set.import_check {
                            app.check_songs(c.name.clone(), kept, true);
                        }
                    } else if songs.len() == 1 {
                        app.play_list(songs, Some(0), false);
                    }
                }
                Err(e) => {
                    if app.open.number == number {
                        (app.open.loading, app.open.error) = (false, Some(e.to_string()));
                    }
                    app.fail_by(t("Couldn't open that link"), &e);
                }
            }
        });
    }

    // ---------------------------------------------------------------- whether an import found the right songs

    /// Looks the songs up on YouTube one after the other. With doubts, a notice offers to go through them.
    pub fn check_songs(&mut self, name: String, songs: Vec<Song>, quietly: bool) {
        let mut seen = HashSet::new();
        let all: Vec<Song> = songs.into_iter().filter(|s| s.local_path.is_none() && (s.spotify_id.is_some() || s.youtube_id.is_none()) && !s.title.trim().is_empty() && !(quietly && YT.known(s).is_some()) && seen.insert(s.key())).take(if quietly { 400 } else { 5000 }).collect();
        if all.is_empty() {
            if !quietly {
                self.done(t("Nothing to check: these songs come straight from YouTube Music"));
            }
            return;
        }
        let total = all.len();
        let words = if total > crate::manners::SEARCHES { "Checking “{0}” slowly, so YouTube keeps answering" } else { "Checking “{0}”" };
        let n = if quietly { 0 } else { self.working(&tf(words, &[&name])) };
        let work = move || {
            let next = AtomicUsize::new(0);
            let (found, failed) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
            let refused = Mutex::new(None);
            std::thread::scope(|s| {
                for _ in 0..if quietly { 1 } else { 2 } {
                    s.spawn(|| loop {
                        // (Not all at once: whoever searches too much isn't answered any more, and then songs don't play either.)
                        loop {
                            match YT.search_pace() {
                                Some(Duration::ZERO) => break,
                                Some(left) => std::thread::sleep(left),
                                None => {
                                    refused.lock().unwrap().get_or_insert(Error::Refused("search".into()));
                                    return;
                                }
                            }
                        }
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(song) = all.get(i) else { break };
                        match YT.review(song) {
                            Ok((pick, why, choices)) => found.lock().unwrap().push((i, pick, why, choices)),
                            // (No connection: the rest another time.)
                            Err(_) if failed.fetch_add(1, Ordering::SeqCst) > 8 => break,
                            Err(_) => {}
                        }
                        if quietly {
                            std::thread::sleep(Duration::from_millis(150));
                        } else {
                            post(move |app| if let Some(x) = app.notice.as_mut().filter(|x| x.number == n) { x.part = Some((i + 1) as f32 / total as f32) });
                        }
                    });
                }
            });
            let mut found = found.into_inner().unwrap();
            found.sort_by_key(|f| f.0);
            (all, found, refused.into_inner().unwrap())
        };
        spawn(work, move |app, (all, found, refused)| {
            app.drop_notice(n);
            let gone: HashSet<String> = found.iter().filter(|f| f.1.is_some()).map(|f| all[f.0].key()).collect();
            app.missing.retain(|m| !gone.contains(&m.track.key()));
            let lost: Vec<Song> = found.iter().filter(|f| f.1.is_none() && f.2.is_some()).map(|f| all[f.0].clone()).filter(|s| app.missing.iter().all(|m| m.track.key() != s.key())).collect();
            let unfound = lost.len();
            app.missing.splice(0..0, lost.into_iter().map(|track| Missing { track, from: name.clone(), when: store::now_iso() }));
            app.missing.truncate(300);
            store::save("missing-songs.json", &app.missing);
            let doubts: Vec<Doubtful> = found.into_iter().filter_map(|(i, pick, why, choices)| Some(Doubtful { song: all[i].clone(), why: why?, pick, choices: choices.into_iter().take(5).collect(), settled: false })).collect();
            if doubts.is_empty() {
                match refused {
                    _ if quietly => {}
                    Some(e) => app.fail_by(t("Couldn't check all of the songs"), &e),
                    None => app.done(&tf("All {0} songs look right", &[&total])),
                }
                return;
            }
            let d = doubts.len();
            app.review_note = if d == 1 { tf("1 of the {0} songs in “{1}” may not be the right one.", &[&total, &name]) } else { tf("{0} of the {1} songs in “{2}” may not be the right ones.", &[&d, &total, &name]) };
            if unfound > 0 {
                app.review_note += " ";
                app.review_note += &if unfound == 1 { t("1 wasn't found at all: it's also kept in Settings, Import.").to_string() } else { tf("{0} weren't found at all: they're also kept in Settings, Import.", &[&unfound]) };
            }
            app.doubtful = doubts;
            if quietly {
                app.offer(&if d == 1 { t("1 imported song may be the wrong one. Check it?").to_string() } else { tf("{0} imported songs may be the wrong ones. Check them?", &[&d]) }, |a| a.over(Overlay::Review));
            } else {
                app.over(Overlay::Review);
            }
        });
    }

    /// This is the one: from now on it plays for the song, in every playlist.
    pub fn pick_match(&mut self, at: usize, video: Option<String>) {
        self.stop_sample();
        let Some(d) = self.doubtful.get_mut(at) else { return };
        d.settled = true;
        if let Some(v) = video {
            YT.choose(&d.song.key(), &v);
            d.pick = Some(v);
            let key = d.song.key();
            self.missing.retain(|m| m.track.key() != key);
            store::save("missing-songs.json", &self.missing);
        }
        if self.doubtful.iter().all(|d| d.settled) {
            self.leave();
            self.done(t("All checked"));
        }
    }

    // ---------------------------------------------------------------- moving the storage

    /// Downloads, your files and the song cache go to another folder; None is back to the usual place.
    pub fn move_storage(&mut self, dir: Option<std::path::PathBuf>) {
        if self.moving {
            return;
        }
        if let Some(why) = dir.as_ref().and_then(|d| place::problem(d)) {
            return self.fail(&why, "storage");
        }
        if self.downloads.on && !self.downloads.paused {
            return self.fail(t("Pause your downloads first"), "storage");
        }
        self.moving = true;
        let stop: Arc<std::sync::atomic::AtomicBool> = Default::default();
        self.stop_move = stop.clone();
        let n = self.working(t("Moving your music"));
        if let Some(x) = &mut self.notice {
            let stop = stop.clone();
            x.click = Some(Box::new(move |_: &mut App| stop.store(true, Ordering::Relaxed)));
            x.tip = "Click to cancel";
        }
        let work = move || {
            let last = std::cell::Cell::new(Instant::now());
            place::copy(dir.as_deref(), &stop, |done, total| if last.get().elapsed() > Duration::from_millis(100) {
                last.set(Instant::now());
                post(move |app| if let Some(x) = app.notice.as_mut().filter(|x| x.number == n) { x.part = Some((done as f64 / total.max(1) as f64) as f32) });
            })
        };
        spawn(work, move |app, done| {
            app.drop_notice(n);
            app.moving = false;
            match done {
                Ok(()) => app.actions.push(WindowAction::Restart),
                Err(_) if app.stop_move.load(Ordering::Relaxed) => app.tell(t("Nothing was moved")),
                Err(e) => app.fail(t("Couldn't move your music. It's all still where it was"), &e),
            }
        });
    }

    // ---------------------------------------------------------------- search

    pub fn open_search(&mut self) {
        self.overlay = Overlay::Search;
        self.search.edit.select_all();
    }

    pub fn search_changed(&mut self) {
        let q = self.search.edit.text.trim().to_lowercase();
        self.search.mine = if q.is_empty() { vec![] } else { self.every_song().into_iter().filter(|s| q.split_whitespace().all(|w| format!("{} {} {}", s.title, s.artist, s.album).to_lowercase().contains(w))).take(6).collect() };
        (self.search.since, self.search.rest) = (Some(Instant::now()), None);
        self.search.ai = false;
        if q.is_empty() {
            (self.search.songs, self.search.tiles, self.search.busy, self.search.tiles_busy) = (vec![], vec![], false, false);
            self.search.asked.clear();
        }
    }

    /// The same once more: nobody had answered.
    pub fn search_again(&mut self) {
        net::knock_search(crate::manners::SEARCH_AGAIN);
        self.search.asked.clear();
        self.run_search();
        self.search_rest();
    }

    fn run_search(&mut self) {
        self.search.since = None;
        let q = self.search.edit.text.trim().to_string();
        if q.is_empty() || q == self.search.asked {
            // (One letter more, and it's gone again: the rest still waits.)
            self.search.rest = (!q.is_empty() && !self.search.whole).then(Instant::now);
            return;
        }
        (self.search.whole, self.search.new, self.search.waits, self.search.have) = (false, false, 0, [false; 5]);
        let number = self.next_number();
        (self.search.number, self.search.busy, self.search.tiles_busy, self.search.asked) = (number, true, true, q.clone());
        self.search.silent = Default::default();
        self.search.rest = Some(Instant::now());
        let work = move || crate::pages::kept(&format!("search songs {}", q.to_lowercase()), SEARCHED, || ytm::search_songs(&q).map(|songs| Page { songs, ..Default::default() }));
        spawn(work, move |app, found| {
            if app.search.number == number {
                app.search.busy = false;
                app.search.silent[0] = unanswered("songs", found.as_ref().err());
                app.search.songs = found.unwrap_or_default().songs;
                if app.search.rest.is_none() {
                    app.search_found();
                }
            }
        });
    }

    /// The typing rests: now the others as well, and a closer look at the songs. (That's most of the questions of a search. They
    /// used to be asked with every short pause between two letters.)
    fn search_rest(&mut self) {
        (self.search.rest, self.search.whole) = (None, true);
        if self.search.asked.is_empty() {
            return;
        }
        if !self.search.busy {
            self.search_found();
        }
        self.search_tab();
    }

    /// Asks for what the open tab shows, if it isn't here yet: a bit of everything for "All", and more of it for a single kind.
    pub fn search_tab(&mut self) {
        let tab = (self.search.filter as usize).min(4);
        if !self.search.whole || std::mem::replace(&mut self.search.have[tab], true) {
            return;
        }
        if tab == 1 {
            // (Songs are here already. What was found for other words isn't shown later.)
            if !self.search.new && self.search.waits == 0 {
                self.search.tiles.clear();
                self.search.tiles_busy = false;
            }
            return;
        }
        let (number, q) = (self.search.number, self.search.asked.to_lowercase());
        let (what, ask): (&str, fn(&str) -> net::Result<Vec<Tile>>) = [("all", ytm::search_all as _), ("songs", ytm::search_all as _), ("artists", ytm::search_artists as _), ("albums", ytm::search_albums as _), ("playlists", ytm::search_playlists as _)][tab];
        self.search.waits += 1;
        self.search.tiles_busy = true;
        let work = move || crate::pages::kept(&format!("search {what} {q}"), SEARCHED, || ask(&q).map(|items| Page { sections: if items.is_empty() { vec![] } else { vec![Section { items, ..Default::default() }] }, ..Default::default() }));
        spawn(work, move |app, found| {
            let s = &mut app.search;
            if s.number != number {
                return;
            }
            s.waits -= 1;
            s.tiles_busy = s.waits > 0;
            if !std::mem::replace(&mut s.new, true) {
                s.tiles.clear();
            }
            let silent = unanswered(what, found.as_ref().err());
            let found: Vec<Tile> = found.unwrap_or_default().sections.into_iter().flat_map(|s| s.items).collect();
            for (n, kind) in [TileKind::Artist, TileKind::Album, TileKind::Playlist].into_iter().enumerate() {
                // (All there is of a kind doesn't give way to a few of it.)
                if tab == n + 2 || tab == 0 && !s.have[n + 2] {
                    s.silent[n + 1] = silent;
                    if silent.is_none() {
                        s.tiles.retain(|t| t.kind != kind);
                        s.tiles.extend(found.iter().filter(|t| t.kind == kind).cloned());
                    }
                }
            }
            s.tiles.sort_by_key(|t| match t.kind { TileKind::Artist => 0, TileKind::Album => 1, _ => 2 });
        });
    }

    /// The songs of a search are here to stay.
    fn search_found(&mut self) {
        // (The first ones come first: the last one asked for is.)
        self.search.songs.iter().take(12).rev().for_each(|s| crate::ai::look(s, true));
        // (The first one is what most people play.)
        if let Some(s) = self.search.songs.first() {
            YT.warm(s.clone(), false);
        }
    }

    /// Something was picked: remembered under the empty box.
    pub fn remember_search(&mut self) {
        let q = self.search.edit.text.trim().to_string();
        if !q.is_empty() {
            self.set.recent_searches.retain(|r| *r != q);
            self.set.recent_searches.insert(0, q);
            self.set.recent_searches.truncate(8);
            self.save_settings();
        }
    }

    // ---------------------------------------------------------------- the queue

    /// Starts a list of songs; None lets shuffle pick the first.
    pub fn play_list(&mut self, songs: Vec<Song>, from: Option<usize>, picked: bool) {
        if self.far_start(&songs, from, None, picked) {
            return;
        }
        let (songs, from) = self.without_ai(songs, from);
        if songs.is_empty() {
            return;
        }
        self.context = songs;
        self.up_next.clear();
        self.picks.clear();
        self.picked_from = if picked { 1 } else { usize::MAX };
        self.exhausted = false;
        let from = match from {
            Some(i) => i.min(self.context.len() - 1),
            None if self.shuffle => self.fresh((0..self.context.len()).collect())[0],
            None => 0,
        };
        self.build_order(from);
        self.start(self.context[from].clone(), 0.0, false);
        if self.smart && self.shuffle && !picked {
            self.mix_in();
        }
    }

    /// A song in a list was double-clicked: what that does is up to Settings.
    pub fn double_click(&mut self, songs: Vec<Song>, at: usize) {
        let Some(s) = songs.get(at).cloned() else { return };
        if self.stays_silent(&s) {
            return;
        }
        match self.set.double_click.as_str() {
            "only" => self.play_list(vec![s], Some(0), true),
            "next" => self.queue(vec![s], true),
            "queue" => self.queue(vec![s], false),
            _ => self.play_list(songs, Some(at), false),
        }
    }

    /// One song, with what comes next as it was.
    pub fn play_list_one(&mut self, s: Song) {
        if self.far_start(std::slice::from_ref(&s), Some(0), None, true) {
            return;
        }
        if self.stays_silent(&s) {
            return;
        }
        self.start(s, 0.0, false);
    }

    pub fn play_all(&mut self, songs: Vec<Song>, shuffled: bool) {
        if self.far_start(&songs, if shuffled { None } else { Some(0) }, Some(shuffled), false) {
            return;
        }
        if shuffled && !self.shuffle {
            self.shuffle = true;
        }
        self.play_list(songs, if self.shuffle { None } else { Some(0) }, false);
    }

    /// Whether nothing comes after the playing song, so songs like it are wanted.
    fn ends_here(&self) -> bool {
        self.set.taste.keep_playing && !self.exhausted && self.repeat == Repeat::Off && self.coming_count() == 0 && !self.cut_off()
    }

    /// For pictures: nothing comes after the playing song, and what's like it is still being looked for.
    pub fn pretend_alone(&mut self) {
        let Some(s) = self.current.clone() else { return };
        (self.context, self.order, self.order_pos, self.finding) = (vec![s], vec![0], 0, Some((self.play_number, true)));
        self.up_next.clear();
    }

    /// Whether what comes next was found for you, rather than in a list you played.
    pub fn comes_picked(&self) -> bool {
        self.up_next.is_empty() && self.order.get((self.order_pos + 1) as usize).is_some_and(|i| *i >= self.picked_from)
    }

    fn build_order(&mut self, current: usize) {
        self.order = (0..self.context.len()).collect();
        if !self.shuffle {
            self.order_pos = current as i64;
            return;
        }
        let rest = self.order.iter().copied().filter(|i| *i != current).collect();
        self.order = self.fresh(rest);
        self.order.insert(0, current);
        self.order_pos = 0;
    }

    /// Shuffle that remembers: every song gets a random draw plus a head start for how long ago it was last heard,
    /// so a big playlist doesn't keep repeating the same ones.
    fn fresh(&self, which: Vec<usize>) -> Vec<usize> {
        let mut heard: HashMap<String, usize> = HashMap::new();
        if self.set.taste.fresh_shuffle {
            for (n, k) in self.history.iter().map(|s| s.key()).chain(self.listening.iter().filter(|l| l.seconds >= 10.0).map(|l| l.key.clone())).enumerate() {
                heard.entry(k).or_insert(n);
            }
        }
        let span = heard.values().max().map_or(1.0, |m| *m as f64 + 1.0);
        let mut draws: Vec<(f64, usize)> = which.into_iter().map(|i| {
            let age = heard.get(&self.context[i].key()).map_or(1.0, |n| *n as f64 / span);
            (age + (dice() % 10_000) as f64 / 10_000.0 * 0.6, i)
        }).collect();
        draws.sort_by(|a, b| b.0.total_cmp(&a.0));
        draws.into_iter().map(|d| d.1).collect()
    }

    /// What's coming: first what you queued, then the list. (song, where it's from, its place there)
    pub fn coming(&self, max: usize) -> Vec<(Song, bool, usize)> {
        if self.is_far() { self.far_coming(max) } else { self.coming_here(max) }
    }

    pub fn coming_here(&self, max: usize) -> Vec<(Song, bool, usize)> {
        let queued = self.up_next.iter().enumerate().map(|(i, s)| (s.clone(), true, i));
        let list = self.order.iter().enumerate().skip((self.order_pos + 1) as usize).map(|(p, i)| (self.context[*i].clone(), false, p));
        queued.chain(list).take(max).collect()
    }

    pub fn coming_count(&self) -> usize {
        self.up_next.len() + self.order.len().saturating_sub((self.order_pos + 1) as usize)
    }

    pub fn is_pick(&self, s: &Song) -> bool {
        !self.is_far() && !self.picks.is_empty() && self.picks.contains(&s.key())
    }

    fn peek(&self) -> Option<Song> {
        if let Some(s) = self.up_next.first() {
            return Some(s.clone());
        }
        let next = self.order.get((self.order_pos + 1) as usize).or(if self.repeat == Repeat::All { self.order.first() } else { None })?;
        Some(self.context[*next].clone())
    }

    pub fn queue(&mut self, songs: Vec<Song>, next: bool) {
        if self.far_queue(&songs, next) {
            return self.fly.off(songs.iter().map(|s| links::cover(s)));
        }
        let songs = self.without_ai(songs, None).0;
        if songs.is_empty() {
            return;
        }
        let what = if songs.len() == 1 { format!("“{}”", songs[0].title) } else { tf("{0} songs", &[&songs.len()]) };
        let text = if next { tf("{0} plays next", &[&what]) } else { tf("Queued {0}", &[&what]) };
        self.fly.off(songs.iter().map(|s| links::cover(s)));
        if next { self.up_next.splice(0..0, songs); } else { self.up_next.extend(songs) }
        self.done(&text);
        if self.current.is_none() { self.skip(true) } else { self.queue_changed() }
    }

    fn queue_changed(&mut self) {
        // What Yield picked and plays soon is looked up, so that it can still leave.
        let soon: Vec<usize> = self.order.iter().skip((self.order_pos + 1).max(0) as usize).take(4).copied().collect();
        self.up_next.iter().take(4).chain(soon.into_iter().filter_map(|i| self.context.get(i))).for_each(|s| crate::ai::look(s, false));
        self.dirty_session.get_or_insert(Instant::now());
        self.prepare_next();
    }

    pub fn play_coming(&mut self, queued: bool, at: usize) {
        if self.far_do("go", serde_json::json!({ "queued": queued, "at": at }), |_| {}) {
            return;
        }
        let s = if queued {
            if at >= self.up_next.len() {
                return;
            }
            self.up_next.remove(at)
        } else {
            let Some(i) = self.order.get(at) else { return };
            self.order_pos = at as i64;
            self.context[*i].clone()
        };
        self.start(s, 0.0, false);
    }

    pub fn take_out(&mut self, queued: bool, at: usize) {
        if self.far_do("take", serde_json::json!({ "queued": queued, "at": at }), |f| f.take_out(queued, at)) {
            return;
        }
        if queued {
            if at >= self.up_next.len() {
                return;
            }
            let s = self.up_next.remove(at);
            self.queue_changed();
            return self.offer(&tf("“{0}” is out of the queue. Undo?", &[&s.title]), move |app| {
                app.up_next.insert(at.min(app.up_next.len()), s);
                app.queue_changed();
            });
        }
        if at as i64 <= self.order_pos || at >= self.order.len() {
            return;
        }
        let i = self.order.remove(at);
        let (title, of) = (self.context[i].title.clone(), self.context.len());
        self.queue_changed();
        self.offer(&tf("“{0}” is out of the queue. Undo?", &[&title]), move |app| {
            if app.context.len() == of && i < of {
                let at = at.clamp((app.order_pos + 1) as usize, app.order.len());
                app.order.insert(at, i);
                app.queue_changed();
            }
        });
    }

    /// Moves a row of what's coming. Everything up to the last song you queued becomes your queue; the list's songs
    /// after that stay the list's, in their new order.
    pub fn move_coming(&mut self, from: usize, to: usize) {
        if self.far_do("move", serde_json::json!({ "from": from, "to": to }), |f| f.shift(from, to)) {
            return;
        }
        let mut shown = self.coming_here(usize::MAX);
        if from >= shown.len() || to >= shown.len() || from == to {
            return;
        }
        let m = shown.remove(from);
        shown.insert(to, m);
        let last = shown.iter().rposition(|x| x.1).map_or(0, |i| i + 1);
        let order: Vec<usize> = shown[last..].iter().map(|x| self.order[x.2]).collect();
        self.order.truncate((self.order_pos + 1) as usize);
        self.order.extend(order);
        self.up_next = shown[..last].iter().map(|x| x.0.clone()).collect();
        self.queue_changed();
    }

    /// Songs turned down leave the queue too, if they were picked and not chosen by you. What's made with AI and hidden
    /// leaves it in any case: it doesn't play.
    pub fn drop_from_queue(&mut self, r: &taste::Rules) {
        use crate::ai::hides;
        let (was, now) = (std::mem::take(&mut self.order), self.order_pos);
        let n = was.len() + self.up_next.len();
        self.up_next.retain(|s| !hides(s));
        for (p, i) in was.into_iter().enumerate() {
            let (p, s) = (p as i64, &self.context[i]);
            let stays = p == now || !hides(s) && (p < now || i < self.picked_from && !self.is_pick(s) || !r.song(s) && !(self.set.taste.use_skips && crate::habits::now().out(s)));
            if stays {
                self.order.push(i);
            } else if p < now {
                self.order_pos -= 1;
            }
        }
        let fewer = self.order.len() + self.up_next.len() != n;
        if fewer {
            self.queue_changed();
        }
    }

    pub fn clear_queue(&mut self) {
        if self.far_do("clear", serde_json::Value::Null, |f| f.clear()) {
            return;
        }
        let (next, order) = (std::mem::take(&mut self.up_next), self.order.split_off((self.order_pos + 1) as usize));
        let of = self.context.len();
        self.queue_changed();
        self.offer(t("The queue is empty. Undo?"), move |app| {
            app.up_next = next;
            if app.context.len() == of {
                app.order.extend(order);
            }
            app.queue_changed();
        });
    }

    /// Off, shuffle, smart shuffle (songs like the list's mixed in), off again.
    pub fn toggle_shuffle(&mut self) {
        if self.far_do("shuffle", serde_json::Value::Null, |f| f.turn_shuffle()) {
            return;
        }
        if self.shuffle && !self.smart && self.set.taste.smart_shuffle {
            self.smart = true;
            self.done(t("Smart shuffle: songs like these are mixed in"));
            return self.mix_in();
        }
        let playing = self.order.get(self.order_pos.max(0) as usize).map(|i| self.context[*i].key());
        if std::mem::take(&mut self.smart) && !self.picks.is_empty() {
            let picks = std::mem::take(&mut self.picks);
            self.context.retain(|s| !picks.contains(&s.key()) || Some(s.key()) == playing);
        }
        self.shuffle = !self.shuffle;
        if !self.context.is_empty() {
            let at = self.context.iter().position(|s| Some(s.key()) == playing).unwrap_or(0);
            self.build_order(at);
        }
        self.queue_changed();
        self.actions.push(WindowAction::State);
    }

    /// On or off, for Windows' media controls, which know nothing of smart shuffle.
    pub fn set_shuffle(&mut self, on: bool) {
        if on != self.shuffle {
            self.smart = !on; // (so that turning it off doesn't stop at smart shuffle)
            self.toggle_shuffle();
        }
    }

    /// One in four songs to come is one like the list's own.
    fn mix_in(&mut self) {
        let mut seeds: Vec<Song> = self.context.iter().filter(|s| s.local_path.is_none()).cloned().collect();
        shuffle(&mut seeds);
        seeds.truncate(4);
        let (first, size) = (self.context.first().map(|s| s.key()), self.context.len());
        let known: HashSet<String> = self.context.iter().map(|s| squash(&clean_title(&s.title))).collect();
        let rules = self.set.taste.clone();
        let work = move || {
            let mut out: Vec<Song> = seeds.iter().filter_map(|s| ytm::radio(YT.video_id(s).ok().as_deref(), None, 40).ok()).flatten().filter(|s| !known.contains(&squash(&clean_title(&s.title)))).collect();
            let mut seen = HashSet::new();
            out.retain(|s| seen.insert(s.key()) && rules.allows(s));
            shuffle(&mut out);
            out
        };
        spawn(work, move |app, found| {
            if !app.smart || app.context.len() != size || app.context.first().map(|s| s.key()) != first || found.is_empty() {
                return;
            }
            let ahead = app.order.split_off((app.order_pos + 1) as usize);
            let mut found = found.into_iter();
            let every = app.set.taste.smart_every.clamp(2, 4);
            for (n, i) in ahead.into_iter().enumerate() {
                if n % every == every - 1 {
                    if let Some(s) = found.next() {
                        app.picks.insert(s.key());
                        app.context.push(s);
                        app.order.push(app.context.len() - 1);
                    }
                }
                app.order.push(i);
            }
            app.queue_changed();
        });
    }

    pub fn cycle_repeat(&mut self) {
        if self.far_do("repeat", serde_json::Value::Null, |f| f.turn_repeat()) {
            return;
        }
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.queue_changed();
        self.actions.push(WindowAction::State);
    }

    // ---------------------------------------------------------------- playing

    pub fn playing(&self) -> bool {
        if self.is_far() { self.far_playing() } else { self.playing_here() }
    }

    pub fn playing_here(&self) -> bool {
        self.staged.map_or(self.bare || self.player.playing(), |s| s.1) // (a picture for the website shows it playing)
    }

    /// Draws something with lyrics that were made up, `at` seconds into them, and with this song if it needs one. What's
    /// really on doesn't notice.
    pub fn on_stage<T>(&mut self, song: Option<Song>, lyrics: &mut Vec<lyrics::Lyrics>, (at, on): (f64, bool), f: impl FnOnce(&mut App) -> T) -> T {
        use std::mem::replace;
        let current = song.map(|s| replace(&mut self.current, Some(s)));
        let was = (replace(&mut self.lyrics_pick, 0), replace(&mut self.lyrics_number, u64::MAX), replace(&mut self.lyrics_busy, false), self.lyrics_scrolled.take(), self.length);
        std::mem::swap(&mut self.lyrics, lyrics);
        if current.is_some() || self.length <= 0.0 {
            self.length = 214.0;
        }
        self.staged = Some((at, on));
        let out = f(self);
        self.staged = None;
        std::mem::swap(&mut self.lyrics, lyrics);
        (self.lyrics_pick, self.lyrics_number, self.lyrics_busy, self.lyrics_scrolled, self.length) = was;
        if let Some(c) = current {
            self.current = c;
        }
        out
    }

    /// The music itself, not a picture of it.
    pub fn player_on(&self) -> bool {
        self.player.playing()
    }

    pub fn position(&self) -> f64 {
        if self.is_far() { self.far_position() } else { self.position_here() }
    }

    pub fn position_here(&self) -> f64 {
        if let Some(s) = self.staged {
            return s.0;
        }
        if self.player.loaded() { self.player.position() } else { self.resume_at }
    }

    fn start(&mut self, s: Song, from: f64, paused: bool) {
        self.record_listen();
        self.drag_queue = None; // (the list moves on under it)
        let blend = self.blending.take();
        let from = if blend.is_some() && from == 0.0 { self.starts_at(&s) } else { from };
        let number = match blend {
            Some(secs) => self.take_turns(secs),
            None => {
                self.hush();
                self.player.stop()
            }
        };
        let before = self.before.clone().filter(|_| blend.is_some());
        self.play_number = number;
        (self.finding, self.wanted, self.again_at) = (None, false, None);
        self.came = std::mem::take(&mut self.by_itself);
        YT.knock(&s, !self.came);
        if let Some(c) = self.current.take().filter(|c| !Arc::ptr_eq(c, &s)) {
            self.history.retain(|h| h.key() != c.key());
            self.history.insert(0, c);
            self.history.truncate(50);
            self.picked_up = false;
        }
        self.current = Some(s.clone());
        self.want_this_cover(&s);
        self.know_shape();
        self.song_sound();
        self.hold = paused;
        (self.resolving, self.resume_at, self.length) = (true, from, s.duration);
        self.actions.push(WindowAction::Song);
        self.dirty_session.get_or_insert(Instant::now());
        if self.ends_here() {
            self.finding = Some((number, false));
        }
        if !self.is_far() && (s.duration > 0.0 || self.lyrics_for.as_ref().is_none_or(|l| l.0 != s.key())) {
            self.load_lyrics(s.duration);
        }
        let player = self.player.clone();
        let since = Instant::now();
        let work = move || {
            let source = YT.audio(&s)?;
            // (A lossless file is left as it is.)
            let whole = local::lossless(&s).is_some();
            let lufs = if whole { None } else { YT.video_id(&s).ok().and_then(|v| YT.loudness_of(&v)) };
            // (Took too long to get here, and the song before is over: then it just starts.)
            if before.as_ref().is_some_and(|b| !b.playing()) {
                player.fade_in(None);
            }
            let length = player.play(number, &source, from, lufs, paused).map_err(Error::Other)?;
            if let (Some(b), Some(secs)) = (before, blend) {
                b.fade_out(secs);
            }
            if let Some(v) = YT.known(&s).filter(|_| s.local_path.is_none() && !whole) {
                place::remember(&v, &s);
            }
            Ok(length)
        };
        spawn(work, move |app, result: net::Result<f64>| {
            if app.play_number != number {
                return; // skipped in the meantime
            }
            app.resolving = false;
            match result {
                Ok(length) => {
                    if since.elapsed() > Duration::from_secs(3) {
                        store::log(&format!("play: took {:?} to start", since.elapsed()));
                    }
                    (app.failures, app.tried, app.waited) = (0, Default::default(), 0);
                    app.only_here &= YT.rests().is_some() || net::search_rests().is_some();
                    // (A file that doesn't say how long it is: what the song's list says, then.)
                    let length = if length > 1.0 { length } else { app.current.as_ref().map_or(0.0, |s| s.duration) };
                    app.length = length;
                    if app.player.playing() == app.hold {
                        app.player.set_playing(!app.hold);
                    }
                    app.listening_to = app.current.clone();
                    if app.lyrics_for.as_ref().is_none_or(|l| (l.1 - length).abs() > 1.0) {
                        app.load_lyrics(length);
                    }
                    app.actions.push(WindowAction::State);
                    app.plan_blend();
                    app.learn_shapes();
                    app.prepare_next();
                    app.find_more();
                    crate::memory::tidy();
                }
                Err(e) => {
                    app.finding = None;
                    app.broken(e);
                }
            }
        });
    }

    /// The next song is looked up now, and downloaded a moment later.
    fn prepare_next(&mut self) {
        let next = self.peek();
        let ids = [self.current.clone(), next.clone()].into_iter().flatten();
        let number = self.play_number;
        let Some(n) = next.filter(|_| self.player.loaded()) else { return };
        YT.warm(n.clone(), true);
        let keep: Vec<Song> = ids.collect();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            post(move |app| {
                if app.play_number == number && app.peek().is_some_and(|p| p.key() == n.key()) {
                    std::thread::spawn(move || {
                        let here = YT.audio(&n).is_ok();
                        YT.now_playing(keep.iter().filter_map(|s| YT.video_id(s).ok()).collect());
                        if here {
                            post(move |app| {
                                if app.play_number == number {
                                    app.learn_shape(&n, &keep);
                                }
                            });
                        }
                    });
                }
            });
        });
    }

    fn broken(&mut self, e: Error) {
        let Some(s) = self.current.clone() else { return };
        if matches!(e, Error::Down(_)) && net::is_offline() {
            return self.play_here_instead(s);
        }
        if matches!(e, Error::Down(_)) {
            // Every other song from the internet would fail the same way. This one is tried a few times, then it's on to
            // what's on this PC.
            const TRIES: u32 = 3;
            let key = s.key();
            let n = if self.tried.0 == key { self.tried.1 + 1 } else { 1 };
            self.tried = (key, n);
            net::doubt();
            if n > TRIES {
                self.tried = Default::default();
                return self.go_on_here();
            }
            let number = self.play_number;
            let notice = self.working(&tf("No internet, trying again ({0} of {1})", &[&n, &TRIES]));
            return spawn(move || std::thread::sleep(Duration::from_millis(1200 * n as u64)), move |app, _| {
                app.drop_notice(notice);
                if app.play_number == number {
                    let (at, hold) = (app.resume_at, app.hold);
                    app.start(s, at, hold);
                }
            });
        }
        if let (Error::Refused(_), Some(rest)) = (&e, YT.rests().or_else(net::search_rests)) {
            return self.wait_for_youtube(rest, &e);
        }
        self.failures += 1;
        if matches!(e, Error::Refused(_)) && self.failures >= 2 {
            // The next ones would be refused too. It stays here, for another try later.
            self.failures = 0;
            self.actions.push(WindowAction::State);
            return self.fail_by(&tf("Couldn't fetch “{0}”", &[&s.title]), &e);
        }
        if self.failures >= 5 {
            self.failures = 0;
            self.actions.push(WindowAction::State);
            return self.fail_by(t("5 songs in a row couldn't be fetched, so playback stopped"), &e);
        }
        self.fail_by(&tf("Couldn't fetch “{0}”", &[&s.title]), &e);
        let number = self.play_number;
        spawn(|| std::thread::sleep(Duration::from_millis(800)), move |app, _| {
            if app.play_number == number {
                app.skip(false);
            }
        });
    }

    /// Songs are refused, whichever it is. Trying them all only makes it worse, so this one stays and is tried again by
    /// itself. Until then there may be something to listen to on this PC.
    fn wait_for_youtube(&mut self, rest: Duration, e: &Error) {
        self.failures = 0;
        // Only searches are refused: a list goes on by itself with the songs that were looked up before.
        let searches = YT.rests().is_none();
        if self.only_here || searches && self.came && !self.hold {
            if let Some(s) = self.next_that(Self::still_plays) {
                if !self.only_here && self.told_known.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                    self.told_known = Some(Instant::now());
                    self.tell(t("YouTube takes no searches right now, so it goes on with songs Yield knows already"));
                }
                self.by_itself = true;
                return self.start(s, 0.0, false);
            }
        }
        self.waited += 1;
        self.actions.push(WindowAction::State);
        if self.waited > 12 {
            self.waited = 0;
            return self.fail_by(t("YouTube still refuses"), e);
        }
        self.again_at = Some((Instant::now() + rest + Duration::from_secs(1), self.play_number));
        store::log(&format!("play: waits {} s for YouTube: {e}", rest.as_secs()));
        let minutes = rest.as_secs().div_ceil(60).max(1);
        let words = if minutes == 1 { t("YouTube is turning this connection away. Trying again in a minute").to_string() } else { tf("YouTube is turning this connection away. Trying again in {0} minutes", &[&minutes]) };
        let more = self.up_next.iter().any(|s| self.still_plays(s)) || self.context.iter().any(|s| self.still_plays(s));
        if more {
            self.offer(&words, |a| {
                a.only_here = true;
                if let Some(s) = a.next_that(Self::still_plays) {
                    a.by_itself = true;
                    a.start(s, 0.0, false);
                }
            });
            if let Some(n) = &mut self.notice {
                n.tip = if searches { "Click to go on with songs Yield knows already" } else { "Click to play what's on this PC" };
            }
        } else {
            self.notice(&words, Tone::Bad, Some(reading(&words, 6.5)), None);
        }
    }

    pub fn on_audio(&mut self, e: Event) {
        match e {
            Event::Ended(n) if n == self.play_number => {
                self.listened_whole();
                match self.current.clone() {
                    Some(s) if self.repeat == Repeat::One => self.start(s, 0.0, false),
                    _ => self.skip(false),
                }
            }
            Event::Failed(n, why) if n == self.play_number => {
                // It broke off in the middle: fetched again and continued from there, once.
                let at = self.player.position();
                match self.current.clone() {
                    Some(s) if !std::mem::replace(&mut self.picked_up, true) => {
                        store::log(&format!("play: broke off at {}: {why}", clock(at)));
                        self.start(s, at, false);
                    }
                    _ => self.broken(Error::Other(why)),
                }
            }
            Event::Near(n) if n == self.play_number => self.near_the_end(),
            Event::Output(id) => self.plays_on(id),
            Event::Unplugged => {
                self.hush();
                self.tell(t("Paused: your headphones are gone"));
                self.actions.push(WindowAction::State);
            }
            Event::Back => {
                self.tell(t("Your headphones are back"));
                self.actions.push(WindowAction::State);
            }
            Event::NoOutput => {
                self.fail(t("No speakers or headphones to play on"), "");
                self.actions.push(WindowAction::State);
            }
            _ => {}
        }
    }

    pub fn skip(&mut self, by_hand: bool) {
        if by_hand && self.far_do("next", serde_json::Value::Null, |_| {}) {
            return;
        }
        if self.stranded && self.no_network {
            return self.go_on_here(); // (the others were tried already)
        }
        if !self.up_next.is_empty() {
            let s = self.up_next.remove(0);
            self.by_itself = true;
            return self.start(s, 0.0, false);
        }
        if self.order.is_empty() {
            return;
        }
        if ((self.order_pos + 1) as usize) < self.order.len() {
            self.order_pos += 1;
        } else if self.repeat == Repeat::All {
            self.order_pos = 0;
        } else if self.set.taste.keep_playing && !self.exhausted {
            return self.carry_on();
        } else if by_hand {
            self.order_pos = 0;
        } else {
            self.hush();
            self.player.stop();
            self.resume_at = 0.0;
            self.actions.push(WindowAction::State);
            return;
        }
        let s = self.context[self.order[self.order_pos as usize]].clone();
        if self.stays_silent(&s) {
            return self.stop_here(); // (only the one that just played was left)
        }
        self.by_itself = true;
        self.start(s, 0.0, false);
    }

    /// Whether something comes after the playing song.
    pub fn has_next(&self) -> bool {
        self.peek().is_some_and(|s| !crate::ai::hides(&s))
    }

    pub fn stop_here(&mut self) {
        self.hush();
        self.play_number = self.player.stop();
        (self.resolving, self.hold, self.resume_at) = (false, false, 0.0);
        self.actions.push(WindowAction::State);
    }

    /// The list is over: on with songs like the last one, once they're there.
    fn carry_on(&mut self) {
        self.wanted = true;
        self.finding.get_or_insert((self.play_number, false));
        self.find_more();
    }

    /// Finds songs like the playing one, for after it.
    fn find_more(&mut self) {
        let Some((number, false)) = self.finding else { return };
        let Some(s) = self.current.clone() else { return };
        self.finding = Some((number, true));
        let known: HashSet<String> = self.context.iter().chain(&self.history).chain([&s]).map(|s| squash(&clean_title(&s.title))).collect();
        let rules = self.set.taste.clone();
        let work = move || {
            let found = ytm::radio(Some(&YT.video_id(&s)?), None, 60)?;
            Ok::<_, Error>(found.into_iter().skip(1).filter(|s| rules.allows(s) && !known.contains(&squash(&clean_title(&s.title)))).collect::<Vec<_>>())
        };
        spawn(work, move |app, found| {
            if app.play_number != number {
                return;
            }
            app.finding = None;
            let found = found.unwrap_or_default();
            app.exhausted = found.is_empty();
            app.picked_from = app.picked_from.min(app.context.len());
            for s in found {
                app.context.push(s);
                app.order.push(app.context.len() - 1);
            }
            app.dirty_session.get_or_insert(Instant::now());
            if std::mem::take(&mut app.wanted) {
                app.skip(false);
            } else {
                app.prepare_next();
            }
        });
    }

    pub fn previous(&mut self) {
        if self.far_do("previous", serde_json::Value::Null, |_| {}) {
            return;
        }
        if self.position() > 3.0 || self.order.is_empty() {
            return self.seek(0.0);
        }
        self.order_pos = if self.order_pos > 0 { self.order_pos - 1 } else { self.order.len() as i64 - 1 };
        let s = self.context[self.order[self.order_pos as usize]].clone();
        self.start(s, 0.0, false);
    }

    pub fn toggle_play(&mut self) {
        if self.far_do("toggle", serde_json::Value::Null, |f| f.turn()) {
            return;
        }
        if self.sample.id.is_some() {
            self.sample.resume = false; // it's the music's turn again
            self.stop_sample();
        }
        if self.resolving {
            self.hold = !self.hold;
            return self.actions.push(WindowAction::State);
        }
        if !self.player.loaded() {
            if let Some(s) = self.current.clone() {
                if crate::ai::hides(&s) {
                    return self.pass_over();
                }
                let at = self.resume_at;
                self.start(s, at, false);
            }
            return;
        }
        self.hush();
        self.player.set_playing(!self.player.playing());
        self.dirty_session.get_or_insert(Instant::now());
        self.actions.push(WindowAction::State);
    }

    pub fn seek(&mut self, to: f64) {
        if self.far_do("seek", serde_json::json!({ "at": to.max(0.0) }), |f| f.go(to)) {
            self.lyrics_scrolled = None;
            return;
        }
        if !self.player.loaded() {
            self.resume_at = to.max(0.0);
        }
        self.player.seek(to);
        self.lyrics_scrolled = None;
        self.actions.push(WindowAction::State);
        self.dirty_session.get_or_insert(Instant::now());
    }

    pub fn set_volume(&mut self, v: f64) {
        if self.is_far() {
            return self.far_loud(v.clamp(0.0, 1.0));
        }
        self.set.volume = v.clamp(0.0, 1.0);
        self.player.set_volume(self.set.volume);
        if let Some(b) = &self.before {
            b.set_volume(self.set.volume);
        }
        self.save_settings();
    }

    pub fn mute(&mut self) {
        if self.now_volume() > 0.001 {
            self.loud = self.now_volume();
            self.set_volume(0.0);
        } else {
            self.set_volume(self.loud.max(0.05));
        }
    }

    pub fn own_sound(&self) -> bool {
        self.usual.is_some()
    }

    /// The playing song gets a sound of its own, or goes back to the one for every song.
    pub fn set_own_sound(&mut self, on: bool) {
        if on {
            self.usual = Some(self.set.sound());
        } else if let Some(u) = self.usual.take() {
            self.set.take_sound(u);
            self.pref(|p| p.sound = None);
        }
        self.apply_sound();
    }

    /// The equalizer and everything else that's usual, next to a song with a sound of its own or not.
    pub fn take_usual_sound(&mut self, of: &Settings) {
        match &mut self.usual {
            Some(u) => *u = of.sound(),
            None => self.set.take_sound(of.sound()),
        }
    }

    /// Another song: its own sound, if it has one, takes over.
    fn song_sound(&mut self) {
        if let Some(u) = self.usual.take() {
            self.set.take_sound(u);
        }
        let own = self.current.as_ref().and_then(|s| self.prefs.get(&s.key())).and_then(|p| p.sound.clone());
        if let Some(o) = own {
            self.usual = Some(self.set.sound());
            self.set.take_sound(o);
        }
        self.player.set_fx(self.set.fx());
    }

    pub fn apply_sound(&mut self) {
        if self.usual.is_some() {
            let s = self.set.sound();
            self.pref(|p| p.sound = Some(s));
        }
        self.sound_to_player();
        self.keep_for_device();
        local::want_lossless(self.set.lossless);
        YT.set_quality(match self.set.audio_quality.as_str() {
            "saver" => Quality::Saver,
            "high" => Quality::High,
            _ => Quality::Normal,
        });
        self.save_settings();
    }

    pub fn radio(&mut self, s: &Song) {
        let (first, n) = (s.clone(), self.working(&tf("Starting a radio from “{0}”", &[&s.title])));
        let rules = self.set.taste.clone();
        let work = move || {
            let id = YT.video_id(&first)?;
            let mut all = ytm::radio(Some(&id), None, 100)?;
            all.retain(|s| s.youtube_id.as_ref() != Some(&id) && rules.allows(s));
            all.insert(0, first);
            Ok::<_, Error>(all)
        };
        spawn(work, move |app, found| {
            app.drop_notice(n);
            match found {
                Ok(all) => app.play_list(all, Some(0), true),
                Err(e) => app.fail_by(t("Couldn't start the radio"), &e),
            }
        });
    }

    pub fn artist_mix(&mut self) {
        let Some((video, list)) = self.open.page.radio.clone() else { return };
        spawn(move || ytm::radio(video.as_deref(), list.as_deref(), 100), |app, found| match found {
            Ok(all) => app.play_list(all, Some(0), true),
            Err(e) => app.fail_by(t("Couldn't start the radio"), &e),
        });
    }

    // ---------------------------------------------------------------- listening before picking

    /// Plays one of the songs to pick from, from where it's well under way; or stops it.
    pub fn try_song(&mut self, c: &Candidate) {
        if self.sample.id.as_deref() == Some(&c.id) {
            return self.stop_sample();
        }
        if self.player.playing() || self.resolving && !self.hold {
            self.toggle_play();
            self.sample.resume = true;
        }
        let tell = |e| post(move |app: &mut App| match e {
            Event::Ended(n) | Event::Failed(n, _) if n == app.sample.number => app.stop_sample(),
            Event::Unplugged | Event::NoOutput => app.stop_sample(),
            _ => {}
        });
        let player = self.sample.player.get_or_insert_with(|| Arc::new(Player::new(tell))).clone();
        player.set_volume(self.set.volume);
        player.set_device(self.set.output_device.clone());
        let number = player.stop();
        (self.sample.id, self.sample.busy, self.sample.number, self.sample.length) = (Some(c.id.clone()), true, number, c.duration);
        let song = Track { youtube_id: Some(c.id.clone()), title: c.title.clone(), artist: c.artists.clone(), duration: c.duration, ..Default::default() };
        let work = move || {
            let source = YT.audio(&song)?;
            let lufs = song.youtube_id.as_deref().and_then(|v| YT.loudness_of(v));
            player.play(number, &source, (song.duration * 0.25).min(45.0), lufs, false).map_err(Error::Other)
        };
        spawn(work, move |app, result: net::Result<f64>| {
            if app.sample.number != number || app.sample.id.is_none() {
                return;
            }
            app.sample.busy = false;
            match result {
                Ok(long) if long > 1.0 => app.sample.length = long,
                Ok(_) => {}
                Err(e) => {
                    app.stop_sample();
                    app.fail_by(t("Couldn't play that one"), &e);
                }
            }
        });
    }

    /// The music goes on, if it was on before.
    pub fn stop_sample(&mut self) {
        if self.sample.id.take().is_none() {
            return;
        }
        self.sample.busy = false;
        if let Some(p) = &self.sample.player {
            self.sample.number = p.stop();
        }
        if std::mem::take(&mut self.sample.resume) && !self.player.playing() {
            self.toggle_play();
        }
    }

    /// How far it is in the song (0..1).
    pub fn sample_at(&self) -> f32 {
        self.sample.player.as_ref().filter(|_| !self.sample.busy).map_or(0.0, |p| (p.position() / self.sample.length.max(1.0)).clamp(0.0, 1.0) as f32)
    }

    /// Other uploads for a song that plays the wrong one.
    pub fn find_others(&mut self, s: &Song) {
        self.wrong = Wrong { song: Some(s.clone()), busy: true, pick: YT.known(s), ..Default::default() };
        self.over(Overlay::Wrong);
        self.look_for_others(s);
    }

    /// Goes through the songs an import couldn't find, from this one on.
    pub fn fix_missing(&mut self, from: usize) {
        let mut list: Vec<Song> = self.missing.iter().map(|m| m.track.clone()).collect();
        if list.is_empty() {
            return;
        }
        list.rotate_left(from % self.missing.len());
        self.wrong = Wrong { list, ..Default::default() };
        self.over(Overlay::Wrong);
        self.show_missing(0);
    }

    fn show_missing(&mut self, at: usize) {
        let Some(s) = self.wrong.list.get(at).cloned() else { return };
        let w = &mut self.wrong;
        w.words.set("");
        (w.at, w.typed, w.number, w.silent) = (at, None, 0, None);
        w.choices = w.found.get(&s.key()).cloned().unwrap_or_default();
        w.busy = !w.found.contains_key(&s.key());
        // (The likeliest one is marked: most of the time that's it.)
        w.pick = YT.known(&s).filter(|k| w.choices.iter().any(|c| c.id == *k)).or(w.choices.first().map(|c| c.id.clone()));
        w.song = Some(s.clone());
        let next = w.list.get(at + 1).cloned();
        self.look_for_others(&s);
        if let Some(n) = next {
            self.look_for_others(&n);
        }
    }

    fn look_for_others(&mut self, s: &Song) {
        if !self.wrong.asked.insert(s.key()) {
            return;
        }
        let (s, key) = (s.clone(), s.key());
        spawn(move || YT.choices(&s), move |app, found| {
            let (silent, w) = (found.as_ref().err().map(Error::silent), &mut app.wrong);
            let found = found.unwrap_or_default();
            if silent.is_some() {
                w.asked.remove(&key); // (the next time it's looked at it's asked again)
            }
            // (Unless they're looking for something of their own by now.)
            if w.song.as_ref().is_some_and(|s| s.key() == key) && w.number == 0 {
                (w.busy, w.silent) = (false, silent);
                w.choices = found.clone();
                if !w.list.is_empty() && w.pick.is_none() {
                    w.pick = found.first().map(|c| c.id.clone());
                }
            }
            w.found.insert(key, found);
        });
    }

    /// The same with somebody's own words. Without any, it's what was found for the song again.
    pub fn search_others(&mut self) {
        self.wrong.typed = None;
        let Some(s) = self.wrong.song.clone() else { return };
        let words = self.wrong.words.text.trim().to_string();
        let number = if words.is_empty() { 0 } else { self.next_number() };
        let w = &mut self.wrong;
        (w.number, w.silent) = (number, None);
        if words.is_empty() {
            w.choices = w.found.get(&s.key()).cloned().unwrap_or_default();
            w.busy = !w.found.contains_key(&s.key());
            return;
        }
        w.busy = true;
        let what = Track { title: words, duration: s.duration, ..Default::default() };
        spawn(move || YT.choices(&what), move |app, found| {
            let w = &mut app.wrong;
            if w.number == number {
                (w.busy, w.silent) = (false, found.as_ref().err().map(Error::silent));
                w.choices = found.unwrap_or_default();
                w.pick = w.choices.first().map(|c| c.id.clone());
            }
        });
    }

    /// On to the next song that couldn't be found, or back to the last one. After the last there are no more.
    pub fn next_missing(&mut self, way: Way) {
        self.stop_sample();
        if let (Way::Take, Some(s), Some(v)) = (way, self.wrong.song.clone(), self.wrong.pick.clone()) {
            YT.choose(&s.key(), &v);
            self.found_after_all(&s);
            self.wrong.fixed += 1;
        }
        let at = self.wrong.at;
        if way == Way::Back {
            return self.show_missing(at.saturating_sub(1));
        }
        if at + 1 < self.wrong.list.len() {
            return self.show_missing(at + 1);
        }
        let n = self.wrong.fixed;
        self.leave();
        match n {
            0 => {}
            1 => self.done(t("1 song plays now")),
            _ => self.done(&tf("{0} songs play now", &[&n])),
        }
    }

    fn found_after_all(&mut self, s: &Song) {
        let key = s.key();
        let many = self.missing.len();
        self.missing.retain(|m| m.track.key() != key);
        if self.missing.len() != many {
            store::save("missing-songs.json", &self.missing);
        }
    }

    pub fn choose_other(&mut self, video: &str) {
        self.stop_sample();
        let Some(s) = self.wrong.song.take() else { return };
        YT.choose(&s.key(), video);
        self.found_after_all(&s);
        self.leave();
        self.done(&tf("“{0}” plays that one from now on", &[&s.title]));
        if self.current.as_ref().is_some_and(|c| c.key() == s.key()) {
            self.start(s, 0.0, false);
        }
    }

    /// Opens one of the windows for songs that may be wrong. Over the settings, it goes back there afterwards.
    pub fn over(&mut self, what: Overlay) {
        self.back_to_settings = self.overlay == Overlay::Settings || self.back_to_settings && self.asks_about_songs();
        self.overlay = what;
    }

    fn asks_about_songs(&self) -> bool {
        matches!(self.overlay, Overlay::Wrong | Overlay::Review)
    }

    /// Closes what's open.
    pub fn leave(&mut self) {
        let back = std::mem::take(&mut self.back_to_settings) && self.asks_about_songs();
        self.overlay = if back { Overlay::Settings } else { Overlay::None };
    }

    // ---------------------------------------------------------------- what was listened to

    pub fn listened_whole(&mut self) {
        let at = self.length;
        self.record(at);
    }

    fn record_listen(&mut self) {
        let at = self.player.position();
        self.record(at);
    }

    fn record(&mut self, at: f64) {
        let Some(s) = self.listening_to.take() else { return };
        let part = if self.length > 0.0 { (at / self.length).clamp(0.0, 1.0) } else { 0.0 };
        if at < 1.0 {
            return;
        }
        let now = store::now_iso();
        self.listening.insert(0, Listen { key: s.key(), spotify_id: s.spotify_id.clone(), title: s.title.clone(), artist: s.artist.clone(), image_url: links::cover(&s), at_utc: now.clone(), fraction: part, seconds: at.round() });
        self.listening.truncate(2000);
        if self.stats.since.is_empty() {
            self.stats.since = now;
        }
        self.stats.seconds += at;
        if at >= 30.0 || part >= 0.5 {
            self.stats.plays += 1;
            self.stats.songs.insert(s.key());
        }
        let (heard, stats) = (self.listening.clone(), self.stats.clone());
        self.saving = Some(std::thread::spawn(move || {
            store::save("listening.json", &heard);
            crate::month::note(&heard);
            store::save("listening-stats.json", &stats);
        }));
        self.learn_habits();
        if let Some(l) = self.listening.first().cloned() {
            self.sync_played(&l);
        }
    }

    fn save_session(&mut self) {
        self.dirty_session = None;
        let s = Session {
            context: self.context.clone(),
            order: self.order.clone(),
            order_pos: self.order_pos,
            up_next: self.up_next.clone(),
            history: self.history.clone(),
            current: self.current.clone(),
            position_seconds: self.position_here(),
            shuffle: self.shuffle,
            smart_shuffle: self.smart,
            picks: self.context.iter().enumerate().filter(|(_, s)| self.is_pick(s)).map(|(i, _)| i).collect(),
            repeat: self.repeat as u8,
        };
        store::save("session.json", &s);
    }

    fn restore(&mut self) {
        let s: Session = store::load("session.json");
        let Some(current) = s.current else { return };
        let n = s.context.len();
        self.order = if s.order.iter().all(|i| *i < n) { s.order } else { (0..n).collect() };
        self.order_pos = s.order_pos.clamp(-1, self.order.len() as i64 - 1);
        self.picks = s.picks.iter().filter_map(|i| s.context.get(*i)).map(|s| s.key()).collect();
        (self.context, self.up_next, self.history) = (s.context, s.up_next, s.history);
        (self.shuffle, self.smart) = (s.shuffle, s.shuffle && s.smart_shuffle);
        self.repeat = [Repeat::Off, Repeat::All, Repeat::One][s.repeat.min(2) as usize];
        self.resume_at = s.position_seconds.max(0.0);
        self.length = current.duration;
        self.want_this_cover(&current);
        self.current = Some(current);
        self.drop_from_queue(&taste::rules());
        self.song_sound();
        self.load_lyrics(self.length);
    }

    // ---------------------------------------------------------------- lyrics

    /// Nothing is on, so there are no words either.
    pub fn no_song(&mut self) {
        self.lyrics_number = self.next_number();
        (self.lyrics_for, self.lyrics_busy, self.lyrics_sure) = (None, false, false);
        self.lyrics.clear();
    }

    pub fn load_lyrics(&mut self, length: f64) {
        let Some(s) = self.now_song() else { return };
        let key = s.key();
        let same = self.lyrics_for.as_ref().is_some_and(|l| l.0 == key);
        self.lyrics_for = Some((key.clone(), length));
        let number = self.next_number();
        self.lyrics_number = number;
        if !same {
            self.lyrics.clear();
            self.lyrics_scrolled = None;
            self.lyrics_tries = 0;
        }
        self.lyrics_sure = false;
        self.lyrics_busy = self.lyrics.is_empty();
        let work = move || {
            let video = if net::gone() { YT.known(&s) } else { YT.video_id(&s).ok() };
            // A song that plays without the internet keeps its lyrics too.
            let mine = s.local_path.is_some() || offline::has(&s.key());
            if let (true, true, Some(l)) = (mine, net::gone(), lyrics::kept(&s)) {
                return Ok(l);
            }
            match lyrics::fetch(&s, length, video.as_deref()) {
                Ok(l) => {
                    if mine {
                        lyrics::keep(&s, &l);
                    }
                    Ok(l)
                }
                Err(e) => if mine { lyrics::kept(&s).ok_or(e) } else { Err(e) },
            }
        };
        spawn(work, move |app, found| {
            if app.lyrics_number != number {
                return;
            }
            if found.is_err() && app.lyrics.is_empty() && app.lyrics_tries < 2 && !app.cut_off() {
                // No answer isn't "none": they're asked again in a moment.
                app.lyrics_tries += 1;
                let wait = Duration::from_secs(2 * app.lyrics_tries as u64);
                return spawn(move || std::thread::sleep(wait), move |app, _| {
                    if app.lyrics_number == number {
                        app.load_lyrics(length);
                    }
                });
            }
            (app.lyrics_busy, app.lyrics_sure) = (false, true);
            app.lyrics_down = matches!(found, Err(Error::Down(_)));
            if app.lyrics_down {
                net::doubt();
            }
            match found {
                Ok(all) if !all.is_empty() || app.lyrics.is_empty() => {
                    app.lyrics = all;
                    app.order_lyrics();
                    app.translate();
                }
                Ok(_) => {}
                Err(e) => {
                    store::log(&format!("lyrics: {e}"));
                    app.lyrics_for = None; // tried again the next time it plays
                }
            }
        });
    }

    /// Picks which of the lyrics found show: this song's own choice, else the place Settings says to look first.
    pub fn order_lyrics(&mut self) {
        let own = self.now_song().and_then(|s| self.prefs.get(&s.key())).and_then(|p| p.lyrics_from.clone());
        let want = own.unwrap_or_else(|| self.set.lyrics_first.clone());
        self.lyrics_pick = self.lyrics.iter().position(|l| source_key(&l.from) == want).unwrap_or(0);
    }

    pub fn lines(&self) -> &[lyrics::Line] {
        self.lyrics.get(self.lyrics_pick).map_or(&[], |l| &l.lines)
    }

    pub fn no_lyrics(&self) -> bool {
        !self.lyrics_busy && self.lines().is_empty()
    }

    /// It has none, and nobody can come up with some any more: everybody was asked, and with the length it really has.
    pub fn surely_no_lyrics(&self) -> bool {
        self.lyrics_sure && (self.is_far() || !self.resolving) && self.no_lyrics()
    }

    /// There are none because there's no internet, not because the song has none.
    pub fn lyrics_offline(&self) -> bool {
        self.lyrics_down && self.cut_off() && self.no_lyrics()
    }

    fn pref(&mut self, change: impl FnOnce(&mut SongPref)) {
        self.pref_of(self.current.clone(), change);
    }

    fn pref_of(&mut self, song: Option<Song>, change: impl FnOnce(&mut SongPref)) {
        let Some(s) = song else { return };
        let (key, title, artist) = (s.key(), s.title.clone(), s.artist.clone());
        let p = self.prefs.entry(key.clone()).or_insert_with(|| SongPref { title, artist, ..Default::default() });
        change(p);
        if p.sound.is_none() && p.lyrics_shift == 0 && p.lyrics_from.is_none() && p.video.is_none() {
            self.prefs.remove(&key);
        }
        store::save("songs.json", &self.prefs);
    }

    pub fn lyrics_shift(&self) -> f64 {
        if self.staged.is_some() {
            return 0.0;
        }
        self.now_song().and_then(|s| self.prefs.get(&s.key())).map_or(0.0, |p| p.lyrics_shift as f64 / 1000.0)
    }

    pub fn shift_lyrics(&mut self, by: f64) {
        self.pref_of(self.now_song(), |p| p.lyrics_shift = if by == 0.0 { 0 } else { p.lyrics_shift + (by * 1000.0).round() as i64 });
    }

    pub fn pick_lyrics(&mut self, at: usize) {
        let from = self.lyrics.get(at).map(|l| source_key(&l.from).to_string());
        self.lyrics_pick = at;
        self.pref_of(self.now_song(), |p| p.lyrics_from = from);
        self.lyrics_number = self.next_number();
        self.translate();
    }

    pub fn translate(&mut self) {
        if !self.set.translate_lyrics {
            for l in &mut self.lyrics {
                l.lines.iter_mut().for_each(|l| l.translation.clear());
            }
            return;
        }
        let texts: Vec<String> = self.lines().iter().map(|l| l.text.clone()).collect();
        if texts.is_empty() {
            return;
        }
        let (number, to, pick) = (self.lyrics_number, self.set.translate_to.clone(), self.lyrics_pick);
        spawn(move || lyrics::translate(&texts, &to).map(|t| (texts, t)), move |app, found| {
            let (Ok((was, now)), true) = (found, app.lyrics_number == number) else { return };
            if let Some(l) = app.lyrics.get_mut(pick) {
                for ((line, was), now) in l.lines.iter_mut().zip(was).zip(now) {
                    line.translation = if squash(&was) == squash(&now) { String::new() } else { now };
                }
            }
        });
    }

    // ---------------------------------------------------------------- colors

    /// The picture the background takes its colors from: the page's, else the playing song's.
    pub fn backdrop_url(&self) -> Option<String> {
        let own = |u: Option<String>| u.filter(|u| !images::is_drawn(u));
        let page = || match self.view() {
            View::Home | View::Library => None,
            View::Explore => self.explore.spotlight.get(self.explore.spot).and_then(|s| s.tile.image.clone()),
            _ => own(self.open.page.image.clone()).or_else(|| own(self.open.back.clone())),
        };
        let found = || own(self.search.back.clone()).filter(|_| self.overlay == Overlay::Search);
        if self.cinema || self.mini { None } else { found().or_else(page) }.or_else(|| self.now_song().and_then(|s| links::cover(&s)))
    }

    pub fn mood_arrived(&mut self, url: String, m: images::MoodOf) {
        if self.moods.len() > 60 {
            let (keep, shown) = (self.mood_url.clone(), self.mood_shown.clone());
            self.moods.retain(|k, _| Some(k) == keep.as_ref() || *k == shown);
        }
        self.moods.insert(url, m);
    }

    pub fn mood(&mut self) -> Option<&Mood> {
        let url = self.backdrop_url()?;
        if self.mood_url.as_ref() != Some(&url) {
            self.mood_url = Some(url.clone());
            self.mood_tries = (0, Instant::now());
            if !matches!(self.moods.get(&url), Some(Some(_))) {
                self.moods.remove(&url);
                images::ask_mood(&url);
            }
        }
        // Other colors are wanted from it by now. (While that's dragged, a few times a second.)
        if self.moods.get(&url).is_some_and(|m| m.as_ref().is_some_and(|m| m.taken != look::taking())) && self.mood_again.is_none_or(|t| t.elapsed() > Duration::from_millis(90)) {
            self.mood_again = Some(Instant::now());
            images::ask_mood(&url);
        }
        // It couldn't be fetched: again, a little later each time.
        if matches!(self.moods.get(&url), Some(None)) && self.mood_tries.0 < 4 && self.mood_tries.1.elapsed() > Duration::from_secs(2 << self.mood_tries.0) {
            self.mood_tries = (self.mood_tries.0 + 1, Instant::now());
            self.moods.remove(&url);
            images::ask_mood(&url);
        }
        // Until its colors are known, the last one's stay.
        if self.moods.contains_key(&url) {
            self.mood_shown = url;
        }
        self.moods.get(&self.mood_shown)?.as_ref()
    }

    /// Liquid glass's background is a theme's two colors, not a cover's.
    pub fn plain_back(&self) -> Option<(Color, Color)> {
        (!self.set.halftone() && self.set.backdrop_mode == "color").then(|| (look::parse_color(&self.set.backdrop_color1).unwrap_or_default(), look::parse_color(&self.set.backdrop_color2).unwrap_or_default()))
    }

    pub fn is_light(&self) -> bool {
        match self.set.light_mode.as_str() {
            "light" => true,
            "windows" => crate::win::windows_is_light(),
            _ => false,
        }
    }

    pub fn accent(&mut self, light: bool) -> Color {
        if self.set.look_color_mode == "theme" {
            return look::accent_from_choice(look::parse_color(&self.set.look_color).unwrap_or(Color::hex(0xFFDFF5CB)), light);
        }
        let main = self.mood().and_then(|m| m.main);
        look::accent_from_cover(main, light)
    }

    /// The cover's two colors, whatever theme is on. (What's drawn takes `Ui::cover`, which glides there.)
    pub fn dynamic(&mut self, light: bool) -> [Color; 2] {
        look::dynamic(self.mood(), light)
    }

    pub fn stats_lines(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        let mut add = |name: &str, value: String| out.push((t(name).into(), value));
        let Some(s) = &self.current else {
            add("Song", t("Nothing is playing").into());
            return out;
        };
        add("Song", match (&s.local_path, &s.youtube_id) {
            (Some(p), _) => std::path::Path::new(p).file_name().map_or(p.clone(), |f| f.to_string_lossy().into()),
            (_, Some(id)) => format!("YouTube {id}"),
            _ => YT.video_id(s).map_or(t("(not looked up yet)").into(), |id| format!("YouTube {id}")),
        });
        let n = self.player.numbers();
        add("Format", local::lossless(s).map_or_else(|| format!("{:.1} kHz, {}", n.rate as f64 / 1000.0, t("stereo")), |w| w.words()));
        if let Some(l) = n.lufs {
            add("Loudness", format!("{l:.1} LUFS"));
        }
        add("Speed", format!("{:.2}×", self.set.speed));
        add("Buffer", tf("{0} s decoded ahead", &[&format!("{:.1}", n.ahead)]));
        add("Plays on", self.set.output_name.clone().filter(|_| self.set.output_device.is_some()).unwrap_or_else(|| t(crate::lang::here("whatever Windows uses", "whatever the system uses")).into()));
        add("Position", format!("{} / {}", clock(self.position()), clock(self.length)));
        add("Lyrics", self.lyrics.get(self.lyrics_pick).map_or(t("none").into(), |l| format!("{}, {}", l.from, [t("word by word"), t("line by line"), t("not timed")][l.kind as usize])));
        add("Memory", format!("{:.1} MB", crate::memory::private() as f64 / 1_048_576.0));
        add("Drawing", tf("{0} frames a second", &[&format!("{:.0}", self.frames.2)]));
        out
    }

    /// Where a tile's picture is, drawn the way Settings, Covers says.
    /// The background's color, for covers that go along with it. Below 0 is grey.
    pub fn mood_hue(&mut self) -> f32 {
        look::hue_of(self.mood().and_then(|m| m.main))
    }

    pub fn tile_picture(&mut self, url: &str) -> String {
        let hue = |app: &mut App| app.mood_hue();
        if let Some((own, from)) = url.strip_prefix("dots:").and_then(|r| r.split_once('|')) {
            let from = self.set.mix_image.clone().filter(|_| self.set.mix_own).unwrap_or(from.into());
            if !self.set.mix_dots && !from.is_empty() {
                return from;
            }
            return if self.set.mix_dynamic { format!("dots:{}|{from}", hue(self)) } else { format!("dots:{own}|{from}") };
        }
        if let Some(name) = url.strip_prefix("genre:") {
            let style = format!("{}{}", u8::from(self.set.genre_dots), u8::from(self.set.genre_icons));
            let hue = if self.set.genre_dynamic { hue(self).to_string() } else { String::new() };
            return format!("genre:{style}|{hue}|{name}");
        }
        url.into()
    }

    // ---------------------------------------------------------------- menus

    pub fn show_menu(&mut self, at: (f32, f32), items: Vec<Item>) {
        let number = self.next_number();
        self.menu = Some(Menu::new(at, items, number));
    }

    pub fn song_menu(&mut self, s: &Song, songs: Option<String>) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        let mut add = |icon: &'static Icon, text: &str, f: fn(&mut App, Song)| {
            let s = s.clone();
            out.push(Item::Do(icon, t(text).into(), Box::new(move |app| f(app, s))));
        };
        add(&icons::PLAY, "Play next", |a, s| a.queue(vec![s], true));
        add(&icons::QUEUE, "Add to queue", |a, s| a.queue(vec![s], false));
        add(&icons::SPARK, "Start radio", |a, s| a.radio(&s));
        let like = if self.is_liked(s) { "Remove from Liked Songs" } else { "Add to Liked Songs" };
        add(&icons::HEART, like, |a, s| a.toggle_like(&s));
        let all = vec![s.clone()];
        out.push(Item::More(&icons::ADD, t("Add to playlist").into(), Box::new(move |a| a.playlist_choices(all))));
        out.push(Item::Line);
        let mut add = |icon: &'static Icon, text: &str, f: fn(&mut App, Song)| {
            let s = s.clone();
            out.push(Item::Do(icon, t(text).into(), Box::new(move |app| f(app, s))));
        };
        let who = s.everyone();
        if who.len() > 1 {
            // Several: whose page is asked.
            out.push(Item::More(&icons::ARTIST, t("Go to artist").into(), Box::new(move |_| who.iter().cloned().map(|a| Item::Do(&icons::ARTIST, a.name.clone(), Box::new(move |app: &mut App| app.open_credit(&a)))).collect())));
        } else {
            add(&icons::ARTIST, "Go to artist", |a, s| a.open_artist(&s));
        }
        let mut add = |icon: &'static Icon, text: &str, f: fn(&mut App, Song)| {
            let s = s.clone();
            out.push(Item::Do(icon, t(text).into(), Box::new(move |app| f(app, s))));
        };
        if !s.album.is_empty() && s.album != "YouTube" {
            add(&icons::ALBUM, "Go to album", |a, s| a.open_album(&s));
        }
        if s.local_path.is_none() {
            out.extend(self.download_items(std::slice::from_ref(s), None));
            let mut add = |icon: &'static Icon, text: &str, f: fn(&mut App, Song)| {
                let s = s.clone();
                out.push(Item::Do(icon, t(text).into(), Box::new(move |app| f(app, s))));
            };
            add(&icons::LINK, "Copy link", |a, s| {
                // Spotify's page if it came from there (that's exactly the song).
                if let Some(id) = &s.spotify_id {
                    return a.copy_link(&format!("https://open.spotify.com/track/{id}"));
                }
                spawn(move || YT.video_id(&s), |a, id| match id {
                    Ok(id) => a.copy_link(&format!("https://music.youtube.com/watch?v={id}")),
                    Err(e) => a.fail_by(t("Couldn't find its link"), &e),
                });
            });
            add(&icons::HELP, "Wrong song?", |a, s| a.find_others(&s));
        }
        out.extend(self.not_song(s));
        if crate::ai::says(s).is_some() {
            let s = s.clone();
            out.push(Item::Do(&icons::REMOVE, t("Remove the AI tag").into(), Box::new(move |a| a.not_ai(&s))));
        }
        if let Some(id) = songs {
            let s = s.clone();
            out.push(Item::Line);
            out.push(Item::Do(&icons::REMOVE, t("Remove from this playlist").into(), Box::new(move |a| a.remove_from(&id, &s))));
        }
        out
    }

    pub fn playlist_choices(&mut self, songs: Vec<Song>) -> Vec<Item> {
        let first = songs.clone();
        let mut out = vec![Item::Do(&icons::ADD, t("New playlist").into(), Box::new(move |a| a.edit_playlist(None, first)))];
        if !self.playlists.is_empty() {
            out.push(Item::Line);
        }
        for p in &self.playlists {
            let (id, songs) = (p.id.clone(), songs.clone());
            out.push(Item::Do(&icons::PLAYLIST, p.name.clone(), Box::new(move |a| a.add_to(&id, &songs))));
        }
        out
    }

    pub fn copy_link(&mut self, link: &str) {
        crate::win::copy(link);
        self.tell(t("Link copied"));
    }

    /// For a whole list: a playlist, an album, a mix.
    pub fn list_menu(&mut self, songs: Vec<Song>, name: Option<String>) -> Vec<Item> {
        let copy = || songs.clone();
        let (a, b, c, d) = (copy(), copy(), copy(), copy());
        let mut out = vec![
            Item::Do(&icons::PLAY, t("Play next").into(), Box::new(move |app| app.queue(a, true))),
            Item::Do(&icons::QUEUE, t("Add to queue").into(), Box::new(move |app| app.queue(b, false))),
            Item::Do(&icons::SHUFFLE, t("Add to queue, shuffled").into(), Box::new(move |app| {
                let mut c = c;
                shuffle(&mut c);
                app.queue(c, false);
            })),
            Item::More(&icons::ADD, t("Add to playlist").into(), Box::new(move |app| app.playlist_choices(d))),
        ];
        out.extend(self.download_items(&songs, name));
        out
    }

    /// The same for the open page, with what only makes sense there.
    pub fn page_menu(&mut self, songs: Vec<Song>) -> Vec<Item> {
        let name = Some(self.open.page.title.clone()).filter(|n| !n.is_empty());
        let mut m = self.list_menu(songs.clone(), name.clone());
        let copy = songs.clone();
        m.push(Item::Do(&icons::PLAYLIST, t("Copy to a new playlist").into(), Box::new(move |a| {
            a.edit_playlist(None, copy);
            a.editor.name.set(&name.unwrap_or_default());
        })));
        if let Some(link) = self.page_link() {
            m.push(Item::Do(&icons::LINK, t("Copy link").into(), Box::new(move |a| a.copy_link(&link))));
        }
        if let View::Mine(id) = self.view() {
            let (x, y) = (id.clone(), id.clone());
            m.push(Item::Line);
            m.push(Item::Do(&icons::EDIT, t("Edit").into(), Box::new(move |a| a.edit_playlist(Some(x), vec![]))));
            m.push(Item::Sure(&icons::REMOVE, t("Delete").into(), "Sure? Click again to remove", Box::new(move |a| a.delete_playlist(&y))));
        }
        if songs.iter().any(|s| s.local_path.is_none() && (s.spotify_id.is_some() || s.youtube_id.is_none())) {
            let name = self.open.page.title.clone();
            m.push(Item::Line);
            m.push(Item::Do(&icons::HELP, t("Check for wrong songs").into(), Box::new(move |a| a.check_songs(name, songs, false))));
        }
        m
    }

    /// Where the open page lives.
    fn page_link(&self) -> Option<String> {
        let c = self.open.page.collection.as_ref()?;
        if self.open.page.is_artist {
            return c.id.starts_with("UC").then(|| format!("https://music.youtube.com/channel/{}", c.id));
        }
        links::address(c)
    }

    /// A tile's songs are fetched first, if they aren't here.
    pub fn tile_menu(&mut self, tile: &Tile) -> Vec<Item> {
        if tile.kind == TileKind::Track {
            return tile.tracks.get(tile.index).cloned().map(|s| self.song_menu(&s, None)).unwrap_or_default();
        }
        if tile.kind == TileKind::Mix {
            let (all, mixed) = (tile.tracks.clone(), tile.tracks.clone());
            let mut m: Vec<Item> = vec![
                Item::Do(&icons::PLAY, t("Play").into(), Box::new(move |a| a.play_list(all, Some(0), false))),
                Item::Do(&icons::SHUFFLE, t("Shuffle play").into(), Box::new(move |a| a.play_all(mixed, true))),
            ];
            m.extend(self.list_menu(tile.tracks.clone(), Some(tile.title.clone())));
            m.push(Item::Line);
            m.extend(self.not_tile(tile));
            return m;
        }
        let mut out = Vec::new();
        let news = matches!(self.view(), View::Home | View::Releases) && self.releases.found.iter().any(|f| Some(&f.id) == tile.id.as_ref());
        for (icon, text, what) in [(&icons::PLAY, "Play", 0u8), (&icons::SHUFFLE, "Shuffle play", 1), (&icons::PLAY, "Play next", 4), (&icons::QUEUE, "Add to queue", 2), (&icons::DOWNLOAD, "Download", 3)] {
            let tile = tile.clone();
            if tile.kind == TileKind::Category {
                continue;
            }
            out.push(Item::Do(icon, t(text).into(), Box::new(move |app| {
                let n = app.working(&tf("Loading “{0}”", &[&tile.title]));
                let title = tile.title.clone();
                let work = move || {
                    let id = tile.id.clone().unwrap_or_default();
                    match tile.kind {
                        TileKind::Album => ytm::album(&id),
                        TileKind::SpotAlbum => links::open(&links::Link::Spotify { kind: "album".into(), id }, &|_, _| {}),
                        TileKind::Named => ytm::find_album(&tile.title, tile.by.split(',').next().unwrap_or("")).and_then(|t| t.and_then(|t| t.id).ok_or(Error::Other("YouTube Music doesn't have it".into()))).and_then(|id| ytm::album(&id)),
                        TileKind::SpotArtist => ytm::the_artist(&tile.title).and_then(|t| t.and_then(|t| t.id).ok_or(Error::Other("YouTube Music doesn't have them".into()))).and_then(|id| ytm::artist(&id)),
                        TileKind::Artist => ytm::artist(&id),
                        _ => ytm::playlist(&id, 1000),
                    }
                };
                spawn(work, move |app, found| {
                    app.drop_notice(n);
                    match (found, what) {
                        (Ok(p), 0) => app.play_list(p.songs, Some(0), false),
                        (Ok(p), 1) => app.play_all(p.songs, true),
                        (Ok(p), 2) => app.queue(p.songs, false),
                        (Ok(p), 4) => app.queue(p.songs, true),
                        (Ok(p), _) => app.download(p.songs, Some(p.title)),
                        (Err(e), _) => app.fail_by(&tf("Couldn't load “{0}”", &[&title]), &e),
                    }
                });
            })));
        }
        let link = tile.id.as_ref().and_then(|id| Some(match tile.kind {
            TileKind::Album => format!("https://music.youtube.com/browse/{id}"),
            TileKind::Playlist => format!("https://music.youtube.com/playlist?list={}", id.strip_prefix("VL").unwrap_or(id)),
            TileKind::Artist if id.starts_with("UC") => format!("https://music.youtube.com/channel/{id}"),
            TileKind::SpotAlbum => format!("https://open.spotify.com/album/{id}"),
            _ => return None,
        }));
        if let Some(link) = link {
            out.push(Item::Do(&icons::LINK, t("Copy link").into(), Box::new(move |a| a.copy_link(&link))));
        }
        if news {
            let id = tile.id.clone().unwrap_or_default();
            out.push(Item::Line);
            out.push(Item::Do(&icons::REMOVE, t("Ignore").into(), Box::new(move |a| a.ignore_release(&id))));
        }
        if let Some(not) = self.not_tile(tile) {
            if !out.is_empty() && !news {
                out.push(Item::Line);
            }
            out.push(not);
        }
        out
    }

    /// Plays a tile's songs without opening it.
    pub fn play_tile(&mut self, tile: &Tile) {
        if let Some(Item::Do(_, _, act)) = self.tile_menu(tile).into_iter().next() {
            act(self);
        }
    }

    pub fn reload_look(&mut self) {
        self.back = [None, None];
        self.save_settings();
    }
}

/// How long something is said: at least this many seconds, and long enough to read it.
fn reading(text: &str, secs: f32) -> f32 {
    (1.0 + text.chars().count() as f32 * 0.045).max(secs)
}

/// Adds the ones that aren't in it yet.
fn add_songs(to: &mut Vec<Song>, more: Vec<Song>) {
    let who = |s: &Song| s.youtube_id.clone().unwrap_or_else(|| s.key());
    let mut have: HashSet<String> = to.iter().map(who).collect();
    to.extend(more.into_iter().filter(|s| have.insert(who(s))));
}

fn progress(number: u64) -> impl Fn(usize, usize) {
    move |have, total| {
        post(move |app| {
            if app.open.number == number {
                app.open.progress = Some((have, total));
            }
        })
    }
}

/// The first time: a copy of the library the app before Yield left on this PC, if there is one. Its files aren't touched.
fn carry_over() -> usize {
    if store::DATA.join("settings.json").exists() || std::env::var_os("YIELD_DATA_DIR").is_some() {
        return 0;
    }
    let Some(from) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("Yesify")).filter(|p| p.is_dir()) else { return 0 };
    let _ = std::fs::create_dir_all(&*store::DATA);
    let names = ["settings.json", "liked.json", "playlists.json", "library-tracks.json", "listening.json", "listening-stats.json", "session.json", "covers.json", "matches-v4.json", "loudness.json", "artist-photos.json", "spotify-artists.json", "spotify-track-artists.json", "songs.json", "not-interested.json", "artist-styles.json", "releases.json", "missing-songs.json"];
    names.iter().filter(|n| std::fs::copy(from.join(n), store::DATA.join(n)).is_ok()).count()
}
