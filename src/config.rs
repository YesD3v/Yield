// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Configs: how Yield looks, sounds and behaves, as a whole. They're saved here, shared as files, and used with a click;
//! and the page in Settings for that. A file comes from anybody, so nothing in it is taken as it is: only the settings
//! below are looked at, each has to be one that could have been set by hand, and what isn't is the way Yield comes.

use crate::app::{App, ColorTheme, Settings, Shortcut, WindowAction, spawn};
use crate::gfx::*;
use crate::icon_sets::{self, IconSet, OwnIcon};
use crate::icons;
use crate::lang::{t, tf};
use crate::settings::Rows;
use crate::ui::{Ui, id};
use crate::{hash, look, store};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

/// What a setting can be.
enum Is {
    Yes,
    Num(f64, f64),
    Whole(u64, u64),
    One(&'static [&'static str]),
    /// A color somebody picked (see `look::picked`), a plain one, or some of the first.
    Paint,
    Hex,
    /// Which font: "google/Nunito" (see `fonts::OwnFont`).
    Face,
    Paints(usize),
    Names(&'static [&'static str]),
    Bands,
}
use Is::*;

const SIDE: &[&str] = &["Fold", "Home", "Library", "Explore", "Search"];
const FILLS: &[&str] = &["flat", "fade"];

/// Everything a config is made of, by where it is in the settings. Not in here: whose music it is and what they searched
/// for, accounts, folders, devices and languages, what goes out to others, updates, and how loud it is.
const ALL: &[(&str, Is)] = &[
    // the window
    ("/ShowLyrics", Yes), ("/ShowQueue", Yes), ("/RightPanelWidth", Num(280.0, 640.0)), ("/SidebarCollapsed", Yes), ("/SidebarOrder", Names(SIDE)), ("/SidebarHidden", Names(SIDE)),
    ("/SidebarWidth", Num(48.0, 120.0)), ("/BarSize", Num(70.0, 150.0)), ("/BarLine", Num(2.0, 14.0)), ("/BarFills", Yes), ("/BarWave", Yes), ("/BarOrder", Names(crate::bar::RIGHT)), ("/BarHidden", Names(crate::bar::RIGHT)), ("/PlayLook", One(&["auto", "circle", "plain"])), ("/LibraryOrder", One(&["own", "az", "added"])), ("/LibraryList", Yes),
    ("/ShowStats", Yes), ("/CloseToTray", Yes), ("/DoubleClick", One(&["play", "only", "next", "queue"])),
    // icons and the logo
    ("/SidebarIcons/Size", Num(80.0, 150.0)), ("/SidebarIcons/Weight", Num(40.0, 150.0)), ("/SidebarIcons/Fill", One(FILLS)), ("/SidebarIcons/Color", Paint), ("/SidebarIcons/FadeTo", Paint), ("/SidebarIcons/On", Paint), ("/SidebarIcons/Back", Paint),
    ("/PlayerIcons/Size", Num(80.0, 150.0)), ("/PlayerIcons/Weight", Num(40.0, 150.0)), ("/PlayerIcons/Fill", One(FILLS)), ("/PlayerIcons/Color", Paint), ("/PlayerIcons/FadeTo", Paint), ("/PlayerIcons/On", Paint), ("/PlayerIcons/Back", Paint),
    ("/ControlIcons/Size", Num(80.0, 150.0)), ("/ControlIcons/Weight", Num(40.0, 150.0)),
    ("/Logo", One(&["plain", "outline", "stripes", "dots", "pixels", "cover"])), ("/LogoSize", Num(80.0, 150.0)), ("/LogoDetail", Num(0.0, 100.0)), ("/LogoFill", One(&["flat", "fade", "colorful"])), ("/LogoColor", Paint), ("/LogoColors", Paints(3)),
    ("/LogoFadeFrom", Paint), ("/LogoFadeTo", Paint), ("/LogoFadeRest", Num(0.0, 70.0)), ("/LogoFadeWay", One(&["down", "up", "right", "left", "slant"])), ("/LogoFadeMiddle", Num(5.0, 95.0)),
    // the look
    ("/Look", One(&["halftone", "glass"])), ("/LookColorMode", One(&["cover", "theme"])), ("/LookColor", Hex), ("/LightMode", One(&["dark", "light", "windows"])),
    ("/BackdropMode", One(&["album", "color"])), ("/BackdropColor1", Hex), ("/BackdropColor2", Hex), ("/BackdropTint", Num(0.0, 100.0)), ("/BackdropBrightness", Num(0.0, 100.0)), ("/BackdropMotion", Yes), ("/BackdropMotionFps", Num(5.0, 120.0)),
    ("/HomeVisual", One(&["wave", "bars", "dots"])), ("/PlayingMark", One(&["wave", "bars", "speaker"])),
    ("/MixDots", Yes), ("/MixDynamic", Yes), ("/MixNames", Yes), ("/ListDots", Yes), ("/ListDynamic", Yes), ("/ListNames", Yes), ("/GenreDots", Yes), ("/GenreIcons", Yes), ("/GenreNames", Yes), ("/GenreDynamic", Yes), ("/ServiceCorner", Yes),
    // fonts: only which ones, the files stay where they are
    ("/TextLooks/All/Font", Face), ("/TextLooks/All/Size", Num(80.0, 125.0)), ("/TextLooks/All/Weight", Num(50.0, 150.0)), ("/TextLooks/Titles/Font", Face), ("/TextLooks/Titles/Size", Num(80.0, 125.0)), ("/TextLooks/Titles/Weight", Num(50.0, 150.0)),
    ("/TextLooks/Sidebar/Font", Face), ("/TextLooks/Sidebar/Size", Num(80.0, 125.0)), ("/TextLooks/Sidebar/Weight", Num(50.0, 150.0)), ("/TextLooks/Songs/Font", Face), ("/TextLooks/Songs/Size", Num(80.0, 125.0)), ("/TextLooks/Songs/Weight", Num(50.0, 150.0)),
    ("/TextLooks/Details/Font", Face), ("/TextLooks/Details/Size", Num(80.0, 125.0)), ("/TextLooks/Details/Weight", Num(50.0, 150.0)), ("/TextLooks/Player/Font", Face), ("/TextLooks/Player/Size", Num(80.0, 125.0)), ("/TextLooks/Player/Weight", Num(50.0, 150.0)),
    ("/TextLooks/Lyrics/Font", Face), ("/TextLooks/Lyrics/Size", Num(80.0, 125.0)), ("/TextLooks/Lyrics/Weight", Num(50.0, 150.0)), ("/TextLooks/Covers/Font", Face), ("/TextLooks/Covers/Size", Num(80.0, 125.0)), ("/TextLooks/Covers/Weight", Num(50.0, 150.0)),
    ("/TextLooks/Mini/Font", Face), ("/TextLooks/Mini/Size", Num(80.0, 125.0)), ("/TextLooks/Mini/Weight", Num(50.0, 150.0)),
    ("/PlayCircle", Num(55.0, 120.0)), ("/GlassFrost", Num(0.0, 100.0)), ("/GlassDepth", Num(0.0, 100.0)), ("/GlassLight", Num(0.0, 100.0)), ("/GlassDark", Num(0.0, 100.0)), ("/GlassRound", Num(6.0, 28.0)),
    ("/CoverColor", One(&["most", "vivid", "bright", "deep"])), ("/CoverColorful", Num(0.0, 200.0)), ("/CoverBright", Num(-100.0, 100.0)),
    // the sound
    ("/Speed", Num(0.5, 2.0)), ("/Semitones", Num(-12.0, 12.0)), ("/PitchFollows", Yes), ("/Reverb", Num(0.0, 100.0)), ("/Room", One(&["room", "hall", "space"])), ("/Orbit", Yes), ("/OrbitSeconds", Num(3.0, 30.0)),
    ("/EqEnabled", Yes), ("/EqGains", Bands), ("/Bass", Num(0.0, 100.0)), ("/Crossfade", Num(0.0, 12.0)), ("/Scene", One(&["", "water", "wall", "mall", "rain", "concert", "vinyl", "tape", "radio", "lofi", "hollow"])), ("/SceneMuch", Num(10.0, 100.0)), ("/SameLoudness", Yes), ("/LoudnessLevel", One(&["quiet", "normal", "loud"])), ("/PauseOnUnplug", Yes), ("/PlayOnReplug", Yes),
    // lyrics
    ("/SideLyrics/Size", Num(60.0, 160.0)), ("/SideLyrics/Gap", Num(20.0, 300.0)), ("/SideLyrics/Blur", Num(0.0, 200.0)), ("/CinemaLyrics/Size", Num(60.0, 160.0)), ("/CinemaLyrics/Gap", Num(20.0, 300.0)), ("/CinemaLyrics/Blur", Num(0.0, 200.0)),
    ("/CinemaBarHides", Yes), ("/CinemaBarSeconds", Num(1.0, 15.0)), ("/CinemaCover", Num(50.0, 100.0)), ("/CinemaVideo", Yes), ("/CinemaVideoBlur", Num(0.0, 100.0)), ("/CinemaMotion", Yes), ("/LyricsFirst", One(&["auto", "netease", "lrclib", "youtube"])),
    // how it picks music
    ("/Taste/Fresh", Num(0.0, 100.0)), ("/Taste/Depth", Num(0.0, 100.0)), ("/Taste/Reach", One(&["close", "normal", "far"])), ("/Taste/Repeats", One(&["little", "normal", "lots"])), ("/Taste/Pace", One(&["slow", "normal", "quick"])), ("/Taste/MixLength", Whole(15, 100)),
    ("/Taste/NewPicks", One(&["daily", "start", "asked"])), ("/Taste/KeepPlaying", Yes), ("/Taste/FreshShuffle", Yes), ("/Taste/SmartShuffle", Yes), ("/Taste/SmartEvery", Whole(2, 4)),
    // the miniplayer
    ("/MiniWidth", Num(200.0, 1000.0)), ("/MiniHeight", Num(52.0, 1000.0)), ("/MiniOnTop", Yes), ("/MiniOpacity", Num(20.0, 100.0)), ("/MiniStyle", One(&["full", "small"])), ("/MiniFill", Num(10.0, 100.0)), ("/MiniBack", One(&["none", "colors", "cover", "plain"])),
    ("/MiniLyrics", Yes), ("/MiniLyricLines", Whole(1, 7)), ("/MiniLyricSize", Num(12.0, 34.0)), ("/MiniLyricBack", One(&["none", "darker", "black", "colors"])), ("/MiniLyricFill", Num(10.0, 100.0)), ("/MiniLyricShape", One(&["pill", "attached"])), ("/MiniLyricBleed", Yes),
    ("/MiniQuiet", Yes), ("/MiniSnap", Yes), ("/MiniTaskbar", Yes), ("/MiniAuto", Yes), ("/MiniClicks", One(&["never", "games", "always"])),
];

