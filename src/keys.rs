// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Keyboard shortcuts: what there is, which keys do it, and whether they also work while another app is in front.

use crate::app::{App, Overlay, Settings, WindowAction};
use crate::icons::{self, Icon};
use crate::lang::t;
use crate::ui::{Key, Ui};

pub struct Action {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static Icon,
    keys: &'static str,
    pub playing: bool,
}

const fn a(id: &'static str, name: &'static str, icon: &'static Icon, keys: &'static str, playing: bool) -> Action {
    Action { id, name, icon, keys, playing }
}

pub static ALL: [Action; 24] = [
    a("play", "Play or pause", &icons::PLAY, "Space", true),
    a("next", "Next song", &icons::NEXT, "Ctrl+Right", true),
    a("previous", "Previous song", &icons::PREVIOUS, "Ctrl+Left", true),
    a("forward", "10 seconds forward", &icons::FORWARD, "Ctrl+Shift+Right", true),
    a("back", "10 seconds back", &icons::BACK, "Ctrl+Shift+Left", true),
    a("louder", "Louder", &icons::VOLUME, "Ctrl+Up", true),
    a("quieter", "Quieter", &icons::VOLUME_LOW, "Ctrl+Down", true),
    a("mute", "Mute", &icons::MUTED, "Ctrl+M", true),
    a("like", "Like this song", &icons::HEART, "Ctrl+L", true),
    a("shuffle", "Shuffle", &icons::SHUFFLE, "Ctrl+S", true),
    a("repeat", "Repeat", &icons::REPEAT, "Ctrl+R", true),
    a("search", "Search", &icons::SEARCH, "Ctrl+K", false),
    a("lyrics", "Lyrics", &icons::LYRICS, "Ctrl+Shift+L", false),
    a("queue", "Queue", &icons::QUEUE, "Ctrl+Shift+Q", false),
    a("sidebar", "Open or close the sidebar", &icons::SIDEBAR, "Ctrl+B", false),
    a("cinema", "Cinema", &icons::CINEMA, "Ctrl+Shift+C", false),
    a("fullscreen", "Full screen, in cinema", &icons::FULL_SCREEN, "F11", false),
    a("mini", "Miniplayer", &icons::MINI, "Ctrl+Shift+M", false),
    a("settings", "Settings", &icons::SETTINGS, "Ctrl+OemComma", false),
    a("show", "Show or hide Yield", &icons::SHOW, "", false),
    a("offline", "Offline mode", &icons::OFFLINE, "", false),
    a("sooner", "Lyrics a bit sooner", &icons::LEFT, "", false),
    a("later", "Lyrics a bit later", &icons::RIGHT, "", false),
    a("stats", "Stats for nerds", &icons::NUMBERS, "Ctrl+Shift+S", false),
];

/// Keys pressed together. The names saved are .NET's, from the version before this one, so shortcuts carry over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u16,
}

const NAMES: [(u16, &str, &str); 44] = [
    (0x20, "Space", "Space"), (0x25, "Left", "Left"), (0x26, "Up", "Up"), (0x27, "Right", "Right"), (0x28, "Down", "Down"),
    (0x0D, "Return", "Enter"), (0x0D, "Enter", "Enter"), (0x08, "Back", "Backspace"), (0x2E, "Delete", "Delete"), (0x2D, "Insert", "Insert"),
    (0x24, "Home", "Home"), (0x23, "End", "End"), (0x21, "Prior", "Page Up"), (0x21, "PageUp", "Page Up"), (0x22, "Next", "Page Down"), (0x22, "PageDown", "Page Down"),
    (0x09, "Tab", "Tab"), (0x13, "Pause", "Pause"), (0x91, "Scroll", "Scroll"), (0x14, "Capital", "Caps Lock"),
    (0xBC, "OemComma", ","), (0xBE, "OemPeriod", "."), (0xBD, "OemMinus", "-"), (0xBB, "OemPlus", "="), (0xBF, "OemQuestion", "/"), (0xBF, "Oem2", "/"),
    (0xBA, "OemSemicolon", ";"), (0xBA, "Oem1", ";"), (0xDE, "OemQuotes", "'"), (0xDE, "Oem7", "'"), (0xDB, "OemOpenBrackets", "["), (0xDD, "OemCloseBrackets", "]"),
    (0xDD, "Oem6", "]"), (0xDC, "OemPipe", "\\"), (0xDC, "Oem5", "\\"), (0xC0, "OemTilde", "`"), (0xC0, "Oem3", "`"),
    (0x6B, "Add", "Num +"), (0x6D, "Subtract", "Num -"), (0x6A, "Multiply", "Num *"), (0x6F, "Divide", "Num /"), (0x6E, "Decimal", "Num ."),
    (0xB3, "MediaPlayPause", "Play key"), (0xB0, "MediaNextTrack", "Next key"),
];

