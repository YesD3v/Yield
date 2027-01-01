// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Settings, "Check for problems": everything Yield needs is tried out, one thing after the other. What doesn't work is said
//! in plain words, with a button that fixes it where there is one, and a report to copy for when somebody else has to look.

use crate::app::{App, post};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::{here, t, tf};
use crate::net::{self, Error};
use crate::settings::Rows;
use crate::speakers::{self, Output};
use crate::ui::{Ui, ease_out, id};
use crate::yt::YT;
use crate::{marks, place, store, update, ytm};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum How {
    #[default]
    Waits,
    Busy,
    Good,
    /// It works, but not all of it, or not as well as it could.
    Odd,
    Bad,
}

/// What a button does about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fix {
    GoOnline,
    Connection,
    Devices,
    SystemDevice,
    Louder,
    Storage,
    Update,
}

impl Fix {
    fn words(self) -> &'static str {
        match self {
            Fix::GoOnline => "Turn it off",
            Fix::Connection => "Connection",
            Fix::Devices => "Sound settings",
            Fix::SystemDevice => "Use the default one",
            Fix::Louder => "Turn it up",
            Fix::Storage => "Storage",
            Fix::Update => "Update",
        }
    }
}

#[derive(Clone, Default)]
struct Found {
    how: How,
    words: String,
    fix: Option<Fix>,
    /// For the report, in English: what somebody who knows Yield wants to know.
    more: String,
}

fn found(how: How, words: impl Into<String>, fix: Option<Fix>, more: impl Into<String>) -> Found {
    Found { how, words: words.into(), fix, more: more.into() }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Internet,
    YouTube,
    Songs,
    Sound,
    Graphics,
    Disk,
    Version,
}

const ALL: [(What, &str, &Icon); 7] = [
    (What::Internet, "Internet", &icons::GLOBE),
    (What::YouTube, "YouTube", &icons::SEARCH),
    (What::Songs, "Playing songs", &icons::PLAY),
    (What::Sound, "Speakers and headphones", &icons::SPEAKER),
    (What::Graphics, "Graphics", &icons::CINEMA),
    (What::Disk, "Storage", &icons::STORAGE),
    (What::Version, "Yield's version", &icons::DOWNLOAD),
];

#[derive(Default)]
pub struct Check {
    /// (Goes up with every time it's done, so an old answer isn't taken for a new one.)
    number: u64,
    all: Vec<Found>,
    at: Option<Instant>,
}

impl Check {
    fn busy(&self) -> bool {
        self.all.iter().any(|f| matches!(f.how, How::Waits | How::Busy))
    }

    fn worst(&self) -> How {
        [How::Bad, How::Odd].into_iter().find(|h| self.all.iter().any(|f| f.how == *h)).unwrap_or(How::Good)
    }
}

fn ms(since: Instant) -> u128 {
    since.elapsed().as_millis()
}

fn internet() -> Found {
    if net::is_offline() {
        return found(How::Bad, t("Offline mode is on, so Yield doesn't go online at all"), Some(Fix::GoOnline), "offline mode");
    }
    let since = Instant::now();
    // (Two places that have nothing to do with each other: either of them is enough.)
    for url in ["https://www.gstatic.com/generate_204", "https://api.github.com/zen"] {
        match net::get_bytes(url, &[]) {
            Ok(_) | Err(Error::Status(_)) => {
                let took = ms(since);
                return if took > 2500 {
                    found(How::Odd, t("It works, but it's slow right now. Songs may take a while to start"), None, format!("{took} ms"))
                } else {
                    found(How::Good, t("Connected"), None, format!("{took} ms"))
                };
            }
            Err(_) => {}
        }
    }
    found(How::Bad, t("Yield can't get to the internet. Look at your connection, or at a firewall or proxy that's in the way"), Some(Fix::Connection), "nobody answers")
}

fn refused(rest: Option<Duration>) -> String {
    match rest.map(|r| r.as_secs().div_ceil(60).max(1)) {
        Some(1) => t("YouTube is turning this connection away. It usually passes by itself: Yield tries again in a minute").into(),
        Some(n) => tf("YouTube is turning this connection away. It usually passes by itself: Yield tries again in {0} minutes", &[&n]),
        None => t("YouTube is turning this connection away. That happens with a VPN or after very many requests, and usually passes by itself").into(),
    }
}

