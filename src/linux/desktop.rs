// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What a Linux desktop knows of Yield, all over D-Bus: the media controls (MPRIS: the keyboard's play key, the lock
//! screen, the panel), the icon in the tray, notifications, and its windows to pick files with. None of it is needed: on a
//! desktop without one of these, the rest works.

use crate::app::{self, App, Overlay, Repeat, WindowAction};
use crate::gfx::{self, Color};
use crate::lang::t;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zbus::blocking::{Connection, Proxy, connection};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

/// What's playing, as the desktop shows it.
#[derive(Clone, Default)]
pub struct Now {
    /// Which song: None when there's none.
    pub key: Option<u64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Where its cover is: an address, or a file.
    pub cover: Option<String>,
    pub length: f64,
    pub position: f64,
    pub at: Option<Instant>,
    pub speed: f64,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: f64,
    pub mini: bool,
}

impl Now {
    fn here(&self) -> f64 {
        let on = self.at.filter(|_| self.playing).map_or(0.0, |a| a.elapsed().as_secs_f64() * self.speed);
        (self.position + on).clamp(0.0, self.length.max(0.0))
    }

    fn status(&self) -> &'static str {
        if self.key.is_none() { "Stopped" } else if self.playing { "Playing" } else { "Paused" }
    }

    fn repeats(&self) -> &'static str {
        match self.repeat {
            Repeat::Off => "None",
            Repeat::One => "Track",
            Repeat::All => "Playlist",
        }
    }

    fn data(&self) -> HashMap<&'static str, Value<'static>> {
        let mut m = HashMap::new();
        let Some(key) = self.key else { return m };
        m.insert("mpris:trackid", Value::from(track(key)));
        m.insert("mpris:length", Value::from((self.length * 1e6) as i64));
        m.insert("xesam:title", Value::from(self.title.clone()));
        m.insert("xesam:artist", Value::from(vec![self.artist.clone()]));
        m.insert("xesam:album", Value::from(self.album.clone()));
        if let Some(c) = &self.cover {
            m.insert("mpris:artUrl", Value::from(address(c)));
        }
        m
    }
}

fn track(key: u64) -> ObjectPath<'static> {
    ObjectPath::try_from(format!("/io/github/yesd3v/Yield/{key:016x}")).expect("a path")
}

/// A file as an address.
fn address(at: &str) -> String {
    if at.contains("://") { at.into() } else { format!("file://{}", at.split('/').map(crate::net::escape).collect::<Vec<_>>().join("/")) }
}

// ---------------------------------------------------------------- MPRIS