fn name(vk: u16) -> Option<(String, String)> {
    let both = |s: String| Some((s.clone(), s));
    match vk {
        0x41..=0x5A => both((vk as u8 as char).to_string()),
        0x30..=0x39 => Some((format!("D{}", vk - 0x30), (vk - 0x30).to_string())),
        0x60..=0x69 => Some((format!("NumPad{}", vk - 0x60), format!("Num {}", vk - 0x60))),
        0x70..=0x87 => both(format!("F{}", vk - 0x6F)),
        0xB1 => Some(("MediaPreviousTrack".into(), "Previous key".into())),
        _ => NAMES.iter().find(|n| n.0 == vk).map(|n| (n.1.into(), n.2.into())),
    }
}

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let mut c = Chord::default();
        for part in s.split('+').filter(|p| !p.is_empty()) {
            match part {
                "Ctrl" => c.ctrl = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                "Win" => c.win = true,
                _ => c.vk = NAMES.iter().find(|n| n.1 == part).map(|n| n.0).or_else(|| (1..=0xFE).find(|vk| name(*vk).is_some_and(|n| n.0 == part)))?,
            }
        }
        (c.vk != 0).then_some(c)
    }

    fn parts(&self, key: String) -> Vec<String> {
        let mut out = Vec::new();
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")] {
            if on {
                out.push(name.to_string());
            }
        }
        out.push(key);
        out
    }

    /// As it's saved.
    pub fn saved(&self) -> Option<String> {
        Some(self.parts(name(self.vk)?.0).join("+"))
    }

    /// As it's shown.
    pub fn text(&self) -> String {
        self.parts(name(self.vk).map_or_else(|| format!("{:X}", self.vk), |n| n.1)).iter().map(|k| if k == "Win" && !cfg!(windows) { "Super" } else { t(k) }).collect::<Vec<_>>().join(" + ")
    }

    /// Whether these can be taken from every other app: a letter by itself can't, or nobody could type it any more.
    pub fn fits_everywhere(&self) -> bool {
        self.ctrl || self.alt || self.win || matches!(self.vk, 0x70..=0x87 | 0x60..=0x6F | 0x13 | 0x91 | 0x2D | 0xA6..=0xB7)
    }

    /// Whether these mean something in a box to type in, where they're left alone.
    pub fn is_for_typing(&self) -> bool {
        !self.ctrl && !self.alt && !matches!(self.vk, 0x70..=0x87) || matches!(self.vk, 0x20 | 0x23..=0x28 | 0x08 | 0x2E | 0x0D | 0x41 | 0x43 | 0x56 | 0x58..=0x5A)
    }
}

fn chord(set: &Settings, a: &Action) -> Option<Chord> {
    Chord::parse(set.shortcuts.get(a.id).and_then(|s| s.keys.as_deref()).unwrap_or(a.keys))
}

/// Whether there's something of this name that can have keys.
pub fn known(id: &str) -> bool {
    ALL.iter().any(|a| a.id == id)
}

/// What Settings shows: the keys, whether they work everywhere, and whether that's different from how it came.
pub fn of(set: &Settings, id: &str) -> (Option<String>, bool, bool) {
    let a = ALL.iter().find(|a| a.id == id).unwrap_or(&ALL[0]);
    let own = set.shortcuts.get(id);
    let changed = own.is_some_and(|o| o.everywhere || o.keys.as_deref().is_some_and(|k| k != a.keys));
    (chord(set, a).map(|c| c.text()), own.is_some_and(|o| o.everywhere), changed)
}