/// Asks for a song, the way the search does. Returns a video to try playing.
fn youtube() -> (Found, Option<String>) {
    if let Some(r) = YT.rests() {
        return (found(How::Odd, refused(Some(r)), Some(Fix::Connection), format!("rests for {} s", r.as_secs())), None);
    }
    let since = Instant::now();
    match ytm::search_songs("Blinding Lights") {
        Ok(s) if !s.is_empty() => {
            let one = s.iter().find_map(|s| s.youtube_id.clone());
            (found(How::Good, tf("It answers, after {0} ms", &[&ms(since)]), None, format!("{} ms", ms(since))), one)
        }
        Ok(_) => (found(How::Odd, t("It answers, but finds nothing. Maybe it changed something: look for an update of Yield"), Some(Fix::Update), "an empty answer"), None),
        Err(e) => (match e.silent() {
            net::Silent::Limited => found(How::Odd, refused(YT.rests()), Some(Fix::Connection), e.to_string()),
            _ => found(How::Bad, t("YouTube doesn't answer"), Some(Fix::Connection), e.to_string()),
        }, None),
    }
}

fn songs(video: Option<String>) -> Found {
    let Some(v) = video else {
        return found(How::Odd, t("Can't be tried without YouTube. Downloaded songs and your own files still play"), None, "not tried");
    };
    let since = Instant::now();
    match YT.try_out(&v) {
        Ok(what) => found(How::Good, t("Songs come in"), None, format!("{what}, {} ms", ms(since))),
        Err(e @ (Error::Refused(_) | Error::Status(403 | 429))) => found(How::Bad, refused(YT.rests()), Some(Fix::Connection), e.to_string()),
        Err(e) => found(How::Bad, e.plain().map_or_else(|| t("YouTube gave no song").to_string(), |p| t(p).to_string()), Some(Fix::Update), e.to_string()),
    }
}

fn sound(picked: Option<(String, String)>, volume: f64) -> Found {
    let all = speakers::outputs();
    if all.is_empty() {
        return found(How::Bad, t("There are no speakers or headphones"), Some(Fix::Devices), "no outputs");
    }
    if let Some((_, name)) = picked.as_ref().filter(|p| !all.iter().any(|a| a.0 == p.0)) {
        return found(How::Odd, tf("“{0}” isn't connected, so Yield plays on the default device", &[name]), Some(Fix::SystemDevice), "the picked output is gone");
    }
    let want = picked.as_ref().map(|p| p.0.as_str());
    let name = want.map(String::from).or_else(speakers::default_id).and_then(|i| all.iter().find(|a| a.0 == i).map(|a| a.1.clone())).unwrap_or_default();
    speakers::ready_thread();
    match Output::open(want, 48000) {
        Err(e) => found(How::Bad, tf("“{0}” doesn't take any sound. Another app may have it all to itself", &[&name]), Some(Fix::Devices), e),
        Ok(_) if volume < 0.005 => found(How::Odd, t("Yield's volume is at 0"), Some(Fix::Louder), "volume 0"),
        Ok(_) => found(How::Good, name, None, format!("{} outputs", all.len())),
    }
}

fn disk() -> Found {
    if !place::writes() {
        return found(How::Bad, t("Yield can't write to its folder, so nothing you change stays. Is another program guarding it?"), Some(Fix::Storage), "can't write");
    }
    match place::left() {
        Some(free) if free < 500 << 20 => found(How::Odd, tf("Only {0} MB are free on this disk. Songs can't be kept or downloaded", &[&(free >> 20)]), Some(Fix::Storage), format!("{} MB free", free >> 20)),
        Some(free) => found(How::Good, tf("{0} GB are free", &[&(free >> 30)]), None, format!("{} GB free", free >> 30)),
        None => found(How::Good, t("Yield can write to its folder"), None, ""),
    }
}

impl App {
    pub fn check_everything(&mut self, graphics: (String, bool)) {
        let me = &mut self.check;
        me.number += 1;
        (me.all, me.at) = (vec![Found::default(); ALL.len()], Some(Instant::now()));
        let number = me.number;
        let picked = self.set.output_device.clone().zip(Some(self.set.output_name.clone().unwrap_or_default()));
        let (volume, newer) = (self.set.volume, self.update.info.as_ref().filter(|_| self.has_update()).map(|i| i.title.clone()));
        std::thread::spawn(move || {
            let say = |what: What, f: Found| post(move |app: &mut App| {
                let n = ALL.iter().position(|a| a.0 == what).unwrap();
                if app.check.number == number {
                    app.check.all[n] = f;
                }
            });
            let mut video = None;
            for (what, ..) in ALL {
                say(what, found(How::Busy, "", None, ""));
                let since = Instant::now();
                let f = match what {
                    What::Internet => internet(),
                    What::YouTube => {
                        let (f, v) = youtube();
                        video = v;
                        f
                    }
                    What::Songs => songs(video.take()),
                    What::Sound => sound(picked.clone(), volume),
                    What::Graphics if graphics.1 => found(How::Odd, t(here("There's no working graphics driver, so the processor does all the drawing. Windows Update or the maker of your graphics card has one", "There's no working graphics driver, so the processor does all the drawing")), None, format!("{}, drawn by the processor", graphics.0)),
                    What::Graphics => found(How::Good, if graphics.0.is_empty() { t("The graphics card draws").to_string() } else { graphics.0.clone() }, None, graphics.0.clone()),
                    What::Disk => disk(),
                    What::Version => match &newer {
                        Some(n) => found(How::Odd, tf("{0} is out, and this is {1}", &[n, &update::VERSION]), Some(Fix::Update), format!("{n} is out")),
                        None => found(How::Good, tf("{0} is the newest one Yield knows of", &[&update::VERSION]), None, ""),
                    },
                };
                // (One after the other, slow enough to be read.)
                std::thread::sleep(Duration::from_millis(260).saturating_sub(since.elapsed()));
                say(what, f);
            }
        });
    }

