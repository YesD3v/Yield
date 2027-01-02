// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Everything Yield knows about somebody, taken along to another device of theirs: over the Wi-Fi (nearby.rs), or as a file.
//!
//! It's one piece of JSON, the same for a PC and a phone, made of what both keep in their own files. Songs themselves aren't in
//! it, only which ones they are; nor what belongs to a device: its windows, speakers, folders and how it gets to the internet.
//! Where it arrives, nothing is taken away: what's new is added to what's there.

use crate::app::{App, Settings, SongPref, Stats, View, WindowAction, spawn};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::{t, tf};
use crate::model::*;
use crate::nearby::{self, Broke, Device, Event, Net, Talk, Who};
use crate::releases::Followed;
use crate::settings::Rows;
use crate::ui::{Ui, id};
use crate::{config, hash, links, store, taste};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const FORMAT: &str = "yield-data";
/// Pictures of playlists that are files here go along if they aren't larger than this, and as many as fit in that.
const PICTURE: u64 = 3 << 20;
const PICTURES: usize = 24 << 20;

pub fn me() -> Who {
    #[cfg(windows)]
    let (name, system) = (std::env::var("COMPUTERNAME").unwrap_or_default(), "windows");
    #[cfg(not(windows))]
    let (name, system) = (std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim().to_string(), "linux");
    Who { name: if name.is_empty() { "Yield".into() } else { name }, system: system.into() }
}

// ---------------------------------------------------------------- what's in it

/// What there can be in a package, as it's called there and on the screen.
const KINDS: [(&str, &str); 6] = [("liked", "Liked songs"), ("playlists", "Playlists"), ("saved", "Saved albums and playlists"), ("following", "Artists you follow"), ("history", "Plays in your history"), ("settings", "Settings and look")];

type Counts = Vec<(&'static str, usize)>;

/// How much of what there is. (`v` is what the other one says about it.)
fn counts(v: &Value) -> Counts {
    KINDS.iter().filter_map(|(key, name)| Some((*name, v[*key].as_u64().filter(|n| *n > 0)? as usize))).collect()
}

/// The same for a whole package.
fn about(v: &Value) -> Value {
    let n = |v: &Value| v.as_array().map_or(0, Vec::len);
    json!({
        "liked": n(&v["library"]["liked"]), "playlists": n(&v["library"]["playlists"]), "saved": n(&v["library"]["saved"]), "following": n(&v["library"]["following"]),
        "history": n(&v["listening"]["history"]), "settings": u8::from(v["settings"].as_object().is_some_and(|s| !s.is_empty())),
    })
}

/// Every part of a list that can be read. (One odd song doesn't take the others with it.)
pub fn each<T: DeserializeOwned>(v: &Value) -> Vec<T> {
    v.as_array().into_iter().flatten().filter_map(|x| serde_json::from_value(x.clone()).ok()).collect()
}

fn named<T: DeserializeOwned>(v: &Value) -> HashMap<String, T> {
    v.as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), serde_json::from_value(x.clone()).ok()?))).collect()
}

/// Whether a file a song was played from over there is here, too. (Only this device's own drives are looked at: a path can
/// also lead to somebody's server.)
fn is_here(path: &str) -> bool {
    let own = if cfg!(windows) { matches!(path.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic()) } else { path.starts_with('/') };
    own && Path::new(path).exists()
}

/// A picture's address, if it's one that works everywhere.
pub fn picture(url: Option<String>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") || u.starts_with("http://") || crate::images::is_drawn(u))
}

/// Songs as they came. One that was a file over there is looked for like any other, unless that file is here too.
pub fn songs(v: &Value) -> Vec<Song> {
    // (One that Spotify took down has no name any more, but still its place in a list.)
    each::<Track>(v).into_iter().filter(|s| !s.title.trim().is_empty() || s.spotify_id.is_some()).map(|s| {
        Arc::new(Track { image_url: picture(s.image_url), local_path: s.local_path.filter(|p| is_here(p)), ..s })
    }).collect()
}

/// One of them.
pub fn song(v: &Value) -> Option<Song> {
    songs(&json!([v])).pop()
}

/// Adds the songs that aren't there yet, after the ones that are. Returns how many those were.
fn add_songs(mine: &mut Vec<Song>, theirs: Vec<Song>) -> usize {
    let (mut have, before): (HashSet<String>, usize) = (mine.iter().map(|s| s.key()).collect(), mine.len());
    mine.extend(theirs.into_iter().filter(|s| have.insert(s.key())));
    mine.len() - before
}

/// How many playlists are new, or have new songs.
fn add_playlists(mine: &mut Vec<UserPlaylist>, theirs: Vec<UserPlaylist>) -> usize {
    theirs.into_iter().filter(|p| !p.id.is_empty()).filter_map(|p| match mine.iter_mut().find(|m| m.id == p.id) {
        Some(m) => (add_songs(&mut m.tracks, p.tracks) > 0).then_some(()),
        None => {
            mine.push(p);
            Some(())
        }
    }).count()
}