/// What these keys do. Ones that somebody picked come first: a newer Yield may have a use of its own for the same keys.
pub fn find(set: &Settings, c: Chord) -> Option<&'static Action> {
    let does = |a: &&Action| chord(set, a) == Some(c);
    let picked = |a: &&Action| set.shortcuts.get(a.id).is_some_and(|s| s.keys.is_some());
    ALL.iter().find(|a| picked(a) && does(a)).or_else(|| ALL.iter().find(does))
}

/// The ones Windows is asked to listen for everywhere, by their place in the list.
pub fn everywhere(set: &Settings) -> Vec<(usize, Chord)> {
    ALL.iter().enumerate().filter(|(_, a)| set.shortcuts.get(a.id).is_some_and(|s| s.everywhere)).filter_map(|(i, a)| Some((i, chord(set, a).filter(Chord::fits_everywhere)?))).collect()
}

impl App {
    /// Keys were pressed while Settings waits for them.
    pub fn record_keys(&mut self, c: Chord) {
        let Some(n) = self.recording.take() else { return };
        // (Delete or Backspace alone: no keys at all.)
        let none = matches!(c.vk, 0x08 | 0x2E) && !c.ctrl && !c.alt && !c.shift;
        let Some(saved) = (if none { Some(String::new()) } else { c.saved() }) else { return };
        if let Some(other) = find(&self.set, c).filter(|o| o.id != ALL[n].id && !none) {
            self.key_problem = Some((n, crate::lang::tf("{0} already does “{1}”", &[&c.text(), &t(other.name)])));
            return;
        }
        self.key_problem = None;
        let e = self.set.shortcuts.entry(ALL[n].id.into()).or_default();
        e.keys = Some(saved);
        self.keys_changed();
    }

    pub fn keys_changed(&mut self) {
        for (i, a) in ALL.iter().enumerate() {
            if self.set.shortcuts.get(a.id).is_some_and(|s| s.everywhere) && chord(&self.set, a).is_some_and(|c| !c.fits_everywhere()) {
                self.key_problem = Some((i, t("These keys alone can't be taken from other apps: add Ctrl or Alt").into()));
            }
        }
        self.save_settings();
        self.actions.push(WindowAction::Keys);
    }

    pub fn run_action(&mut self, id: &str) {
        match id {
            "play" => self.toggle_play(),
            "next" => self.skip(true),
            "previous" => self.previous(),
            "forward" => self.seek((self.position() + 10.0).min(self.now_length().max(0.0))),
            "back" => self.seek((self.position() - 10.0).max(0.0)),
            "louder" => self.set_volume(self.now_volume() + 0.05),
            "quieter" => self.set_volume(self.now_volume() - 0.05),
            "mute" => self.mute(),
            "like" => {
                if let Some(s) = self.now_song() {
                    self.toggle_like(&s);
                }
            }
            "shuffle" => self.toggle_shuffle(),
            "repeat" => self.cycle_repeat(),
            "search" => self.open_search(),
            "lyrics" => {
                (self.set.show_lyrics, self.set.show_queue) = (!self.set.show_lyrics || self.set.show_queue, false);
                self.save_settings();
            }
            "queue" => {
                self.set.show_queue = !self.set.show_queue;
                self.save_settings();
            }
            "sidebar" => crate::sidebar::open_or_close(self),
            "cinema" => self.cinema = !self.cinema,
            "fullscreen" => {
                self.cinema = true;
                self.actions.push(WindowAction::FullScreen);
            }
            "mini" => self.mini = !self.mini,
            "settings" => (self.overlay, self.settings_page) = if self.overlay == Overlay::Settings { (Overlay::None, self.settings_page.clone()) } else { (Overlay::Settings, "you".into()) },
            "show" => self.actions.push(WindowAction::ShowHide),
            "offline" => self.set_offline(!self.set.offline_mode),
            "sooner" => self.shift_lyrics(-0.1),
            "later" => self.shift_lyrics(0.1),
            "stats" => {
                self.set.show_stats = !self.set.show_stats;
                self.save_settings();
            }
            _ => {}
        }
    }
}