    fn fix(&mut self, f: Fix, graphics: (String, bool)) {
        match f {
            Fix::GoOnline => {
                self.set.offline_mode = false;
                net::OFFLINE.store(false, std::sync::atomic::Ordering::Relaxed);
                self.save_settings();
                net::doubt();
            }
            Fix::Connection => return self.settings_page = "connection".into(),
            Fix::Storage => return self.settings_page = "storage".into(),
            Fix::Devices if cfg!(windows) => return crate::win::open("ms-settings:sound"),
            Fix::Devices => return self.settings_page = "playback".into(),
            Fix::SystemDevice => {
                (self.set.output_device, self.set.output_name) = (None, None);
                self.other_output();
            }
            Fix::Louder => self.set_volume(0.5),
            Fix::Update => {
                if self.has_update() { self.show_update() } else { self.look_for_update(true) }
                return;
            }
        }
        self.check_everything(graphics);
    }

    /// What can be passed on: no songs, no accounts, no folders, no addresses.
    pub fn report(&self) -> String {
        let mut out = format!("Yield {} on {}\n", update::VERSION, system());
        for ((_, name, _), f) in ALL.iter().zip(&self.check.all) {
            let how = match f.how { How::Good => "fine", How::Odd => "odd", How::Bad => "broken", _ => "not done" };
            out += &format!("{name}: {how}{}\n", if f.more.is_empty() { String::new() } else { format!(" ({})", plain(&f.more)) });
        }
        let on = |b: bool| if b { "on" } else { "off" };
        let s = &self.set;
        out += &format!("Connection: {}. Quality: {}. Lossless: {}. Crossfade: {} s. Look: {}. Language: {}. Memory: {:.1} MB\n", s.proxy_mode, s.audio_quality, on(s.lossless), s.crossfade, s.look, s.language, crate::memory::private() as f64 / 1_048_576.0);
        out + &store::now_iso()
    }

    /// For pictures.
    pub fn pretend_check(&mut self, bad: bool) {
        self.check.number += 1;
        self.check.at = Some(Instant::now());
        self.check.all = ALL.iter().map(|(what, ..)| match what {
            What::Internet => found(How::Good, t("Connected"), None, "48 ms"),
            What::YouTube if bad => found(How::Odd, refused(Some(Duration::from_secs(230))), Some(Fix::Connection), "rests for 230 s"),
            What::YouTube => found(How::Good, tf("It answers, after {0} ms", &[&212]), None, "212 ms"),
            What::Songs if bad => songs(None),
            What::Songs => found(How::Good, t("Songs come in"), None, "opus"),
            What::Sound if bad => found(How::Bad, t("There are no speakers or headphones"), Some(Fix::Devices), "no outputs"),
            What::Sound => found(How::Good, "Headphones", None, "2 outputs"),
            What::Graphics => found(How::Good, "NVIDIA GeForce RTX 4070", None, ""),
            What::Disk => found(How::Good, tf("{0} GB are free", &[&212]), None, ""),
            What::Version => found(How::Good, tf("{0} is the newest one Yield knows of", &[&update::VERSION]), None, ""),
        }).collect();
    }
}

/// Addresses and folders don't belong in there: an error may have them in it.
fn plain(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().map(|w| {
        let odd = w.contains("://") || w.contains('\\') || w.matches('/').count() > 1 || w.matches('.').count() == 3 && w.chars().all(|c| c.is_ascii_digit() || ".:,()".contains(c));
        if odd { "…" } else { w }
    }).collect();
    words.join(" ").chars().take(200).collect()
}

#[cfg(windows)]
fn system() -> String {
    use windows::Win32::System::Registry::*;
    use windows::core::{HSTRING, w};
    let ask = |name: &str| unsafe {
        let (mut b, mut n) = ([0u16; 64], 128u32);
        RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
    };
    // (Windows 11 still calls itself 10 there. Its builds start at 22000.)
    let build = ask("CurrentBuild").unwrap_or_default();
    format!("Windows {} ({} {build})", if build.parse::<u32>().is_ok_and(|b| b >= 22000) { 11 } else { 10 }, ask("DisplayVersion").unwrap_or_default())
}