/// The latest first, as many as are kept.
pub fn add_history(mine: &mut Vec<Listen>, theirs: Vec<Listen>) -> usize {
    let mut have: HashSet<(String, String)> = mine.iter().map(|l| (l.key.clone(), l.at_utc.clone())).collect();
    let before = mine.len();
    mine.extend(theirs.into_iter().filter(|l| !l.at_utc.is_empty() && have.insert((l.key.clone(), l.at_utc.clone()))));
    let new = mine.len() - before;
    mine.sort_by(|a, b| b.at_utc.cmp(&a.at_utc));
    mine.truncate(2000);
    new
}

/// What isn't known yet.
fn add_all<T>(mine: &mut HashMap<String, T>, theirs: HashMap<String, T>) {
    theirs.into_iter().for_each(|(k, v)| { mine.entry(k).or_insert(v); });
}

/// Everything as it was before something was added, to put it back.
struct Before {
    at: String,
    liked: Vec<Song>,
    playlists: Vec<UserPlaylist>,
    imported: HashMap<String, Vec<Song>>,
    listening: Vec<Listen>,
    stats: Stats,
    following: Vec<Followed>,
    prefs: HashMap<String, SongPref>,
    not_interested: Value,
    configs: config::Configs,
    set: Settings,
}

// ---------------------------------------------------------------- where it stands

#[derive(Clone, Default)]
enum Step {
    #[default]
    Rest,
    /// This one sends: it looks, one is picked, both show the number, and off it goes.
    Looking(Vec<Device>),
    Picked(Who),
    Met(Who, String),
    Sending(Who, f32),
    Sent(Who),
    /// This one receives.
    Waiting,
    Asked(Who, String, Counts),
    Getting(Who, f32),
    /// A file was opened: what's in it, and when it was made.
    File(Who, String, Counts, Arc<Value>),
    /// It's all here: what of it was new.
    Here(Counts),
    Failed(String),
}

#[derive(Default)]
pub struct Carry {
    step: Step,
    talk: Option<Arc<Talk>>,
    number: u64,
    /// The settings and the look aren't wanted, only the music.
    only_music: bool,
    before: Option<Box<Before>>,
    since: Option<Instant>,
}

impl App {
    /// Everything there is to take along.
    pub fn package(&self) -> Value {
        let mut pictures = Map::new();
        let mut room = PICTURES;
        for path in self.playlists.iter().filter_map(|p| p.cover_path.as_ref()).chain(&self.set.mix_image).filter(|c| !crate::images::is_drawn(c)) {
            if let Some(b) = std::fs::metadata(path).ok().filter(|m| m.len() <= PICTURE).and_then(|_| std::fs::read(path).ok()).filter(|b| b.len() <= room) {
                room -= b.len();
                pictures.insert(path.clone(), hash::base64url(&b).into());
            }
        }
        let set = self.usual_settings();
        let file = |name: &str| store::load::<Value>(name);
        json!({
            "format": FORMAT, "version": 1, "made": store::now_iso(),
            "from": { "name": me().name, "system": me().system, "yield": crate::update::VERSION },
            "library": {
                "liked": self.liked, "playlists": self.playlists, "saved": self.set.saved_collections, "tracks": self.imported,
                "pinned": self.set.pinned_library, "away": self.set.hidden_albums, "order": self.set.library_custom, "following": self.releases.artists,
            },
            "listening": { "history": self.listening, "stats": self.stats, "not_interested": taste::all() },
            "songs": { "own": self.prefs, "picked": file("picked.json"), "matches": file("matches-v4.json"), "loudness": file("loudness.json"), "covers": *links::COVERS.lock().unwrap() },
            "settings": config::to_take(&set), "config": config::whole(&set), "configs": self.configs, "icons": config::icons_of(&set),
            "mix": set.mix_own.then_some(&set.mix_image), "pictures": pictures,
        })
    }