/// What changes while Yield is used: a config is still the one that's on when only these are different.
const PASSING: [&str; 9] = ["/ShowLyrics", "/ShowQueue", "/RightPanelWidth", "/SidebarCollapsed", "/MiniWidth", "/MiniHeight", "/Speed", "/Semitones", "/Reverb"];

impl Is {
    /// The value, if it's one that could have been set by hand.
    fn fit(&self, v: &Value) -> Option<Value> {
        let paint = |v: &Value| {
            let s = v.as_str()?;
            let own = s.strip_prefix("dynamic1").or(s.strip_prefix("dynamic2")).unwrap_or(s);
            (own.is_empty() || own.len() == 7 && own.starts_with('#') && look::parse_color(own).is_some()).then(|| json!(s))
        };
        let number = |v: &Value, from: f64, to: f64| v.as_f64().filter(|n| n.is_finite()).map(|n| json!(n.clamp(from, to)));
        match self {
            Yes => v.as_bool().map(Value::from),
            Num(from, to) => number(v, *from, *to),
            Whole(from, to) => v.as_f64().filter(|n| n.is_finite()).map(|n| json!((n.round().max(0.0) as u64).clamp(*from, *to))),
            One(all) => v.as_str().filter(|s| all.contains(s)).map(Value::from),
            Paint => paint(v),
            Hex => paint(v).filter(|v| v.as_str().is_some_and(|s| s.starts_with('#'))),
            Face => v.as_str().filter(|s| s.is_empty() || *s == "yield" || s.chars().count() <= 70 && s.split_once('/').is_some_and(|(from, name)| ["google", "own"].contains(&from) && *name == clean(name))).map(Value::from),
            Paints(most) => v.as_array().filter(|a| a.len() <= *most)?.iter().map(paint).collect::<Option<Vec<_>>>().map(Value::from),
            Names(all) => {
                let mut out: Vec<&str> = vec![];
                for name in v.as_array()?.iter().filter_map(Value::as_str) {
                    if all.contains(&name) && !out.contains(&name) {
                        out.push(name);
                    }
                }
                Some(json!(out))
            }
            // (Five from before 2026.12.29, ten since.)
            Bands => v.as_array().filter(|a| [5, 10].contains(&a.len()))?.iter().map(|v| v.as_f64().filter(|n| n.is_finite())).collect::<Option<Vec<_>>>().map(|g| json!(crate::dsp::widen(&g))),
        }
    }
}

// ---------------------------------------------------------------- one of them

/// An icon of somebody's, as it's in the file: the drawing itself, or the picture in base64.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct File {
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    svg: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    png: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// What it's called: whoever shares it says so.
    pub title: String,
    /// The Yield it was made with.
    yield_version: String,
    settings: Map<String, Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    icons: BTreeMap<String, File>,
    /// It came out of a file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    shared: bool,
}

/// The ones that were saved, the ones kept when another was put on (the newest first), and what the last one that was put
/// on is called.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Configs {
    saved: Vec<Config>,
    before: Vec<Config>,
    on: String,
}

const FILE: &str = "configs.json";
/// How many of the ones before are kept, and how long a name can be.
const BEFORE: usize = 3;
const LONG: usize = 40;
/// How large a file can be, and one icon in it.
const MOST: u64 = 16 << 20;
const ICON: usize = 1 << 20;

/// How many of the ones everybody has are from the one who makes Yield.
pub const MAKERS: usize = 2;

/// The ones everybody has: those of the person who makes Yield, and Yield as it comes.
fn everyones() -> &'static [Config; MAKERS + 1] {
    static ALL: std::sync::LazyLock<[Config; MAKERS + 1]> = std::sync::LazyLock::new(|| {
        let read = |text: &str| serde_json::from_str::<Config>(text).expect("a config");
        [read(include_str!("../assets/configs/yesdev.json")), read(include_str!("../assets/configs/liquid-glass-slop.json")), Config { title: "Yield".into(), ..Default::default() }]
    });
    &ALL
}

/// Those settings with each config of the one who makes Yield on, and the way Yield comes. (None has icons of its own.)
pub fn with_everyones(s: &Settings) -> [Settings; MAKERS + 1] {
    everyones().each_ref().map(|c| c.on(s, &HashMap::new()))
}