const ESCAPE: u16 = 0x1B;

/// What a key does. True if it was for the app, and not to be typed.
pub fn shortcut(app: &mut App, ui: &mut Ui, c: Chord) -> bool {
    if matches!(c.vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
        return false;
    }
    if app.recording.is_some() {
        if c.vk == ESCAPE { app.recording = None } else { app.record_keys(c) }
        return true;
    }
    if c.vk == ESCAPE {
        if app.menu.is_some() {
            app.menu = None;
        } else if app.font_ask.is_some() {
            app.font_ask = None;
        } else if app.overlay != Overlay::None {
            app.leave();
            ui.focus = None;
        } else if ui.focus.is_some() {
            ui.focus = None;
        } else if app.cinema_look {
            app.cinema_look = false;
        } else if app.sound_open {
            app.sound_open = false;
        } else if app.full_screen {
            app.actions.push(WindowAction::FullScreen);
        } else if app.cinema {
            app.cinema = false;
        }
        return true;
    }
    if c.alt && !c.ctrl && matches!(c.vk, 0x25 | 0x27) {
        app.step_view(if c.vk == 0x25 { -1 } else { 1 });
        return true;
    }
    if ui.focus.is_some() && c.is_for_typing() {
        return false;
    }
    match find(&app.set, c) {
        Some(a) => {
            app.run_action(a.id);
            true
        }
        None => false,
    }
}

/// A key that does something in a box to type in, or in a list. (Numbers are Windows' virtual keys, on Linux too.)
pub fn key_of(vk: u16) -> Option<Key> {
    Some(match vk {
        0x08 => Key::Backspace,
        0x2E => Key::Delete,
        0x25 => Key::Left,
        0x27 => Key::Right,
        0x26 => Key::Up,
        0x28 => Key::Down,
        0x24 => Key::Home,
        0x23 => Key::End,
        0x0D => Key::Enter,
        ESCAPE => Key::Escape,
        0x09 => Key::Tab,
        0x7A => Key::F(11),
        0xBC => Key::Char(','),
        0x41..=0x5A => Key::Char((vk as u8 + 32) as char),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_saved_under_their_old_names() {
        for a in ALL.iter().filter(|a| !a.keys.is_empty()) {
            assert_eq!(Chord::parse(a.keys).and_then(|c| c.saved()).as_deref(), Some(a.keys));
        }
        assert_eq!(Chord::parse("Ctrl+OemComma").unwrap().text(), "Ctrl + ,");
        assert_eq!(Chord::parse("Ctrl+Alt+D5").unwrap().text(), "Ctrl + Alt + 5");
        assert!(Chord::parse("").is_none() && Chord::parse("Ctrl").is_none() && Chord::parse("Nonsense").is_none());
    }

    #[test]
    fn picked_keys_win() {
        let c = Chord::parse("Ctrl+B").unwrap();
        let mut set = Settings::default();
        assert_eq!(find(&set, c).map(|a| a.id), Some("sidebar"));
        for id in ["play", "stats"] {
            set.shortcuts = [(id.to_string(), crate::app::Shortcut { keys: Some("Ctrl+B".into()), everywhere: false })].into();
            assert_eq!(find(&set, c).map(|a| a.id), Some(id));
        }
    }

    #[test]
    fn some_keys_stay_for_typing() {
        assert!(Chord::parse("Space").unwrap().is_for_typing());
        assert!(Chord::parse("Ctrl+Left").unwrap().is_for_typing());
        assert!(!Chord::parse("Ctrl+K").unwrap().is_for_typing());
        assert!(!Chord::parse("F11").unwrap().is_for_typing());
        assert!(!Chord::parse("M").unwrap().fits_everywhere());
        assert!(Chord::parse("Ctrl+Alt+M").unwrap().fits_everywhere());
    }
}