    /// Adds a package to what's here. Returns what of it was new.
    fn unpack(&mut self, v: &Value, with_settings: bool) -> Counts {
        let (lib, heard, own) = (&v["library"], &v["listening"], &v["songs"]);
        let mut new = Map::new();
        new.insert("liked".into(), add_songs(&mut self.liked, songs(&lib["liked"])).into());
        self.liked_keys = self.liked.iter().map(|s| s.key()).collect();
        store::save("liked.json", &self.liked);

        let pictures: HashMap<String, String> = named(&v["pictures"]);
        let theirs = each::<UserPlaylist>(&lib["playlists"]).into_iter().map(|mut p| {
            p.tracks = songs(&json!(p.tracks));
            // Its own picture becomes a file here. (Without one it has the picture of its first song.)
            p.cover_path = p.cover_path.and_then(|c| if crate::images::is_drawn(&c) { Some(c) } else { keep_picture(pictures.get(&c)?) });
            p.cover_url = picture(p.cover_url);
            p
        }).collect();
        new.insert("playlists".into(), add_playlists(&mut self.playlists, theirs).into());
        self.save_playlists();

        let have: HashSet<String> = self.set.saved_collections.iter().map(|c| c.id.clone()).collect();
        let saved: Vec<Collection> = each::<Collection>(&lib["saved"]).into_iter().filter(|c| !c.id.is_empty() && !have.contains(&c.id)).map(|c| Collection { image_url: picture(c.image_url), ..c }).collect();
        new.insert("saved".into(), saved.len().into());
        self.set.saved_collections.extend(saved);
        for (id, list) in lib["tracks"].as_object().into_iter().flatten() {
            let list = songs(list);
            if self.imported.get(id).is_none_or(|l| l.len() < list.len()) {
                self.imported.insert(id.clone(), list);
            }
        }
        store::save("library-tracks.json", &self.imported);
        for (mine, theirs) in [(&mut self.set.pinned_library, &lib["pinned"]), (&mut self.set.hidden_albums, &lib["away"]), (&mut self.set.library_custom, &lib["order"])] {
            let more: Vec<String> = each::<String>(theirs).into_iter().filter(|k| !mine.contains(k)).collect();
            mine.extend(more);
        }

        let have: HashSet<String> = self.releases.artists.iter().map(|a| a.id.clone()).collect();
        let more: Vec<Followed> = each::<Followed>(&lib["following"]).into_iter().filter(|a| !a.id.is_empty() && !have.contains(&a.id)).map(|a| Followed { image_url: picture(a.image_url), ..a }).collect();
        new.insert("following".into(), more.iter().filter(|a| a.is_chosen).count().into());
        self.releases.artists.extend(more);
        store::save("releases.json", &self.releases);

        let heard_there = each::<Listen>(&heard["history"]).into_iter().map(|l| Listen { image_url: picture(l.image_url), ..l }).collect();
        new.insert("history".into(), add_history(&mut self.listening, heard_there).into());
        store::save("listening.json", &self.listening);
        // (The larger of the two: the same package can come twice.)
        if let Ok(s) = serde_json::from_value::<Stats>(heard["stats"].clone()) {
            let mine = &mut self.stats;
            (mine.seconds, mine.plays) = (mine.seconds.max(s.seconds), mine.plays.max(s.plays));
            if mine.since.is_empty() || !s.since.is_empty() && s.since < mine.since {
                mine.since = s.since;
            }
            mine.songs.extend(s.songs);
            store::save("listening-stats.json", &self.stats);
        }
        taste::bring(&heard["not_interested"]);

        add_all(&mut self.prefs, named::<SongPref>(&own["own"]));
        store::save("songs.json", &self.prefs);
        crate::yt::YT.learn(named(&own["matches"]), named(&own["picked"]), named(&own["loudness"]));
        add_all(&mut links::COVERS.lock().unwrap(), named::<String>(&own["covers"]).into_iter().filter(|c| c.1.starts_with("https://")).collect());
        links::save_covers();

        if with_settings {
            self.configs_from(&v["configs"]);
            let mut set = config::taken(&self.usual_settings(), &v["settings"], &v["config"], &v["icons"]);
            if let Some(mine) = v["mix"].as_str().and_then(|m| if crate::images::is_drawn(m) { Some(m.to_string()) } else { keep_picture(pictures.get(m)?) }) {
                (set.mix_own, set.mix_image) = (true, Some(mine));
            }
            let words = |s: &Settings| serde_json::to_string(&json!([config::to_take(s), config::whole(s)["settings"]])).unwrap_or_default();
            new.insert("settings".into(), u8::from(words(&set) != words(&self.usual_settings())).into());
            let language = set.language.clone();
            self.take_settings(set);
            crate::lang::set(&language);
            crate::fonts::say_missing(self);
        }
        self.save_settings();
        self.library_is_new();
        counts(&Value::Object(new))
    }

    /// Whatever was worked out from the library is worked out again.
    fn library_is_new(&mut self) {
        self.build_home_from(crate::app::dice());
        if matches!(self.view(), View::Library | View::Liked | View::Mine(_) | View::Kept(_)) {
            self.load_view(false);
        }
    }