/// A name without what can't be seen, and not too long.
fn clean(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control() && !('\u{200B}'..='\u{200F}').contains(c) && !('\u{202A}'..='\u{202E}').contains(c) && !('\u{2060}'..='\u{2069}').contains(c)).take(200).collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONG).collect::<String>().trim().to_string()
}

/// Puts a value where `path` says, with what's around it.
pub fn put(all: &mut Map<String, Value>, path: &str, v: Value) {
    match path[1..].split_once('/') {
        Some((group, name)) => {
            if let Some(g) = all.entry(group).or_insert_with(|| json!({})).as_object_mut() {
                put(g, &format!("/{name}"), v);
            }
        }
        None => { all.insert(path[1..].into(), v); }
    }
}

fn values(s: &Settings) -> Value {
    serde_json::to_value(s).unwrap_or_default()
}

/// A set of icons all of which are from one of Yield's is that one.
fn plain_set(s: &IconSet) -> Option<&'static str> {
    icon_sets::SETS.iter().map(|x| x.id).find(|x| icon_sets::BUTTONS.iter().all(|(b, _)| s.icons.get(*b).is_some_and(|i| *i == format!("{x}/{b}"))))
}

impl Config {
    /// The settings as they are, without what's only somebody's own.
    fn of(s: &Settings, title: &str) -> Config {
        let mut icons = BTreeMap::new();
        let own = s.own_icon_sets.iter().filter(|x| x.id == s.icon_set).flat_map(|x| x.icons.values()).filter_map(|i| i.strip_prefix("own/"));
        for file in own {
            if let Some(f) = s.own_icons.iter().find(|i| i.file == file).and_then(|i| Some(File { name: i.name.clone(), ..read_icon(file)? })) {
                icons.insert(file.to_string(), f);
            }
        }
        Config { title: clean(title), yield_version: crate::update::VERSION.into(), settings: Self::picked(s), icons, shared: false }
    }

    fn picked(s: &Settings) -> Map<String, Value> {
        let all = values(s);
        let mut settings = Map::new();
        for (path, _) in ALL {
            put(&mut settings, path, all.pointer(path).cloned().unwrap_or_default());
        }
        // (Sets and themes of one's own are known by a number here: they go along as they are.)
        settings.insert("IconSet".into(), match s.own_icon_sets.iter().find(|x| x.id == s.icon_set) {
            Some(own) if plain_set(own).is_none() => {
                let sorted: BTreeMap<_, _> = own.icons.iter().collect();
                json!({ "Name": own.name, "Icons": sorted, "Plain": own.plain })
            }
            Some(own) => plain_set(own).into(),
            None => s.icon_set.clone().into(),
        });
        settings.insert("ThemeId".into(), match s.own_themes.iter().find(|x| Some(&x.id) == s.theme_id.as_ref()) {
            Some(own) => json!({ "Name": own.name, "Main": own.main, "Second": own.second }),
            None => s.theme_id.as_deref().unwrap_or("dynamic").into(),
        });
        // (Only if there are any: somebody who shares none doesn't take them away from others.)
        if !s.shortcuts.is_empty() {
            let sorted: BTreeMap<_, _> = s.shortcuts.iter().collect();
            settings.insert("Shortcuts".into(), serde_json::to_value(sorted).unwrap_or_default());
        }
        settings
    }

    /// Those settings with this config on. Icons in it have to be here already: `files` is what they're called here.
    fn on(&self, s: &Settings, files: &HashMap<String, OwnIcon>) -> Settings {
        let (mut all, came, mine) = (values(s), values(&Settings::default()), Value::Object(self.settings.clone()));
        for (path, is) in ALL {
            let v = mine.pointer(path).and_then(|v| is.fit(v)).or_else(|| came.pointer(path).cloned());
            if let (Some(to), Some(v)) = (all.pointer_mut(path), v) {
                *to = v;
            }
        }
        let Ok(mut new) = serde_json::from_value::<Settings>(all) else { return s.clone() };
        let text = |v: &Value, name: &str| v.get(name).and_then(Value::as_str).unwrap_or("").to_string();
        let new_id = || format!("{:016x}", crate::app::dice());
        new.icon_set = match mine.get("IconSet") {
            Some(Value::String(set)) if icon_sets::SETS.iter().any(|x| x.id == *set) => set.clone(),
            Some(set @ Value::Object(_)) => {
                let mut icons = HashMap::new();
                for (button, _) in icon_sets::BUTTONS {
                    let icon = set.pointer(&format!("/Icons/{button}")).and_then(Value::as_str).unwrap_or("");
                    let here = match icon.strip_prefix("own/") {
                        Some(file) => files.get(file).map(|i| format!("own/{}", i.file)),
                        None => icon_sets::known(icon).then(|| icon.to_string()),
                    };
                    icons.insert(button.to_string(), here.unwrap_or_else(|| format!("yield/{button}")));
                }
                new.own_icons.extend(files.values().filter(|f| !s.own_icons.iter().any(|i| i.file == f.file)).cloned());
                let name = Some(clean(&text(set, "Name"))).filter(|n| !n.is_empty()).unwrap_or_else(|| self.title.clone());
                let own = IconSet { id: new_id(), name, icons, plain: set.get("Plain").and_then(Value::as_bool).unwrap_or(false) };
                match new.own_icon_sets.iter().find(|x| (&x.name, &x.icons, x.plain) == (&own.name, &own.icons, own.plain)) {
                    Some(same) => same.id.clone(),
                    None => {
                        new.own_icon_sets.push(own.clone());
                        own.id
                    }
                }
            }
            _ => Settings::default().icon_set,
        };
        new.theme_id = match mine.get("ThemeId") {
            Some(Value::String(id)) if id == "dynamic" || crate::settings::THEMES.iter().any(|x| x.0 == id) => Some(id.clone()),
            Some(own @ Value::Object(_)) => {
                let (main, second) = (text(own, "Main"), text(own, "Second"));
                let name = Some(clean(&text(own, "Name"))).filter(|n| !n.is_empty()).unwrap_or_else(|| self.title.clone());
                if Hex.fit(&json!(main)).is_none() || Hex.fit(&json!(second)).is_none() {
                    None
                } else if let Some(same) = new.own_themes.iter().find(|x| (&x.name, &x.main, &x.second) == (&name, &main, &second)) {
                    Some(same.id.clone())
                } else {
                    let own = ColorTheme { id: new_id(), name, main, second, is_own: true };
                    new.own_themes.push(own.clone());
                    Some(own.id)
                }
            }
            _ => None,
        };
        if let Some(keys) = mine.get("Shortcuts").and_then(|k| serde_json::from_value::<HashMap<String, Shortcut>>(k.clone()).ok()) {
            new.shortcuts = keys.into_iter().filter(|(what, k)| crate::keys::known(what) && k.keys.as_deref().is_none_or(|k| k.is_empty() || crate::keys::Chord::parse(k).is_some())).collect();
        }
        new
    }

    /// What there is to tell two apart by: how the settings would be, without what changes while Yield is used.
    fn told_by(&self, files: &HashMap<String, OwnIcon>) -> Map<String, Value> {
        // (With names of files that are the same everywhere: they come from what's in them.)
        let base = Settings { own_icons: files.values().cloned().collect(), ..Default::default() };
        let mut all = Config::picked(&self.on(&base, files));
        for path in PASSING {
            put(&mut all, path, Value::Null);
        }
        all
    }

    /// What its icons are called here: from what's in them.
    fn names(&self) -> HashMap<String, OwnIcon> {
        self.icons.iter().filter_map(|(file, f)| Some((file.clone(), OwnIcon { file: file_name(f)?, name: clean(&f.name), ..Default::default() }))).collect()
    }