#[cfg(unix)]
fn system() -> String {
    let all = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = all.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map_or("Linux".into(), |n| n.trim_matches('"').to_string());
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    format!("{name} ({} {})", get("XDG_CURRENT_DESKTOP"), get("XDG_SESSION_TYPE"))
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let p = ui.p;
    if app.check.all.is_empty() {
        app.check_everything(ui.g.card());
    }
    let (busy, worst) = (app.check.busy(), app.check.worst());
    let (good, odd, bad) = (Color::hex(if p.light { 0xFF1F9D55 } else { 0xFF5BD68A }), Color::hex(if p.light { 0xFFB7791F } else { 0xFFF2B84B }), Color::hex(if p.light { 0xFFD92C3C } else { 0xFFFF6B7A }));
    r.card(ui);
    let (title, about) = match worst {
        _ if busy => ("Checking…", "This takes a few seconds"),
        How::Bad => ("Something doesn't work", "What it is and what helps is said below"),
        How::Odd => ("Almost everything works", "What could be better is said below"),
        _ => ("Everything works", "If something is still wrong, the report helps whoever looks at it"),
    };
    let words = t("Check again");
    let w = ui.small_width(words, true);
    let (right, mid) = r.row(ui, &icons::CHECKS, title, about, w + 12.0);
    if busy {
        ui.off = true;
    }
    if ui.small(id("check again"), words, Some(&icons::AGAIN), rect(right - w, mid - 18.0, w, 36.0), false, false) {
        app.check_everything(ui.g.card());
    }
    ui.off = false;

    r.card(ui);
    let all = app.check.all.clone();
    for (n, ((what, name, icon), f)) in ALL.iter().zip(&all).enumerate() {
        let button = f.fix.map(|x| t(x.words()));
        let w = button.map_or(0.0, |b| ui.small_width(b, false));
        let (right, mid) = r.row(ui, icon, name, &f.words, 34.0 + if w > 0.0 { w + 14.0 } else { 0.0 });
        let place = rect(right - 24.0, mid - 12.0, 24.0, 24.0);
        let k = id(("check", n));
        let (since, _) = ui.since(k, f.how as u64);
        let came = ease_out((since as f32 / 0.32).clamp(0.0, 1.0));
        if came < 1.0 {
            ui.busy = true;
        }
        let c = match f.how { How::Good => good, How::Odd => odd, _ => bad };
        match f.how {
            How::Waits => ui.g.circle(place.mid().0, mid, 3.0, p.rail),
            How::Busy => ui.spinner(place.mid().0, mid, 8.0, p.subtle),
            _ => {
                ui.g.circle(place.mid().0, mid, 11.0 * (0.6 + 0.4 * came), c.fade(0.18 * came));
                match f.how {
                    How::Good => marks::check(&mut ui.g, place, 13.0, came, c),
                    How::Bad => marks::cross(&mut ui.g, place, 12.0, came, c),
                    // (An exclamation mark.)
                    _ => {
                        ui.g.fill(rect(place.mid().0 - 1.1, mid - 6.0, 2.2, 7.5 * came), 1.1, c);
                        ui.g.circle(place.mid().0, mid + 4.6, 1.4, c.fade(came));
                    }
                }
            }
        }
        if let (Some(b), Some(x)) = (button, f.fix) {
            if ui.small(id(("fix", *what as u8)), b, None, rect(right - 38.0 - w, mid - 17.0, w, 34.0), false, false) {
                let card = ui.g.card();
                app.fix(x, card);
            }
        }
    }

    r.card(ui);
    if r.only(ui, !busy).button(ui, &icons::DOCS, "Report", "What was found, as text for whoever helps you. Your songs, accounts, folders and addresses aren't in it", (None, "Copy")) {
        crate::win::copy(&app.report());
        app.done(t("Report copied"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_tells_nothing_private() {
        assert_eq!(plain("io: C:\\Users\\somebody\\AppData broke at https://a.b/c?key=1 from 192.168.0.7:8080, code 403"), "io: … broke at … from … code 403");
        assert_eq!(plain("HTTP 403 and/or 429"), "HTTP 403 and/or 429");
        assert!(system().len() > 5, "{}", system());
    }

    #[test]
    fn the_worst_of_it_is_said() {
        let all = |h: &[How]| Check { all: h.iter().map(|h| found(*h, "", None, "")).collect(), ..Default::default() };
        assert_eq!(all(&[How::Good, How::Odd, How::Bad]).worst(), How::Bad);
        assert_eq!(all(&[How::Good, How::Odd]).worst(), How::Odd);
        assert_eq!(all(&[How::Good; 3]).worst(), How::Good);
        assert!(all(&[How::Good, How::Waits]).busy() && !all(&[How::Good, How::Bad]).busy());
    }
}