    fn put_back(&mut self) {
        let Some(b) = self.carry.before.take() else { return };
        // (What was played since then stays.)
        let mut listening: Vec<Listen> = std::mem::take(&mut self.listening).into_iter().filter(|l| l.at_utc > b.at).collect();
        listening.extend(b.listening);
        (self.liked, self.playlists, self.imported, self.listening) = (b.liked, b.playlists, b.imported, listening);
        (self.stats, self.releases.artists, self.prefs, self.configs) = (b.stats, b.following, b.prefs, b.configs);
        self.liked_keys = self.liked.iter().map(|s| s.key()).collect();
        store::save("liked.json", &self.liked);
        self.save_playlists();
        store::save("library-tracks.json", &self.imported);
        store::save("listening.json", &self.listening);
        store::save("listening-stats.json", &self.stats);
        store::save("releases.json", &self.releases);
        store::save("songs.json", &self.prefs);
        taste::put_back(b.not_interested);
        self.configs_changed();
        let language = b.set.language.clone();
        self.take_settings(b.set);
        crate::lang::set(&language);
        self.save_settings();
        self.library_is_new();
        self.carry.step = Step::Rest;
        self.done(t("Everything is back how it was"));
    }

    /// A package came, and somebody here said yes to it.
    fn take_in(&mut self, v: &Value) {
        // (On the disk too: whatever goes wrong, it's not lost. It can be opened like any other.)
        store::save("before-moving.json", &self.package());
        self.carry.before = Some(Box::new(Before {
            at: store::now_iso(),
            liked: self.liked.clone(),
            playlists: self.playlists.clone(),
            imported: self.imported.clone(),
            listening: self.listening.clone(),
            stats: self.stats.clone(),
            following: self.releases.artists.clone(),
            prefs: self.prefs.clone(),
            not_interested: taste::all(),
            configs: self.configs.clone(),
            set: self.usual_settings(),
        }));
        let new = self.unpack(v, !self.carry.only_music);
        self.carry.step = Step::Here(new);
        self.done(t("Everything is here"));
    }

    // ---------------------------------------------------------------- over the Wi-Fi

    fn carry_begin(&mut self, step: Step) -> u64 {
        self.carry_stop();
        self.carry.number += 1;
        (self.carry.step, self.carry.since) = (step, Some(Instant::now()));
        self.carry.number
    }

    /// Whoever looks or waits stops that.
    fn carry_stop(&mut self) {
        if let Some(t) = self.carry.talk.take() {
            t.stop();
        }
        self.carry.number += 1;
        self.carry.step = Step::Rest;
    }

    fn carry_send(&mut self) {
        let n = self.carry_begin(Step::Looking(vec![]));
        let package = self.package();
        let about = about(&package);
        let Ok(bytes) = serde_json::to_vec(&package) else { return };
        self.carry.talk = Some(nearby::send(Net::real(), me(), about, bytes, move |e| crate::app::post(move |app| app.carry_says(n, e))));
    }

    fn carry_receive(&mut self) {
        let n = self.carry_begin(Step::Waiting);
        self.carry.talk = Some(nearby::receive(Net::real(), me(), move |e| crate::app::post(move |app| app.carry_says(n, e))));
    }

    fn carry_pick(&mut self, d: Device) {
        if let Some(t) = &self.carry.talk {
            t.pick(d.clone());
        }
        self.carry.step = Step::Picked(d.who);
    }

    /// Yes or no to what's asked: whether it may come, whether a file is taken over, and whether that stays.
    fn carry_answer(&mut self, yes: bool) {
        match self.carry.step.clone() {
            Step::Asked(w, ..) => {
                if let Some(t) = &self.carry.talk {
                    t.answer(yes);
                }
                self.carry.step = if yes { Step::Getting(w, 0.0) } else { Step::Waiting };
            }
            Step::File(.., v) if yes => self.take_in(&v),
            Step::Here(_) if !yes => self.put_back(),
            _ => (self.carry.step, self.carry.before) = (Step::Rest, None),
        }
    }

    fn carry_says(&mut self, n: u64, e: Event) {
        if n != self.carry.number {
            return;
        }
        let who = match &self.carry.step {
            Step::Picked(w) | Step::Met(w, _) | Step::Sending(w, _) | Step::Asked(w, ..) | Step::Getting(w, _) => w.clone(),
            _ => Who::default(),
        };
        self.carry.step = match (e, &self.carry.step) {
            (Event::Found(all), Step::Looking(_)) => Step::Looking(all),
            (Event::Met(w, number, _), Step::Picked(_)) => Step::Met(w, number),
            (Event::Met(w, number, about), _) => Step::Asked(w, number, counts(&about)),
            (Event::Allowed, _) => Step::Sending(who, 0.0),
            (Event::Part(p), Step::Getting(..)) => Step::Getting(who, p),
            (Event::Part(p), _) => Step::Sending(who, p),
            (Event::Sent, _) => {
                self.carry.talk = None;
                self.done(&tf("Everything is on {0} now", &[&who.name]));
                Step::Sent(who)
            }
            (Event::Got(bytes), _) => {
                self.carry.talk = None;
                match serde_json::from_slice::<Value>(&bytes).ok().filter(|v| v["format"] == FORMAT) {
                    Some(v) => return self.take_in(&v),
                    None => Step::Failed(t("What came couldn't be read").into()),
                }
            }
            (Event::Failed(why), _) => {
                self.carry.talk = None;
                Step::Failed(match why {
                    Broke::No => tf("{0} said no", &[&who.name]),
                    Broke::Gone if who.name.is_empty() => t("The other device went away").into(),
                    Broke::Gone => tf("{0} went away or can't be reached", &[&who.name]),
                    Broke::Other => t("The two didn't understand each other. Is Yield up to date on both?").into(),
                    Broke::Network(e) => {
                        store::log(&format!("nearby: {e}"));
                        t("Yield can't use your network").into()
                    }
                })
            }
            _ => return,
        };
    }