    /// Whether it's what's on now.
    pub fn same(&self, other: &Config) -> bool {
        self.told_by(&self.names()) == other.told_by(&other.names())
    }

    /// Reads a file somebody shared. `name` is what it's called if it doesn't say.
    fn read(text: &str, name: &str) -> Option<Config> {
        let mut all: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{FEFF}')).ok()?;
        let title = ["title", "Title", "name", "Name"].iter().find_map(|k| all.get(*k)?.as_str().map(clean)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean(name));
        let icons = all.remove("icons").and_then(|i| serde_json::from_value(i).ok()).unwrap_or_default();
        let yield_version = all.get("yield_version").and_then(Value::as_str).map(clean).unwrap_or_default();
        // (Somebody's whole settings file will do as well.)
        let settings = match all.remove("settings") {
            Some(Value::Object(s)) => s,
            _ => all,
        };
        let whole = Value::Object(settings);
        if !ALL.iter().any(|(path, is)| whole.pointer(path).is_some_and(|v| is.fit(v).is_some())) && whole.get("IconSet").is_none() {
            return None;
        }
        // Only what's known is kept.
        let mut settings = Map::new();
        for (path, is) in ALL {
            if let Some(v) = whole.pointer(path).and_then(|v| is.fit(v)) {
                put(&mut settings, path, v);
            }
        }
        for key in ["IconSet", "ThemeId", "Shortcuts"] {
            if let Some(v) = whole.get(key) {
                settings.insert(key.into(), v.clone());
            }
        }
        Some(Config { title: if title.is_empty() { t("Config").into() } else { title }, yield_version, settings, icons, shared: true })
    }
}

// ---------------------------------------------------------------- for another device of the same person

/// What goes along then besides that: it's nobody else's business, but theirs on every device.
const OWN: [&str; 24] = [
    "/Language", "/ThemeId", "/OwnThemes", "/EqOwn", "/AudioQuality", "/Lossless", "/TranslateLyrics", "/TranslateTo", "/NewMusic", "/NewMusicFrom", "/HotList", "/RecentSearches", "/Taste", "/DownloadLyrics", "/ImportCheck",
    "/DiscordRpc", "/DiscordShowSong", "/DiscordShowCover", "/DiscordShowProgress", "/DiscordShowAlbum", "/DiscordWhilePaused", "/DiscordButtons", "/DiscordStatus", "/DiscordShowArtist",
];

/// The settings, called as they are in the file: a phone knows most of them, too.
pub fn to_take(s: &Settings) -> Value {
    let all = values(s);
    let mut out = Map::new();
    for path in ALL.iter().map(|a| a.0).chain(OWN) {
        if let Some(v) = all.pointer(path) {
            put(&mut out, path, v.clone());
        }
    }
    Value::Object(out)
}

/// The same as a config, which knows about the icons, the theme and the shortcuts, too.
pub fn whole(s: &Settings) -> Value {
    serde_json::to_value(Config::of(s, "")).unwrap_or_default()
}

/// All of somebody's own icons, and the sets they're in: also the ones that aren't on.
pub fn icons_of(s: &Settings) -> Value {
    let mut room = MOST as usize;
    let files: BTreeMap<&str, File> = s.own_icons.iter().filter_map(|i| {
        let f = File { name: i.name.clone(), ..read_icon(&i.file)? };
        room = room.checked_sub(f.svg.len() + f.png.len())?;
        Some((i.file.as_str(), f))
    }).collect();
    json!({ "sets": s.own_icon_sets, "files": files })
}

/// Puts them next to the ones here.
fn take_icons(s: &mut Settings, v: &Value) {
    let files: BTreeMap<String, File> = serde_json::from_value(v["files"].clone()).unwrap_or_default();
    let here = keep_icons(files.iter().take(1000));
    for set in v["sets"].as_array().into_iter().flatten().filter_map(|x| serde_json::from_value::<IconSet>(x.clone()).ok()).take(200) {
        let icons = icon_sets::BUTTONS.iter().map(|(button, _)| {
            let icon = set.icons.get(*button).map_or("", |i| i);
            let known = match icon.strip_prefix("own/") {
                Some(file) => here.get(file).map(|i| format!("own/{}", i.file)),
                None => icon_sets::known(icon).then(|| icon.to_string()),
            };
            (button.to_string(), known.unwrap_or_else(|| format!("yield/{button}")))
        }).collect();
        let set = IconSet { icons, name: clean(&set.name), ..set };
        if !s.own_icon_sets.iter().any(|x| x.id == set.id || (&x.name, &x.icons, x.plain) == (&set.name, &set.icons, set.plain)) {
            s.own_icon_sets.push(set);
        }
    }
    let new: Vec<OwnIcon> = here.into_values().filter(|f| !s.own_icons.iter().any(|i| i.file == f.file)).collect();
    s.own_icons.extend(new);
}

/// Those settings with the ones that came along on. (`config` and `icons` are only there if they come from a PC.)
pub fn taken(s: &Settings, came: &Value, config: &Value, icons: &Value) -> Settings {
    let mut s = s.clone();
    take_icons(&mut s, icons);
    // What's somebody's own comes first: by then a theme that's on has to be there. A theme or a curve that's only here stays.
    let own = |mut all: Value, lists: bool| {
        for path in OWN {
            let (Some(v), Some(to)) = (came.pointer(path).filter(|v| !v.is_null()), all.pointer_mut(path)) else { continue };
            if v.is_array() != lists {
                continue;
            }
            let was = to.clone();
            match (&mut *to, v) {
                (Value::Array(to), Value::Array(v)) => {
                    let named = |x: &Value| x.get("Id").or(x.get("Name")).cloned().unwrap_or_else(|| x.clone());
                    let have: Vec<Value> = to.iter().map(named).collect();
                    to.extend(v.iter().filter(|x| !have.contains(&named(x))).cloned());
                }
                (Value::Object(to), Value::Object(v)) => to.extend(v.clone()),
                (to, v) => *to = v.clone(),
            }
            // (Something odd in one of them doesn't take the others with it.)
            if serde_json::from_value::<Settings>(all.clone()).is_err() {
                *all.pointer_mut(path).unwrap() = was;
            }
        }
        all
    };
    let mut s = serde_json::from_value(own(values(&s), true)).unwrap_or(s);
    s.recent_searches.truncate(8);
    if let Some(c) = Some(config).filter(|c| c.is_object()).and_then(|c| Config::read(&c.to_string(), "")) {
        s = c.on(&s, &bring(&c));
    }
    let mut all = values(&s);
    for (path, is) in ALL {
        if let (Some(v), Some(to)) = (came.pointer(path).and_then(|v| is.fit(v)), all.pointer_mut(path)) {
            *to = v;
        }
    }
    let (theme, all) = (s.theme_id.clone(), own(all, false));
    let mut new = serde_json::from_value(all).unwrap_or(s);
    if !new.theme_id.as_ref().is_some_and(|id| id == "dynamic" || crate::settings::THEMES.iter().any(|x| x.0 == *id) || new.own_themes.iter().any(|x| x.id == *id)) {
        new.theme_id = theme;
    }
    new.from_before();
    new
}

// ---------------------------------------------------------------- the icons in them

fn read_icon(file: &str) -> Option<File> {
    let bytes = std::fs::read(icon_sets::folder().join(file)).ok().filter(|b| b.len() <= ICON)?;
    Some(if file.ends_with(".svg") { File { svg: String::from_utf8(bytes).ok()?, ..Default::default() } } else { File { png: hash::base64url(&bytes), ..Default::default() } })
}