const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        app::post(|a| a.actions.push(WindowAction::Show));
    }
    fn quit(&self) {
        app::post(|a| a.actions.push(WindowAction::Quit));
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Yield"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "yield"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}

struct Player(Arc<Mutex<Now>>);

impl Player {
    fn now(&self) -> Now {
        self.0.lock().unwrap().clone()
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        app::post(|a| a.skip(true));
    }
    fn previous(&self) {
        app::post(|a| a.previous());
    }
    fn pause(&self) {
        app::post(|a| if a.playing() { a.toggle_play() });
    }
    fn stop(&self) {
        app::post(|a| if a.playing() { a.toggle_play() });
    }
    fn play(&self) {
        app::post(|a| if !a.playing() { a.toggle_play() });
    }
    fn play_pause(&self) {
        app::post(|a| a.toggle_play());
    }
    fn seek(&self, by: i64) {
        app::post(move |a| {
            let to = a.position() + by as f64 / 1e6;
            if to >= a.now_length() && a.now_length() > 0.0 { a.skip(true) } else { a.seek(to.max(0.0)) }
        });
    }
    fn set_position(&self, which: ObjectPath<'_>, to: i64) {
        // (Meant for a song that's over by now: left alone.)
        if self.now().key.is_some_and(|k| track(k) == which) {
            app::post(move |a| if (0.0..=a.now_length()).contains(&(to as f64 / 1e6)) { a.seek(to as f64 / 1e6) });
        }
    }
    fn open_uri(&self, _uri: String) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.now().status().into()
    }
    #[zbus(property)]
    fn loop_status(&self) -> String {
        self.now().repeats().into()
    }
    #[zbus(property)]
    fn set_loop_status(&self, to: String) {
        let to = match to.as_str() {
            "Track" => Repeat::One,
            "Playlist" => Repeat::All,
            _ => Repeat::Off,
        };
        app::post(move |a| {
            for _ in 0..3 {
                if a.now_repeat() != to {
                    a.cycle_repeat();
                }
            }
        });
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn set_rate(&self, _to: f64) {}
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.now().shuffle
    }
    #[zbus(property)]
    fn set_shuffle(&self, on: bool) {
        app::post(move |a| a.set_shuffle(on));
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.now().data().into_iter().filter_map(|(k, v)| Some((k.to_string(), OwnedValue::try_from(v).ok()?))).collect()
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.now().volume
    }
    #[zbus(property)]
    fn set_volume(&self, to: f64) {
        app::post(move |a| a.set_volume(to.clamp(0.0, 1.0)));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        (self.now().here() * 1e6) as i64
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.now().key.is_some()
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.now().key.is_some()
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.now().key.is_some()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.now().key.is_some()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.now().key.is_some()
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

fn controls(now: Arc<Mutex<Now>>) -> zbus::Result<Connection> {
    let make = |name: String| connection::Builder::session()?.name(name)?.serve_at(PATH, Root)?.serve_at(PATH, Player(now.clone()))?.build();
    // (A second Yield, a test for example, has a name of its own.)
    make("org.mpris.MediaPlayer2.yield".into()).or_else(|_| make(format!("org.mpris.MediaPlayer2.yield.instance{}", std::process::id())))
}

/// Tells whoever listens what's different.
fn announce(bus: &Connection, was: &Now, is: &Now) -> zbus::Result<()> {
    let mut new: HashMap<&str, Value> = HashMap::new();
    if was.key != is.key || was.length != is.length || was.cover != is.cover || was.title != is.title {
        new.insert("Metadata", Value::from(is.data()));
    }
    if was.key.is_some() != is.key.is_some() {
        for p in ["CanGoNext", "CanGoPrevious", "CanPlay", "CanPause", "CanSeek"] {
            new.insert(p, Value::from(is.key.is_some()));
        }
    }
    if was.status() != is.status() {
        new.insert("PlaybackStatus", Value::from(is.status()));
    }
    if was.shuffle != is.shuffle {
        new.insert("Shuffle", Value::from(is.shuffle));
    }
    if was.repeat != is.repeat {
        new.insert("LoopStatus", Value::from(is.repeats()));
    }
    if was.volume != is.volume {
        new.insert("Volume", Value::from(is.volume));
    }
    if !new.is_empty() {
        bus.emit_signal(None::<&str>, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged", &(PLAYER, new, Vec::<&str>::new()))?;
    }
    if was.key == is.key && (was.here() - is.here()).abs() > 1.0 {
        bus.emit_signal(None::<&str>, PATH, PLAYER, "Seeked", &((is.here() * 1e6) as i64,))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the tray

struct Icon {
    now: Now,
    pictures: Vec<ksni::Icon>,
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "yield".into()
    }
    fn title(&self) -> String {
        "Yield".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pictures.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        let song = if self.now.key.is_some() { format!("{} · {}", self.now.title, self.now.artist) } else { String::new() };
        ksni::ToolTip { title: "Yield".into(), description: song, ..Default::default() }
    }
    fn activate(&mut self, _: i32, _: i32) {
        app::post(|a| a.actions.push(WindowAction::Show));
    }
    fn secondary_activate(&mut self, _: i32, _: i32) {
        app::post(|a| a.toggle_play());
    }
    fn scroll(&mut self, by: i32, way: ksni::Orientation) {
        if matches!(way, ksni::Orientation::Vertical) {
            app::post(move |a| a.set_volume(((a.now_volume() + if by > 0 { -0.05 } else { 0.05 }) * 100.0).round() / 100.0));
        }
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{CheckmarkItem, StandardItem};
        type Do = fn(&mut App);
        // (An underscore would mark a key.)
        let plain = |s: &str| s.replace('_', "__");
        let item = |words: &str, on: bool, f: Do| -> ksni::MenuItem<Self> { StandardItem { label: plain(words), enabled: on, activate: Box::new(move |_| app::post(f)), ..Default::default() }.into() };
        let mut all = vec![];
        let some = self.now.key.is_some();
        if some {
            all.push(item(&format!("{} · {}", self.now.title, self.now.artist), true, |a| a.actions.push(WindowAction::Show)));
            all.push(item(t(if self.now.playing { "Pause" } else { "Play" }), true, |a| a.toggle_play()));
            all.push(item(t("Next"), true, |a| a.skip(true)));
            all.push(item(t("Previous"), true, |a| a.previous()));
            all.push(ksni::MenuItem::Separator);
        }
        all.push(item(t("Open Yield"), true, |a| a.actions.push(WindowAction::Show)));
        all.push(CheckmarkItem { label: plain(t("Miniplayer")), checked: self.now.mini, activate: Box::new(|_| app::post(|a| a.mini = !a.mini)), ..Default::default() }.into());
        all.push(item(t("Settings"), true, |a| {
            (a.overlay, a.cinema, a.settings_page) = (Overlay::Settings, false, "you".into());
            a.actions.push(WindowAction::Show);
        }));
        all.push(ksni::MenuItem::Separator);
        all.push(item(t("Quit"), true, |a| a.actions.push(WindowAction::Quit)));
        all
    }
    fn watcher_online(&self) {
        HAS_TRAY.store(true, Ordering::Relaxed);
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        HAS_TRAY.store(false, Ordering::Relaxed);
        true // (it may come back: panels do restart)
    }
}

static HAS_TRAY: AtomicBool = AtomicBool::new(false);

/// Whether the desktop shows the icon anywhere. (GNOME only does with an extension; Ubuntu has it.)
pub fn has_tray() -> bool {
    HAS_TRAY.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------- keeping them up to date

/// Starts them, on a thread of their own. What's sent to it is what they show from then on.
pub fn start(tray: bool) -> Sender<Now> {
    let (tx, rx) = channel();
    let pictures = [16, 22, 24, 32, 48, 64].into_iter().filter_map(|n| Some(ksni::Icon { width: n, height: n, data: gfx::mark_argb(n as u32, Color::rgb(1.0, 1.0, 1.0))? })).collect::<Vec<_>>();
    std::thread::spawn(move || keep_up(rx, tray, pictures));
    std::thread::spawn(watch_light);
    tx
}

fn keep_up(rx: Receiver<Now>, tray: bool, pictures: Vec<ksni::Icon>) {
    use ksni::blocking::TrayMethods;
    let now = Arc::new(Mutex::new(Now { speed: 1.0, volume: 1.0, ..Default::default() }));
    let bus = controls(now.clone()).inspect_err(|e| crate::store::log(&format!("media controls: {e}"))).ok();
    // (There may be a place for the icon only later: the desktop is just starting, say.)
    let icon = tray.then(|| {
        HAS_TRAY.store(true, Ordering::Relaxed);
        Icon { now: Now::default(), pictures }.assume_sni_available(true).spawn().inspect_err(|e| {
            HAS_TRAY.store(false, Ordering::Relaxed);
            crate::store::log(&format!("tray: {e}"));
        }).ok()
    }).flatten();
    while let Ok(mut new) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            new = newer;
        }
        let was = std::mem::replace(&mut *now.lock().unwrap(), new.clone());
        if let Some(bus) = &bus {
            let _ = announce(bus, &was, &new);
        }
        if let Some(i) = &icon {
            if (was.key, was.playing, was.mini, &was.title) != (new.key, new.playing, new.mini, &new.title) {
                i.update(|i| i.now = new.clone());
            }
        }
    }
}

// ---------------------------------------------------------------- dark or light

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// The desktop says which it is, and when that changes.
fn watch_light() {
    const ABOUT: &str = "org.freedesktop.appearance";
    let watch = || -> zbus::Result<()> {
        let bus = Connection::session()?;
        let p = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings")?;
        let set = |v: &Value| {
            let mut v = v;
            while let Value::Value(inner) = v {
                v = inner; // (it comes wrapped once or twice, depending on who's asked)
            }
            if let Value::U32(n) = v {
                LIGHT.store(*n == 2, Ordering::Relaxed);
                app::post(|_| {});
            }
        };
        let changes = p.receive_signal("SettingChanged")?;
        if let Ok(v) = p.call::<_, _, OwnedValue>("Read", &(ABOUT, "color-scheme")) {
            set(&v);
        }
        for m in changes {
            if let Ok((about, which, v)) = m.body().deserialize::<(String, String, Value)>() {
                if about == ABOUT && which == "color-scheme" {
                    set(&v);
                }
            }
        }
        Ok(())
    };
    let _ = watch();
}

// ---------------------------------------------------------------- notifications

static SAID: Mutex<Option<(Connection, u32)>> = Mutex::new(None);

/// A click on it opens Yield. `stay`: until it's dealt with.
pub fn notify(title: &str, text: &str, stay: bool) {
    if std::env::var_os("YIELD_OFFSCREEN").is_some() {
        return crate::store::log(&format!("(a test) would notify: {title}: {text}"));
    }
    let (title, text) = (title.to_string(), text.to_string());
    std::thread::spawn(move || {
        let show = || -> zbus::Result<()> {
            let bus = Connection::session()?;
            let p = Proxy::new(&bus, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications")?;
            let icon = crate::store::LOCAL.join("yield.png");
            let _ = std::fs::write(&icon, include_bytes!("../../assets/yield.png"));
            let hints = HashMap::from([("desktop-entry", Value::from("yield")), ("suppress-sound", Value::from(true)), ("resident", Value::from(stay))]);
            let clicks = p.receive_signal("ActionInvoked")?;
            let id: u32 = p.call("Notify", &("Yield", 0u32, icon.to_string_lossy(), &title, &text, vec!["default", t("Open Yield")], hints, if stay { 0i32 } else { -1 }))?;
            *SAID.lock().unwrap() = Some((bus.clone(), id));
            for m in clicks {
                if m.body().deserialize::<(u32, String)>().is_ok_and(|(n, _)| n == id) {
                    app::post(|a| a.actions.push(WindowAction::Show));
                    take_back();
                    break;
                }
            }
            Ok(())
        };
        if let Err(e) = show() {
            crate::store::log(&format!("notification: {e}"));
        }
    });
}

/// What the last one said isn't so any more.
pub fn take_back() {
    if let Some((bus, id)) = SAID.lock().unwrap().take() {
        let _ = bus.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "CloseNotification", &(id,));
    }
}

// ---------------------------------------------------------------- picking files

#[derive(Clone, Copy, PartialEq)]
pub enum Pick {
    Music,
    Folder,
    Picture,
    /// A picture or a drawing, for a button.
    Icon,
    Font,
    Config,
    /// A file with everything in it.
    Data,
    /// Where a config goes, or everything.
    Save,
}

const MUSIC: [&str; 6] = ["*.mp3", "*.m4a", "*.aac", "*.flac", "*.wav", "*.ogg"];
const PICTURES: [&str; 5] = ["*.jpg", "*.jpeg", "*.png", "*.webp", "*.bmp"];
const FONTS: [&str; 3] = ["*.ttf", "*.otf", "*.ttc"];
const ICONS: [&str; 6] = ["*.svg", "*.png", "*.webp", "*.jpg", "*.jpeg", "*.bmp"];

/// Asks for files with the desktop's own window. Yield goes on meanwhile; `then` gets what was picked, if anything was.
pub fn pick(what: Pick, owner: Option<u32>, then: impl FnOnce(&mut App, Vec<String>) + Send + 'static) {
    ask(what, String::new(), owner, then);
}

/// Asks where a file goes that would be called `name`.
pub fn save(name: String, owner: Option<u32>, then: impl FnOnce(&mut App, String) + Send + 'static) {
    let end = if name.ends_with(".png") { ".png" } else { ".json" };
    ask(Pick::Save, name, owner, move |app, mut f| {
        if let Some(f) = f.pop() {
            // (These windows don't add it by themselves.)
            then(app, if f.to_lowercase().ends_with(end) { f } else { f + end });
        }
    });
}

fn ask(what: Pick, name: String, owner: Option<u32>, then: impl FnOnce(&mut App, Vec<String>) + Send + 'static) {
    std::thread::spawn(move || {
        let found = by_portal(what, &name, owner).or_else(|e| {
            crate::store::log(&format!("picking a file: {e}"));
            by_program(what, &name)
        });
        if let Some(files) = found.ok().filter(|f| !f.is_empty()) {
            app::post(move |a| then(a, files));
        }
    });
}

fn by_portal(what: Pick, name: &str, owner: Option<u32>) -> zbus::Result<Vec<String>> {
    let bus = Connection::session()?;
    let token = format!("yield{:x}", app::dice());
    let me = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    // Its answer comes to an address that's known before it's asked: so nothing is missed.
    let answers = Proxy::new(&bus, "org.freedesktop.portal.Desktop", format!("/org/freedesktop/portal/desktop/request/{me}/{token}"), "org.freedesktop.portal.Request")?.receive_signal("Response")?;
    let kinds = |name: &str, all: &[&str]| {
        // (In capitals too: here "*.mp3" doesn't mean "SONG.MP3".)
        let all: Vec<(u32, String)> = all.iter().flat_map(|k| [k.to_string(), k.to_uppercase()]).map(|k| (0, k)).collect();
        Value::from(vec![(name.to_string(), all)])
    };
    let mut how = HashMap::from([("handle_token", Value::from(token)), ("modal", Value::from(true))]);
    match what {
        Pick::Music => {
            how.insert("multiple", Value::from(true));
            how.insert("filters", kinds(t("Music"), &MUSIC));
        }
        Pick::Folder => {
            how.insert("directory", Value::from(true));
        }
        Pick::Picture => {
            how.insert("filters", kinds(t("Pictures"), &PICTURES));
        }
        Pick::Font => {
            how.insert("multiple", Value::from(true));
            how.insert("filters", kinds(t("Fonts"), &FONTS));
        }
        Pick::Icon => {
            how.insert("filters", kinds(t("Pictures"), &ICONS));
        }
        Pick::Config => {
            how.insert("filters", kinds(t("Configs"), &["*.json"]));
        }
        Pick::Data => {
            how.insert("filters", kinds(t("Yield's data"), &["*.json"]));
        }
        Pick::Save => {
            how.insert("filters", kinds("JSON", &["*.json"]));
            how.insert("current_name", Value::from(name.to_string()));
        }
    }
    let over = owner.map_or(String::new(), |w| format!("x11:{w:x}"));
    let p = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser")?;
    let _: zbus::zvariant::OwnedObjectPath = p.call(if what == Pick::Save { "SaveFile" } else { "OpenFile" }, &(over, title(what), how))?;
    for m in answers {
        let body = m.body();
        let (no, mut found): (u32, HashMap<String, OwnedValue>) = body.deserialize()?;
        let files = found.remove("uris").and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default();
        return Ok(if no != 0 { vec![] } else { files.iter().filter_map(|u| u.strip_prefix("file://")).map(crate::net::unescape).collect() });
    }
    Ok(vec![])
}

fn title(what: Pick) -> &'static str {
    match what {
        Pick::Music => t("Pick music"),
        Pick::Folder => t("Pick a folder"),
        Pick::Picture | Pick::Icon => t("Pick a picture"),
        Pick::Font => t("Pick fonts"),
        Pick::Config => t("Import a config"),
        Pick::Data => t("Open a saved file"),
        Pick::Save => t("Export"),
    }
}

/// A desktop without portals may still have one of these.
fn by_program(what: Pick, name: &str) -> zbus::Result<Vec<String>> {
    let kinds = match what {
        Pick::Picture => PICTURES.join(" "),
        Pick::Icon => ICONS.join(" "),
        Pick::Font => FONTS.join(" "),
        Pick::Config | Pick::Data | Pick::Save => "*.json".into(),
        _ => MUSIC.join(" "),
    };
    let mut z = Command::new("zenity");
    z.args(["--file-selection", "--separator=\n", "--title", title(what)]);
    match what {
        Pick::Folder => { z.arg("--directory"); }
        Pick::Music | Pick::Font => { z.args(["--multiple", "--file-filter", &kinds]); }
        Pick::Picture | Pick::Icon | Pick::Config | Pick::Data => { z.args(["--file-filter", &kinds]); }
        Pick::Save => { z.args(["--save", "--confirm-overwrite", "--filename", name]); }
    }
    let mut k = Command::new("kdialog");
    k.args(["--title", title(what)]);
    match what {
        Pick::Folder => { k.args(["--getexistingdirectory", "."]); }
        Pick::Music | Pick::Font => { k.args(["--multiple", "--separate-output", "--getopenfilename", ".", &kinds]); }
        Pick::Picture | Pick::Icon | Pick::Config | Pick::Data => { k.args(["--getopenfilename", ".", &kinds]); }
        Pick::Save => { k.args(["--getsavefilename", name, &kinds]); }
    }
    for mut c in [z, k] {
        if let Ok(o) = c.stdin(Stdio::null()).stderr(Stdio::null()).output() {
            return Ok(String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.is_empty()).map(str::to_string).collect());
        }
    }
    app::post(|a| a.fail(t("Can't ask for files here"), t("This desktop has no window for picking files. Install xdg-desktop-portal, or drop files on Yield.")));
    Ok(vec![])
}