    /// Off that page nobody could say yes: it isn't waited or looked for any more. (What's under way goes on.)
    pub fn carry_look(&mut self) {
        let here = self.overlay == crate::app::Overlay::Settings && self.settings_page == "carry";
        if !here && matches!(self.carry.step, Step::Looking(_) | Step::Waiting | Step::Picked(_) | Step::Met(..) | Step::Asked(..)) {
            self.carry_stop();
        }
    }

    // ---------------------------------------------------------------- as a file

    fn carry_save(&mut self) {
        let Ok(text) = serde_json::to_string(&self.package()) else { return };
        self.config_out = Some((format!("Yield {}.json", store::now_iso().get(..10).unwrap_or_default()), text));
        self.actions.push(WindowAction::SaveData);
    }

    pub fn write_data(&mut self, path: &str) {
        let Some((_, text)) = self.config_out.take() else { return };
        match std::fs::write(path, text) {
            Ok(()) => self.done(t("Saved. Open it in Yield on any device")),
            Err(e) => self.fail(t("The file couldn't be written"), &e.to_string()),
        }
    }

    pub fn open_data(&mut self, path: String) {
        spawn(move || {
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= nearby::MOST as u64);
            let text = if small { std::fs::read(&path).ok() } else { None }?;
            let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text);
            serde_json::from_slice::<Value>(text).ok()
        }, |app, found| {
            let Some(v) = found.filter(|v| v["format"] == FORMAT) else {
                app.carry.step = Step::Failed(t("That file isn't Yield's data. A config goes into Settings, Config").into());
                return;
            };
            let from = &v["from"];
            let who = Who { name: from["name"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(40).collect(), system: from["system"].as_str().unwrap_or_default().into() };
            let made = v["made"].as_str().and_then(|m| m.get(..10)).unwrap_or_default().to_string();
            app.carry.step = Step::File(who, made, counts(&about(&v)), Arc::new(v));
        });
    }

    /// For tests: which step it's at, and whether a button can be pressed there.
    pub fn carry_at(&self) -> &'static str {
        match &self.carry.step {
            Step::Rest => "rest",
            Step::Looking(d) => if d.is_empty() { "looking" } else { "found" },
            Step::Picked(_) => "picked",
            Step::Met(..) => "met",
            Step::Sending(..) => "sending",
            Step::Sent(_) => "sent",
            Step::Waiting => "waiting",
            Step::Asked(..) => "asked",
            Step::Getting(..) => "getting",
            Step::File(..) => "file",
            Step::Here(_) => "here",
            Step::Failed(_) => "failed",
        }
    }

    /// For tests: its buttons, pressed.
    pub fn carry_press(&mut self, what: &str) {
        let (what, with) = what.split_once(',').unwrap_or((what, ""));
        match what {
            "send" => self.carry_send(),
            "receive" => self.carry_receive(),
            "stop" => self.carry_stop(),
            "music" => self.carry.only_music = true,
            "yes" | "no" => self.carry_answer(what == "yes"),
            "pick" => if let Step::Looking(all) = &self.carry.step {
                if let Some(d) = all.first().cloned() {
                    self.carry_pick(d);
                }
            },
            "save" => {
                self.carry_save();
                self.actions.clear();
                self.write_data(with);
            }
            _ => self.open_data(with.into()),
        }
        println!("{what}: {}, {}", self.carry_at(), match &self.carry.step {
            Step::Asked(w, n, c) => format!("{} {n} {c:?}", w.name),
            Step::Met(w, n) => format!("{} {n}", w.name),
            Step::Here(c) => format!("{c:?}"),
            Step::Failed(why) => why.clone(),
            _ => String::new(),
        });
    }

    /// For test pictures: any of its steps.
    pub fn carry_pretend(&mut self, step: &str) {
        let (who, number) = (Who { name: "Pixel 6".into(), system: "android".into() }, "482 913".to_string());
        let what = || KINDS.iter().map(|k| k.1).zip([1284, 12, 34, 21, 2000, 1]).collect::<Counts>();
        self.carry.step = match step {
            "looking" => Step::Looking(vec![]),
            "found" => Step::Looking(vec![Device::pretend("Pixel 6", "android"), Device::pretend("LIVING-ROOM", "linux")]),
            "met" => Step::Met(who, number),
            "sending" => Step::Sending(who, 0.62),
            "sent" => Step::Sent(who),
            "waiting" => Step::Waiting,
            "asked" => Step::Asked(who, number, what()),
            "getting" => Step::Getting(who, 0.4),
            "file" => Step::File(who, "2026-12-31".into(), what(), Arc::default()),
            "here" => Step::Here(what()),
            "failed" => Step::Failed(tf("{0} said no", &[&who.name])),
            _ => Step::Rest,
        };
    }
}