/// Its file here is called after what's in it: the same icon twice is one file.
fn file_name(f: &File) -> Option<String> {
    let (what, end) = if !f.svg.is_empty() { (&f.svg, "svg") } else if !f.png.is_empty() { (&f.png, "png") } else { return None };
    Some(format!("{}.{end}", hash::sha256(what.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Puts a config's icons in the folder with everybody's own. What can't be one is left out.
fn bring(c: &Config) -> HashMap<String, OwnIcon> {
    keep_icons(c.icons.iter().take(icon_sets::BUTTONS.len()))
}

fn keep_icons<'a>(all: impl Iterator<Item = (&'a String, &'a File)>) -> HashMap<String, OwnIcon> {
    all.filter_map(|(file, f)| {
        let name = file_name(f).filter(|_| f.svg.len() + f.png.len() * 3 / 4 <= ICON)?;
        let svg = !f.svg.is_empty();
        let bytes = if svg { f.svg.clone().into_bytes() } else { hash::from_base64url(&f.png)? };
        Some((file.clone(), icon_sets::keep(&bytes, svg, clean(&f.name), &name, true)?))
    }).collect()
}

// ---------------------------------------------------------------- what's done with them

/// Which one.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Everyones(usize),
    Saved(usize),
    Before(usize),
}

pub fn load() -> Configs {
    store::load(FILE)
}

impl Configs {
    fn get(&self, w: Which) -> Option<&Config> {
        match w {
            Which::Everyones(n) => everyones().get(n),
            Which::Saved(n) => self.saved.get(n),
            Which::Before(n) => self.before.get(n),
        }
    }

    /// A name nobody has yet: "Night", "Night 2".
    fn free(&self, name: &str) -> String {
        let taken = |n: &str| everyones().iter().chain(&self.saved).any(|c| c.title.to_lowercase() == n.to_lowercase());
        if !taken(name) {
            return name.into();
        }
        (2..).map(|n| format!("{} {n}", name.chars().take(LONG - 4).collect::<String>().trim_end())).find(|n| !taken(n)).unwrap()
    }
}

impl App {
    /// The settings as they are now, as a config.
    fn config_now(&self, title: &str) -> Config {
        Config::of(&self.usual_settings(), title)
    }

    /// Puts a config on. What was there is kept, unless it's one that's saved anyway. `back`: it's one of those.
    fn use_config(&mut self, c: Config, back: bool) {
        self.keep_now(&if back { t("Before going back").to_string() } else { tf("Before {0}", &[&c.title]) });
        self.configs.on = c.title.clone();
        self.configs_changed();
        spawn(move || (bring(&c), c), |app, (files, c)| {
            let new = c.on(&app.usual_settings(), &files);
            app.take_settings(new);
            app.done(&tf("“{0}” is on", &[&c.title]));
            crate::fonts::say_missing(app);
        });
    }

    /// The configs somebody saved on another device of theirs, next to the ones here. What's on now is kept, too.
    pub fn configs_from(&mut self, v: &Value) {
        self.keep_now(t("Before moving"));
        self.configs.on = String::new();
        for c in v["saved"].as_array().into_iter().flatten().filter_map(|c| Config::read(&c.to_string(), "")).take(200) {
            let kept = bring(&c);
            let icons = kept.iter().filter_map(|(file, i)| Some((file.clone(), File { name: i.name.clone(), ..read_icon(&i.file)? }))).collect();
            let mut c = Config { icons, shared: false, ..c };
            if !self.configs.saved.iter().any(|x| x.title == c.title && x.same(&c)) {
                c.title = self.configs.free(&c.title);
                self.configs.saved.push(c);
            }
        }
        self.configs_changed();
    }

    /// Keeps the settings as they are under that name, unless they are somewhere already.
    fn keep_now(&mut self, name: &str) {
        let now = self.config_now(name);
        if !everyones().iter().chain(&self.configs.saved).chain(&self.configs.before).any(|x| x.same(&now)) {
            self.configs.before.insert(0, now);
            self.configs.before.truncate(BEFORE);
        }
    }

    /// Which config of the one who makes Yield is on, if any.
    pub fn makers_config(&self) -> Option<usize> {
        let now = self.config_now("");
        everyones()[..MAKERS].iter().position(|c| c.same(&now))
    }

    /// Puts that one on, for the tour: that shows what it does, so nothing is said about it. What was there is kept as always.
    pub fn take_makers(&mut self, n: usize) {
        let title = &everyones()[n].title;
        self.keep_now(&tf("Before {0}", &[title]));
        self.configs.on = title.clone();
        self.configs_changed();
        let new = with_everyones(&self.usual_settings()).into_iter().nth(n);
        self.take_settings(new.unwrap_or_default());
    }

    /// Goes back from it to these, as if nothing had been.
    pub fn leave_makers(&mut self, to: Settings) {
        let now = Config::of(&to, "");
        self.configs.on = everyones().iter().chain(&self.configs.saved).find(|c| c.same(&now)).map_or(String::new(), |c| c.title.clone());
        if self.configs.before.first().is_some_and(|b| b.same(&now)) {
            self.configs.before.remove(0);
        }
        self.configs_changed();
        self.take_settings(to);
    }

    fn save_config(&mut self, name: &str) {
        let mut c = self.config_now(&Some(clean(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| t("My config").into()));
        let place = self.configs.saved.iter().position(|x| x.title == c.title);
        if place.is_none() {
            c.title = self.configs.free(&c.title);
        }
        let title = c.title.clone();
        self.configs.on = title.clone();
        match place {
            // A newer one of the same name takes its place.
            Some(n) if !self.configs.saved[n].same(&c) => {
                let old = std::mem::replace(&mut self.configs.saved[n], c);
                self.offer(&tf("“{0}” is saved in place of the old one. Click to undo", &[&title]), move |a| {
                    if let Some(c) = a.configs.saved.iter_mut().find(|c| c.title == old.title) {
                        *c = old;
                    }
                    a.configs_changed();
                });
            }
            Some(_) => self.done(&tf("“{0}” is saved", &[&title])),
            None => {
                self.configs.saved.push(c);
                self.done(&tf("“{0}” is saved", &[&title]));
            }
        }
        self.configs_changed();
    }

    pub fn configs_changed(&mut self) {
        self.config_seen = Default::default();
        store::save(FILE, &self.configs);
    }

    pub fn export_config_as(&mut self, name: &str) {
        let c = self.config_now(name);
        self.export_config(&c);
    }

    /// Asks where the file goes.
    fn export_config(&mut self, c: &Config) {
        let Ok(text) = serde_json::to_string_pretty(&Config { shared: false, ..c.clone() }) else { return };
        let name: String = c.title.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
        self.config_out = Some((format!("{}.json", name.trim_matches(['.', ' '])), text));
        self.actions.push(WindowAction::SaveConfig);
    }

    pub fn write_config(&mut self, path: &str) {
        let Some((_, text)) = self.config_out.take() else { return };
        match std::fs::write(path, text) {
            Ok(()) => self.done(t("Exported. Anybody with Yield can import that file")),
            Err(e) => self.fail(t("The file couldn't be written"), &e.to_string()),
        }
    }

    /// A file somebody shared: it's saved under its name, and on.
    pub fn import_config(&mut self, path: String) {
        spawn(move || {
            let from = std::path::Path::new(&path);
            let small = std::fs::metadata(from).is_ok_and(|m| m.len() <= MOST);
            let text = if small { std::fs::read(from).ok() } else { None }?;
            let mut c = Config::read(&String::from_utf8_lossy(&text), &from.file_stem()?.to_string_lossy())?;
            // Its icons as they're kept here: only what could be read, and in the form Yield gives them.
            let kept = bring(&c);
            c.icons = kept.iter().filter_map(|(file, i)| Some((file.clone(), File { name: i.name.clone(), ..read_icon(&i.file)? }))).collect();
            Some(c)
        }, |app, found| {
            let Some(mut c) = found else { return app.tell(t("That file isn't a config")) };
            match app.configs.saved.iter().find(|x| x.title == c.title && x.same(&c)) {
                Some(same) => c = same.clone(),
                None => {
                    c.title = app.configs.free(&c.title);
                    app.configs.saved.push(c.clone());
                }
            }
            app.use_config(c, false);
        });
    }
}

// ---------------------------------------------------------------- the page in Settings

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    let f = Font::new(13.0, 600);
    r.card(ui);
    r.row(ui, &icons::EDIT, "Current settings", "Give them a name. Save keeps them here, Export makes a file to share", 0.0);
    let (save, export) = (ui.small_width(t("Save"), false), ui.small_width(t("Export"), false));
    let (x, y, right) = (r.x() + 69.0, r.y() - 2.0, r.x() + r.w() - 21.0);
    let mut name = std::mem::take(&mut app.config_name);
    let (_, enter) = ui.input(id("config name"), rect(x, y, right - x - save - export - 16.0, 36.0), &mut name, t("My config"), 13.5, None);
    if ui.small(id("config save"), t("Save"), None, rect(right - export - 8.0 - save, y, save, 36.0), false, false) || enter {
        app.save_config(&name.text);
    }
    if ui.small(id("config export"), t("Export"), None, rect(right - export, y, export, 36.0), false, false) {
        app.export_config_as(&Some(clean(&name.text)).filter(|n| !n.is_empty()).unwrap_or_else(|| t("My config").into()));
    }
    app.config_name = name;
    r.go(50.0);
    if r.button(ui, &icons::DOWNLOAD, "Import a config", "Pick the file somebody shared. It's saved here under its name, and on right away", (None, "Import")) {
        app.actions.push(WindowAction::PickConfig);
    }

    let all = [
        ("Saved configs", (0..everyones().len()).map(Which::Everyones).chain((0..app.configs.saved.len()).map(Which::Saved)).collect::<Vec<_>>()),
        ("What you had before", (0..app.configs.before.len()).map(Which::Before).collect()),
    ];
    // Which of them are what's on now. Only looked at again when something was set.
    let set = serde_json::to_string(&app.set).unwrap_or_default();
    if app.config_seen.0 != set {
        let now = app.config_now("");
        app.config_seen = (set, all.iter().flat_map(|a| &a.1).map(|w| app.configs.get(*w).is_some_and(|c| c.same(&now))).collect());
    }
    let mut on = app.config_seen.1.clone().into_iter();
    let mut picked = None;
    let mut over = None;
    for (label, all) in all {
        if all.is_empty() {
            continue;
        }
        r.label(ui, label);
        r.card(ui);
        for w in all {
            let Some(c) = app.configs.get(w) else { continue };
            let on = on.next().unwrap_or(false);
            let last = c.title == app.configs.on && !matches!(w, Which::Before(_));
            let (icon, about) = match w {
                Which::Everyones(0..MAKERS) => (&icons::SPARK, "From the one who makes Yield"),
                Which::Everyones(_) => (&icons::UNDO, "The way it comes"),
                Which::Saved(_) if c.shared => (&icons::DOWNLOAD, "Imported"),
                Which::Saved(_) => (&icons::ARTIST, "Yours"),
                Which::Before(_) => (&icons::HISTORY, "Kept when you changed to another"),
            };
            let about = if last && !on { t("On, but changed since").to_string() } else { t(about).to_string() };
            let title = c.title.clone();
            let own = !matches!(w, Which::Everyones(_));
            let words = if on { t("On") } else { t("Use") };
            let wide = ui.small_width(words, on);
            let top = r.y();
            let (right, mid) = r.row(ui, icon, &title, &about, wide + if own { 80.0 } else { 0.0 });
            let k = id(("config", &title, own, matches!(w, Which::Before(_))));
            if !on && ui.inside(&rect(r.x(), top, r.w(), r.y() - top)) {
                over = Some(w);
            }
            let b = rect(right - wide, mid - 18.0, wide, 36.0);
            if on {
                // Nothing to click: it says which one it is.
                ui.g.fill(b, 12.0, p.accent);
                ui.g.icon(&icons::CHECK, rect(b.x + 11.0, b.y, 16.0, b.h), 12.0, p.on_accent);
                ui.g.text_mid(words, rect(b.x + 33.0, b.y, b.w, b.h), &f, p.on_accent);
            } else if ui.small(k, words, None, b, false, false) {
                picked = Some((w, 0));
            }
            if own {
                if ui.icon_button(k ^ 1, &icons::OPEN, rect(b.x - 76.0, mid - 16.0, 32.0, 32.0), 13.0, t("Export"), false) {
                    picked = Some((w, 1));
                }
                if ui.icon_button(k ^ 2, &icons::REMOVE, rect(b.x - 42.0, mid - 16.0, 32.0, 32.0), 13.0, t("Remove"), false) {
                    picked = Some((w, 2));
                }
            }
        }
    }
    // The preview shows the one the pointer is on.
    match over.and_then(|w| app.configs.get(w)) {
        Some(c) if app.previews.config.as_ref().is_none_or(|p| p.0 != c.title) => app.previews.config = Some((c.title.clone(), Box::new(c.on(&app.set, &HashMap::new())))),
        Some(_) => {}
        None => app.previews.config = None,
    }
    let Some((w, what)) = picked else { return };
    let Some(c) = app.configs.get(w).cloned() else { return };
    match (what, w) {
        (0, _) => app.use_config(c, matches!(w, Which::Before(_))),
        (1, _) => app.export_config(&c),
        (_, Which::Saved(n)) => {
            app.configs.saved.remove(n);
            app.configs_changed();
            // (A click brings it back: that's quicker than being asked every time.)
            app.offer(&tf("“{0}” is gone. Click to bring it back", &[&c.title]), move |a| {
                a.configs.saved.insert(n.min(a.configs.saved.len()), c);
                a.configs_changed();
            });
        }
        (_, Which::Before(n)) => {
            app.configs.before.remove(n);
            app.configs_changed();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::EqCurve;

    fn none() -> HashMap<String, OwnIcon> {
        HashMap::new()
    }

    #[test]
    fn the_tour_can_take_the_makers_and_go_back() {
        let mine = Settings { icon_set: "thin".into(), bar_size: 90.0, language: "de".into(), volume: 0.31, ..Default::default() };
        let [yesdevs, slop, came] = with_everyones(&mine);
        assert!(everyones()[0].same(&Config::of(&yesdevs, "")) && !everyones()[0].same(&Config::of(&mine, "")) && !everyones()[0].same(&Config::of(&slop, "")));
        assert_eq!((yesdevs.icon_set.as_str(), yesdevs.bar_size, came.icon_set.as_str(), came.bar_size), ("solid", 115.0, "yield", 100.0));
        assert_eq!((yesdevs.look.as_str(), slop.look.as_str(), slop.bar_fills), ("halftone", "glass", true));
        // One after the other is the same as going there right away.
        assert!(everyones()[1].same(&Config::of(&with_everyones(&yesdevs)[1], "")) && everyones()[0].same(&Config::of(&with_everyones(&slop)[0], "")));
        // (What's only theirs stays.)
        assert!([&yesdevs, &slop, &came].iter().all(|s| s.language == "de" && s.volume == 0.31));
    }

    /// Every setting is one that could have been set by hand.
    fn sound(s: &Settings) -> bool {
        let all = values(s);
        ALL.iter().all(|(path, is)| all.pointer(path).is_some_and(|v| is.fit(v).as_ref() == Some(v)))
    }

    #[test]
    fn as_it_comes_everything_fits() {
        let all = values(&Settings::default());
        let odd: Vec<String> = ALL.iter().filter_map(|(path, is)| {
            let v = all.pointer(path).unwrap_or_else(|| panic!("{path} isn't a setting"));
            (is.fit(v).as_ref() != Some(v)).then(|| format!("{path}: {v}"))
        }).collect();
        assert!(odd.is_empty(), "{odd:?}");
        assert!(PASSING.iter().all(|p| ALL.iter().any(|a| a.0 == *p)));
    }

    #[test]
    fn shared_and_back() {
        let mut s = Settings { bar_size: 130.0, look: "glass".into(), volume: 0.31, recent_searches: vec!["something private".into()], mix_image: Some("C:/Users/somebody/me.png".into()), output_name: Some("My headphones".into()), language: "de".into(), ..Default::default() };
        s.taste.styles.insert("Jazz".into(), "never".into());
        s.taste.explicit = false;
        s.logo_fade_to = "dynamic2#FF8800".into();
        s.own_themes = vec![ColorTheme { id: "7".into(), name: "Dusk".into(), main: "#112233".into(), second: "#445566".into(), is_own: true }];
        s.theme_id = Some("7".into());
        s.shortcuts.insert("play".into(), Shortcut { keys: Some("Ctrl+P".into()), everywhere: false });
        let text = serde_json::to_string(&Config::of(&s, "  Night\u{202E} \n drive ")).unwrap();
        for private in ["private", "somebody", "headphones", "0.31", "Jazz", "Explicit", "Volume", "Language", "\"de\""] {
            assert!(!text.contains(private), "{private} is in there");
        }
        // Somebody else puts it on: what's theirs stays, the rest is as it was here.
        let c = Config::read(&text, "file").unwrap();
        assert_eq!((c.title.as_str(), c.shared), ("Night drive", true));
        let mut theirs = Settings { volume: 0.8, language: "fr".into(), bar_line: 9.0, ..Default::default() };
        theirs.taste.explicit = false;
        let new = c.on(&theirs, &none());
        assert_eq!((new.bar_size, new.look.as_str(), new.volume, new.language.as_str(), new.bar_line, new.taste.explicit), (130.0, "glass", 0.8, "fr", 4.0, false));
        assert_eq!((new.own_themes.len(), new.own_themes[0].name.as_str(), new.theme_id.as_ref() == Some(&new.own_themes[0].id)), (1, "Dusk", true));
        assert!(new.shortcuts.contains_key("play") && sound(&new));
        // It's the same one here and there, and twice doesn't make two themes.
        assert!(c.same(&Config::of(&s, "")) && c.same(&Config::of(&new, "")) && !c.same(&Config::of(&theirs, "")));
        assert_eq!(c.on(&new, &none()).own_themes.len(), 1);
        // Without shortcuts in it, one's own stay.
        assert!(Config::of(&theirs, "").on(&new, &none()).shortcuts.contains_key("play"));
    }

    #[test]
    fn the_ones_everybody_has() {
        let [mine, slop, plain] = everyones();
        assert_eq!((mine.title.as_str(), slop.title.as_str(), plain.title.as_str()), ("YesDev's", "Liquid Glass Slop", "Yield"));
        let s = mine.on(&Settings::default(), &none());
        assert!(sound(&s) && s.icon_set == "solid" && s.bar_size == 115.0 && !mine.same(plain));
        assert!(sound(&slop.on(&Settings::default(), &none())) && !slop.same(plain) && !slop.same(mine));
        assert!(plain.same(&Config::of(&Settings::default(), "")));
        // Everything in it is known, and nothing is missing.
        for all in [mine, slop].map(|c| Value::Object(c.settings.clone())) {
            assert!(ALL.iter().all(|(path, is)| all.pointer(path).is_some_and(|v| is.fit(v).is_some())));
        }
    }

    #[test]
    fn a_set_of_icons_goes_along() {
        let icon = |file: &str| OwnIcon { file: file.into(), name: "Cat".into(), ..Default::default() };
        let icons = |home: &str| icon_sets::BUTTONS.iter().map(|b| (b.0.to_string(), if b.0 == "Home" { home.to_string() } else { format!("pixels/{}", b.0) })).collect::<HashMap<_, _>>();
        let s = Settings { icon_set: "1".into(), own_icon_sets: vec![IconSet { id: "1".into(), name: "Cats".into(), icons: icons("own/a.svg"), plain: true }], own_icons: vec![icon("a.svg")], ..Default::default() };
        let mut c = Config::of(&s, "Cats");
        c.icons.insert("a.svg".into(), File { name: "Cat".into(), svg: "<svg/>".into(), ..Default::default() });
        let c = Config::read(&serde_json::to_string(&c).unwrap(), "").unwrap();
        let files = c.names();
        let new = c.on(&Settings::default(), &files);
        let set = &new.own_icon_sets[0];
        assert_eq!((new.own_icon_sets.len(), &new.icon_set, set.name.as_str(), set.plain, new.own_icons.len()), (1, &set.id, "Cats", true, 1));
        assert_eq!((set.icons["Home"].as_str(), set.icons["Mini"].as_str()), (format!("own/{}", files["a.svg"].file).as_str(), "pixels/Mini"));
        assert_eq!(c.on(&new, &files).own_icon_sets.len(), 1);
        // Without the file it's Yield's own, whatever that was called.
        let mut c = c;
        c.settings.insert("IconSet".into(), json!({ "Name": 7, "Icons": { "Home": "own/../../secrets.svg", "Library": "own/C:\\x.png", "Queue": "nothing/Queue", "Mini": "yield/heart" } }));
        let new = c.on(&Settings::default(), &files);
        let set = &new.own_icon_sets[0].icons;
        assert_eq!(["Home", "Library", "Queue", "Mini"].map(|b| set[b].as_str()), ["yield/Home", "yield/Library", "yield/Queue", "yield/heart"]);
        // One made of nothing but Solid's icons is Solid.
        let solid = icon_sets::BUTTONS.iter().map(|b| (b.0.to_string(), format!("solid/{}", b.0))).collect();
        let s = Settings { own_icon_sets: vec![IconSet { id: "1".into(), name: "Mine".into(), icons: solid, plain: false }], ..s };
        assert_eq!(Config::picked(&s)["IconSet"], "solid");
    }

    /// A new setting has to be in one of these: it goes along to another device of the same person, or stays.
    #[test]
    fn every_setting_goes_along_or_stays() {
        // What belongs to the device: its windows, speakers, storage, files and way to the internet. And what's only remembered.
        let stays = ["Volume", "WindowPlace", "WindowMaximized", "OutputDevice", "OutputName", "SoundByDevice", "DeviceSounds", "MiniLeft", "MiniTop", "OfflineMode", "ProxyMode", "Proxy", "ProxyOnlyYoutube", "UpdatesAuto", "SkippedUpdate", "CacheLimitMb", "PagesLimitMb", "CoversLimitMb", "CoversHeldMb",
            "OwnFonts", "FontsGone", "ToldRunning", "Welcomed", "LastVersion"];
        // What goes along with the icons, the library and the pictures.
        let otherwise = ["IconSet", "OwnIconSets", "OwnIcons", "Shortcuts", "SavedCollections", "PinnedLibrary", "HiddenAlbums", "LibraryCustom", "MixOwn", "MixImage"];
        let took = to_take(&Settings::default());
        for name in values(&Settings::default()).as_object().unwrap().keys() {
            let lists = [took.get(name).is_some(), stays.contains(&name.as_str()), otherwise.contains(&name.as_str())];
            assert_eq!(lists.iter().filter(|l| **l).count(), 1, "{name}: {lists:?}");
        }
    }

    #[test]
    fn another_device_gets_all_of_it() {
        let theme = |id: &str, name: &str, main: &str| ColorTheme { id: id.into(), name: name.into(), main: main.into(), second: "#445566".into(), is_own: true };
        let curve = |name: &str, n: usize| EqCurve { name: name.into(), gains: vec![1.0; n] };
        let set = |id: &str, name: &str, of: &str| IconSet { id: id.into(), name: name.into(), icons: icon_sets::BUTTONS.iter().map(|b| (b.0.to_string(), if b.0 == "Home" { "yield/heart".into() } else { format!("{of}/{}", b.0) })).collect(), plain: false };
        let a = Settings {
            look: "glass".into(), bar_size: 120.0, language: "fr".into(), lossless: true, discord_rpc: false, volume: 0.31, proxy: "socks5://me:secret@home".into(), output_name: Some("My headphones".into()),
            own_themes: vec![theme("7", "Dusk", "#112233")], theme_id: Some("7".into()), eq_own: vec![curve("Mine", 5)], recent_searches: vec!["kanye".into()],
            own_icon_sets: vec![set("1", "Off", "pixels"), set("2", "On", "solid")], icon_set: "2".into(), hot_list: Some("de".into()), ..Default::default()
        };
        let sent = [to_take(&a), whole(&a), icons_of(&a)];
        assert!(!json!(sent).to_string().contains("secret") && !json!(sent).to_string().contains("headphones"));
        let b = Settings { bar_size: 90.0, volume: 0.5, own_themes: vec![theme("8", "Dawn", "#998877")], theme_id: Some("8".into()), eq_own: vec![curve("Here", 10)], recent_searches: vec!["mbdtf".into()], proxy: "http://b".into(), ..Default::default() };
        let got = taken(&b, &sent[0], &sent[1], &sent[2]);
        assert_eq!((got.look.as_str(), got.bar_size, got.language.as_str(), got.lossless, got.discord_rpc, got.hot_list.as_deref()), ("glass", 120.0, "fr", true, false, Some("de")));
        // What's the device's own stays, and so does everything that was only here.
        assert_eq!((got.volume, got.proxy.as_str(), got.output_name.as_deref()), (0.5, "http://b", None));
        let names = |s: &Settings| s.own_themes.iter().map(|x| x.name.clone()).chain(s.eq_own.iter().map(|c| format!("{} {}", c.name, c.gains.len()))).chain(s.own_icon_sets.iter().map(|x| x.name.clone())).collect::<Vec<_>>().join(", ");
        assert_eq!((names(&got).as_str(), got.theme_id.as_deref(), got.icon_set.as_str()), ("Dawn, Dusk, Here 10, Mine 10, Off, On", Some("7"), "2"));
        assert_eq!(got.recent_searches, ["mbdtf", "kanye"]);
        // The same again changes nothing.
        let again = taken(&got, &sent[0], &sent[1], &sent[2]);
        assert_eq!(values(&again), values(&got));
        // From a phone, which only knows some of them: the others stay as they are. And nonsense stays out.
        let got = taken(&b, &json!({ "Look": "glass", "BarSize": "wide", "Language": 7, "ThemeId": "nobody's", "Taste": { "Fresh": 61.0 }, "OwnThemes": [7], "Volume": 1.0 }), &Value::Null, &Value::Null);
        assert_eq!((got.look.as_str(), got.bar_size, got.language == b.language, got.theme_id.as_deref(), got.taste.fresh, got.own_themes.len(), got.volume), ("glass", 90.0, true, Some("8"), 61.0, 1, 0.5));
    }

    #[test]
    fn nonsense_does_no_harm() {
        for bad in ["", "{}", "[]", "7", "\"Look\"", "{\"title\":\"x\"}", "{\"settings\":{}}", "{\"settings\":{\"Volume\":1}}", "{\"settings\":[{\"Look\":\"glass\"}]}", "not json", "{\"Look\":\"neither\"}"] {
            assert!(Config::read(bad, "x").is_none(), "{bad}");
        }
        // Too much, too little, and the wrong kind.
        let c = Config::read(r##"{"title":["x"],"settings":{"Look":"glass","BarSize":1e300,"BarLine":-5,"SidebarWidth":"wide","MiniLyricLines":3.6,"EqGains":[99,0,0,0,-99],"LogoColors":["#GGGGGG"],"LogoColor":"dynamic1#12345","SidebarHidden":["Home","Home","Moon",4],"SideLyrics":7,"Taste":null,"Volume":1,"MixImage":"//server/share/x.png","OutputDevice":"x","DiscordRpc":true,"Shortcuts":{"play":{"Keys":"Ctrl+P"},"format c:":{"Keys":"A"},"next":{"Keys":"what"}}}}"##, " My \u{0007}file ").unwrap();
        assert_eq!(c.title, "My file");
        let s = c.on(&Settings { discord_rpc: false, volume: 0.2, ..Default::default() }, &none());
        assert_eq!((s.bar_size, s.bar_line, s.sidebar_width, s.mini_lyric_lines, s.eq_gains.clone()), (150.0, 2.0, 72.0, 4, crate::dsp::widen(&[99.0, 0.0, 0.0, 0.0, -99.0]).to_vec()));
        assert_eq!((s.logo_colors.len(), s.logo_color.as_str(), s.sidebar_hidden.clone(), s.side_lyrics.size), (0, "", vec!["Home".to_string()], 100.0));
        assert_eq!((s.volume, s.mix_image, s.output_device, s.discord_rpc, s.shortcuts.keys().cloned().collect::<Vec<_>>()), (0.2, None, None, false, vec!["play".to_string()]));
        // Somebody's whole settings do as well.
        assert!(Config::read(&serde_json::to_string(&Settings::default()).unwrap(), "settings").is_some());
        // Files that broke on the way: read or not, what comes out can be used.
        let whole = include_str!("../assets/configs/yesdev.json").as_bytes();
        let mut seed = 7u64;
        let mut dice = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        let mut read = 0;
        for _ in 0..4000 {
            let mut b = whole.to_vec();
            for _ in 0..1 + dice(3) {
                let at = dice(b.len());
                match dice(4) {
                    0 => b[at] = b"0123456789-.eE\"{}[]:, truefalsn\\"[dice(32)],
                    1 => { b.remove(at); }
                    2 => b.insert(at, b"0123456789\"{}[],"[dice(16)]),
                    _ => b[at] = dice(256) as u8,
                }
            }
            if let Some(c) = Config::read(&String::from_utf8_lossy(&b), "x") {
                read += 1;
                let s = c.on(&Settings::default(), &c.names());
                assert!(sound(&s) && c.title.chars().count() <= LONG);
            }
        }
        assert!(read > 500, "{read}");
    }

    #[test]
    fn names_that_are_free() {
        let one = |t: &str| Config { title: t.into(), ..Default::default() };
        let all = Configs { saved: vec![one("Night"), one("Night 2")], ..Default::default() };
        assert_eq!((all.free("Day").as_str(), all.free("night").as_str(), all.free("YesDev's").as_str(), all.free("Yield").as_str()), ("Day", "night 3", "YesDev's 2", "Yield 2"));
        assert!(all.free(&"x".repeat(LONG)).chars().count() <= LONG);
    }
}