/// A picture that came along becomes a file, called after what's in it.
pub fn keep_picture(text: &str) -> Option<String> {
    let b = hash::from_base64url(text).filter(|b| b.len() as u64 <= PICTURE)?;
    let end = match b.get(..4)? { [0x89, b'P', b'N', b'G'] => "png", [0xFF, 0xD8, ..] => "jpg", [b'R', b'I', b'F', b'F'] => "webp", _ => return None };
    let dir = store::DATA.join("pictures");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("{}.{end}", hash::sha256(&b)[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()));
    if !file.exists() {
        std::fs::write(&file, &b).ok()?;
    }
    Some(file.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------- the page

pub fn picture_of(system: &str) -> &'static Icon {
    if matches!(system, "android" | "ios") { &icons::PHONE } else { &icons::COMPUTER }
}

pub fn called(system: &str) -> &'static str {
    match system { "windows" => t("Windows PC"), "linux" => t("Linux PC"), "android" => t("Android phone"), "ios" => t("iPhone"), _ => "" }
}

const LEAD: f32 = 69.0;

/// The number both show, large enough to compare it across the table.
pub fn the_number(ui: &mut Ui, r: &mut Rows, number: &str) {
    let p = ui.p;
    let b = rect(r.x() + LEAD, r.y() - 4.0, r.w() - LEAD - 21.0, 56.0);
    ui.g.fill(b, 14.0, p.text.alpha(0.05));
    ui.g.text_mid(number, b, &Font { display: true, ..Font::new(34.0, 800) }.center(), p.text);
    r.go(64.0);
}

/// What's in a package, one below the other, with how much of it.
fn list(ui: &mut Ui, r: &mut Rows, what: &Counts) {
    let p = ui.p;
    let (f, bold) = (Font::new(13.0, 500), Font::new(13.0, 700));
    r.go(2.0);
    for (name, n) in what {
        let line = rect(r.x() + LEAD, r.y(), r.w() - LEAD - 21.0, 22.0);
        ui.g.text_mid(t(name), line, &f, p.subtle);
        if *name == "Settings and look" { ui.g.icon(&icons::CHECK, rect(line.right() - 14.0, line.y, 14.0, line.h), 11.0, p.text) } else { ui.g.text_mid(&crate::you::thousands(*n as u64), line, &bold.right(), p.text); }
        r.go(23.0);
    }
    r.go(10.0);
}

/// Two buttons at the end of a card: the one that goes on, and the one that doesn't.
fn two(app: &mut App, ui: &mut Ui, r: &mut Rows, yes: &str, no: &str) {
    if let Some(go) = two_of(ui, r, yes, no) {
        app.carry_answer(go);
    }
}

pub fn two_of(ui: &mut Ui, r: &mut Rows, yes: &str, no: &str) -> Option<bool> {
    let (a, b) = (ui.small_width(t(yes), false), ui.small_width(t(no), false));
    let right = r.x() + r.w() - 21.0;
    let y = r.y() + 2.0;
    let go = ui.small(id("carry yes"), t(yes), None, rect(right - a, y, a, 36.0), true, false);
    let not = ui.small(id("carry no"), t(no), None, rect(right - a - 8.0 - b, y, b, 36.0), false, false);
    r.go(52.0);
    (go || not).then_some(go)
}

fn progress(ui: &mut Ui, r: &mut Rows, part: f32) {
    let p = ui.p;
    let b = rect(r.x() + LEAD, r.y() + 2.0, r.w() - LEAD - 21.0, 6.0);
    let part = ui.glide(id("carry part"), part.clamp(0.0, 1.0), 200.0);
    ui.g.fill(b, 3.0, p.rail);
    ui.g.fill(Rect { w: (b.w * part).max(6.0), ..b }, 3.0, p.accent);
    r.go(24.0);
}

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let step = app.carry.step.clone();
    let asked = matches!(step, Step::Asked(..) | Step::File(..));
    match &step {
        Step::File(w, made, what, _) => {
            r.label(ui, "In this file");
            r.card(ui);
            let from = if w.name.is_empty() { t("Yield's data").to_string() } else { w.name.clone() };
            r.row(ui, picture_of(&w.system), &from, &[called(&w.system), made].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), 0.0);
            list(ui, r, what);
            wanted(app, ui, r);
            two(app, ui, r, "Add to Yield", "Cancel");
        }
        Step::Here(new) => {
            r.label(ui, "Everything is here");
            r.card(ui);
            r.row(ui, &icons::CHECK, if new.is_empty() { "You had all of it already" } else { "This is new" }, if new.is_empty() { "" } else { "What was here before stayed" }, 0.0);
            list(ui, r, new);
            two(app, ui, r, "Done", "Undo");
        }
        Step::Failed(why) => {
            r.label(ui, "That didn't work");
            r.card(ui);
            if r.button(ui, &icons::ABOUT, why, "Nothing was changed. You can try again", (None, "OK")) {
                app.carry.step = Step::Rest;
            }
        }
        _ => {}
    }

    r.label(ui, "Over your Wi-Fi");
    r.card(ui);
    // A row with a wheel that turns, as long as something is waited for.
    let waits = |ui: &mut Ui, r: &mut Rows, title: &str, about: &str| {
        let (y, stop) = (r.y(), r.button(ui, &icons::NOTHING, title, about, (None, "Stop")));
        ui.spinner(r.x() + 37.0, (y + r.y()) / 2.0, 8.5, ui.p.text);
        stop
    };
    match &step {
        Step::Looking(all) => {
            if waits(ui, r, "Looking for your other device…", "Open Yield there, go to Settings, Your data, and press Receive. Both have to be in the same Wi-Fi") {
                app.carry_stop();
            }
            for (n, d) in all.iter().enumerate() {
                let (right, mid) = r.row(ui, picture_of(&d.who.system), &d.who.name, called(&d.who.system), 90.0);
                let w = ui.small_width(t("Send"), false);
                if ui.small(id(("carry to", n)), t("Send"), None, rect(right - w, mid - 18.0, w, 36.0), true, false) {
                    app.carry_pick(d.clone());
                }
            }
            if all.is_empty() && app.carry.since.is_some_and(|s| s.elapsed().as_secs() >= 8) {
                r.words(ui, t(if cfg!(windows) { "Nothing yet? If Windows asks whether Yield may use your network, allow it for private networks. Some guest networks keep devices apart: then use a file." } else { "Nothing yet? Some guest networks keep devices apart, and a firewall may block port 48317: then use a file." }), LEAD, 0.0, ui.p.faint);
                r.go(14.0);
            }
        }
        Step::Picked(w) => {
            if waits(ui, r, &tf("Connecting to {0}…", &[&w.name]), "") {
                app.carry_stop();
            }
        }
        Step::Met(w, number) => {
            if waits(ui, r, &tf("Waiting for a yes on {0}", &[&w.name]), "It has to show the same number:") {
                app.carry_stop();
            }
            the_number(ui, r, number);
        }
        Step::Sending(w, part) => {
            r.row(ui, picture_of(&w.system), &tf("Sending everything to {0}", &[&w.name]), "", 0.0);
            progress(ui, r, *part);
        }
        Step::Getting(w, part) => {
            r.row(ui, picture_of(&w.system), &tf("Getting everything from {0}", &[&w.name]), "", 0.0);
            progress(ui, r, *part);
        }
        Step::Sent(w) => {
            if r.button(ui, &icons::CHECK, &tf("Everything is on {0} now", &[&w.name]), "What's here stays as it is", (None, "Done")) {
                app.carry.step = Step::Rest;
            }
        }
        Step::Waiting => {
            if waits(ui, r, &tf("Waiting as “{0}”", &[&me().name]), "Open Yield on the other device, go to Settings, Your data, and press Send. You're asked before anything is taken over") {
                app.carry_stop();
            }
        }
        Step::Asked(w, number, what) => {
            r.row(ui, picture_of(&w.system), &tf("{0} wants to send you everything", &[&w.name]), "Only say yes if that's your device, and if it shows the same number:", 0.0);
            the_number(ui, r, number);
            list(ui, r, what);
            wanted(app, ui, r);
            two(app, ui, r, "Allow", "Decline");
        }
        _ => {
            if r.button(ui, &icons::SEND, "Send everything", "To a PC or phone of yours where Yield waits for it", (None, "Send")) {
                app.carry_send();
            }
            if r.button(ui, &icons::DOWNLOAD, "Receive everything", "From a PC or phone of yours. You're asked before anything is taken over", (None, "Receive")) {
                app.carry_receive();
            }
        }
    }

    if !asked {
        r.label(ui, "As a file");
        r.card(ui);
        if r.button(ui, &icons::DOCS, "Save everything as a file", "One JSON file with your library, history and settings. It says what you listen to, so keep it to yourself", (None, "Save")) {
            app.carry_save();
        }
        if r.button(ui, &icons::FOLDER, "Open a saved file", "What's here stays, and what's new is added", (None, "Open")) {
            app.actions.push(WindowAction::PickData);
        }
    }
    r.end(ui);
    r.words(ui, t("The songs themselves aren't sent, only which ones they are. Neither are accounts, folders, speakers and your proxy."), 4.0, 4.0, ui.p.faint);
}

/// Whether the settings and the look are wanted too.
fn wanted(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut on = !app.carry.only_music;
    if r.switch(ui, &icons::PALETTE, "Include settings and look", "Replaces the ones here. They're kept in Settings, Config, in case you want them back", &mut on) {
        app.carry.only_music = !on;
    }
    r.go(8.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str) -> Song {
        Track { title: title.into(), artist: "Somebody".into(), ..Default::default() }.into()
    }

    fn names(all: &[Song]) -> String {
        all.iter().map(|s| s.title.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn whats_here_stays_and_whats_new_comes_after_it() {
        let mut mine = vec![song("a"), song("b")];
        assert_eq!(add_songs(&mut mine, vec![song("b"), song("c"), song("c")]), 1);
        assert_eq!(names(&mine), "a b c");
        assert_eq!(add_songs(&mut mine, vec![song("a"), song("c")]), 0);
        let of = |id: &str, s: &[&str]| UserPlaylist { id: id.into(), name: format!("list {id}"), tracks: s.iter().map(|s| song(s)).collect(), ..Default::default() };
        let mut lists = vec![of("1", &["a", "b"]), of("2", &["x"])];
        assert_eq!(add_playlists(&mut lists, vec![of("1", &["b", "z"]), of("2", &["x"]), of("3", &["q"]), of("", &["?"])]), 2);
        assert_eq!(lists.iter().map(|l| format!("{}: {}", l.id, names(&l.tracks))).collect::<Vec<_>>(), ["1: a b z", "2: x", "3: q"]);
    }

    #[test]
    fn the_same_history_twice_is_there_once() {
        let of = |key: &str, at: &str| Listen { key: key.into(), at_utc: at.into(), ..Default::default() };
        let mut mine = vec![of("a", "2026-12-30T10:00:00Z"), of("b", "2026-12-28T10:00:00Z")];
        let theirs = vec![of("c", "2026-12-29T10:00:00Z"), of("a", "2026-12-30T10:00:00Z"), of("d", "")];
        assert_eq!(add_history(&mut mine, theirs.clone()), 1);
        assert_eq!(mine.iter().map(|l| l.key.as_str()).collect::<String>(), "acb");
        assert_eq!(add_history(&mut mine, theirs), 0);
    }

    #[test]
    fn odd_parts_dont_take_the_others_with_them() {
        let v = json!([{ "Title": "one", "Artist": "x" }, 7, null, { "Title": 5 }, { "Title": "", "Artist": "nobody" }, { "Title": "two", "Artist": "y", "LocalPath": "Z:\\not\\here.flac" }]);
        let all = songs(&v);
        assert_eq!(names(&all), "one two");
        // A file on the other PC is just a song here.
        assert_eq!((all[1].local_path.as_deref(), all[1].key().as_str()), (None, "y|two"));
        // Nothing in there leads to somebody's server: neither a file nor a picture.
        let v = json!([{ "Title": "a", "LocalPath": "\\\\evil\\share\\a.mp3", "ImageUrl": "\\\\evil\\a.png" }, { "Title": "b", "LocalPath": "//evil/share/b.mp3", "ImageUrl": "https://i.scdn.co/b" }, { "SpotifyId": "gone" }]);
        let all = songs(&v);
        assert_eq!(all.iter().map(|s| (s.local_path.is_some(), s.image_url.as_deref())).collect::<Vec<_>>(), [(false, None), (false, Some("https://i.scdn.co/b")), (false, None)]);
        let mine = std::env::current_exe().unwrap().to_string_lossy().to_string();
        assert_eq!(songs(&json!([{ "Title": "c", "LocalPath": mine }]))[0].local_path.as_deref(), Some(mine.as_str()));
        assert!(songs(&Value::Null).is_empty() && named::<f64>(&json!({ "a": 1, "b": "no" })).len() == 1);
    }

    #[test]
    fn what_it_says_about_itself() {
        let v = json!({ "library": { "liked": [1, 2, 3], "playlists": [] }, "listening": { "history": [1] }, "settings": { "Look": "glass" } });
        assert_eq!(counts(&about(&v)), [("Liked songs", 3), ("Plays in your history", 1), ("Settings and look", 1)]);
        assert!(counts(&about(&Value::Null)).is_empty() && counts(&json!({ "liked": "many", "playlists": -3 })).is_empty());
    }

    #[test]
    fn only_pictures_become_files() {
        assert_eq!(keep_picture(&hash::base64url(b"MZ not a picture")), None);
        assert_eq!(keep_picture("%%%"), None);
        let file = keep_picture(&hash::base64url(b"\x89PNG and so on")).unwrap();
        assert!(file.ends_with(".png") && std::fs::read(&file).unwrap() == b"\x89PNG and so on");
    }
}
