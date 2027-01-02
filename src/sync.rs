// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Device Sync: devices of the same person that are attached to each other keep their library and their look alike, and can
//! control what the other one plays (far.rs: the other way round). All of it goes from one to the other in their own network (link.rs); there's no server.
//! Whoever is away gets what changed when they meet again (ledger.rs).
//!
//! What they say, one piece of JSON each:
//!   {"hello":{"v":1,"id","name","system","epoch","have":{"epoch","library":n,"look":n},"switch":{..},"now":ms,"heard":[..]}}
//!   {"switch":{"library":[on,when],"remote":[on,when],"look":[on,when]}}
//!   {"changes":{"group":"library"|"look","list":[{"k","t","d","v"}],"upto":n}}      without "v" it's gone
//!   {"plays":[..]}                                                                  songs that were listened to
//!   {"now":{..}} and {"at":seconds,"playing":on}                                    what's on
//!   {"do":"next",..}                                                                what the other one should do
//!     toggle play pause next previous shuffle repeat clear, seek{at} volume{to} like{key} keep{list} go{queued,at} take{queued,at} move{from,to}
//!     add{songs,next}, start{songs,at,picked} or start{songs,shuffled}   (an order can have an "at" in it, so it's looked at before the place)
//!   {"bye":true}                                                                    they aren't attached any more

use crate::app::{App, Settings, SongPref, View, post};
use crate::carry;
use crate::gfx::*;
use crate::hash::{base64url, from_base64url};
use crate::icons;
use crate::lang::{t, tf};
use crate::ledger::{Change, GROUPS, Group, LONG_AGO, Ledger};
use crate::link::{self, Links, Peer, name_of};
use crate::model::*;
use crate::far::Far;
use crate::nearby::{self, Broke, Device, Net, Talk, Who};
use crate::releases::Followed;
use crate::settings::Rows;
use crate::ui::{Ui, id};
use crate::{config, store, taste};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Somebody is attached. / Something was saved that could be news for them.
static ON: AtomicBool = AtomicBool::new(false);
static STIRRED: AtomicBool = AtomicBool::new(false);

/// A file is written. (From any thread, and often: it only makes a note.)
pub fn stir(file: &str) {
    if ON.load(Ordering::Relaxed) && matches!(file, "liked.json" | "playlists.json" | "library-tracks.json" | "settings.json" | "releases.json" | "not-interested.json" | "songs.json" | "picked.json") {
        STIRRED.store(true, Ordering::Relaxed);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A switch that's the same on both: on or off, and since when.
type Switch = (bool, u64);

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Attached {
    key: String,
    id: String,
    name: String,
    system: String,
    library: Switch,
    remote: Switch,
    look: Switch,
    /// Up to where this one has the other one's ledger, for each group, and which ledger that was.
    got: [u64; 2],
    epoch: String,
    at: String,
    seen: String,
}

impl Attached {
    fn pair(&self) -> Option<link::Pair> {
        from_base64url(&self.key)?.try_into().ok()
    }
    fn called(&self) -> String {
        self.pair().map_or(String::new(), |p| name_of(&p))
    }
    fn on(&self, g: Group) -> bool {
        if g == Group::Look { self.look.0 } else { self.library.0 }
    }
    fn switches(&self) -> Value {
        json!({ "library": self.library, "remote": self.remote, "look": self.look })
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Known {
    id: String,
    devices: Vec<Attached>,
    /// The ones that weren't there when they were let go of: they're told when they come by.
    left: Vec<Attached>,
    /// Somebody removed very much at once: that's asked about first. (By whom, and what.)
    held: Option<(String, Vec<Change>)>,
    /// The history was cleared, and everything up to then stays away.
    cleared: String,
}

/// Somebody who's there right now.
#[derive(Default)]
struct Up {
    greeted: bool,
    /// Up to where of this ledger the other one has it.
    sent: [u64; 2],
    /// They only just got to know each other: their totals have the songs in them that come now.
    new: bool,
    /// What came from there: it isn't sent back.
    theirs: HashSet<(String, u64)>,
    /// What was said about what's on.
    said: u64,
    at: Option<(f64, Instant, bool)>,
}

/// Getting to know another device.
#[derive(Clone, Default)]
enum Step {
    #[default]
    Rest,
    Picked(Who),
    Met(Who, String),
    Asked(Who, String),
    Failed(String),
}

#[derive(Default)]
pub struct Sync {
    known: Known,
    ledger: Ledger,
    links: Option<Links>,
    up: HashMap<String, Up>,
    step: Step,
    near: Vec<Device>,
    /// The one that looks, and the one that waits for somebody who looks.
    talks: [Option<Arc<Talk>>; 2],
    key: Option<[u8; 32]>,
    number: u64,
    /// The page was open at this moment: only then is anybody looked for.
    seen: Option<Instant>,
    unsaved: Option<Instant>,
    /// What's on at the others, and which of them is controlled from here (far.rs).
    pub there: HashMap<String, Far>,
    pub driving: Option<String>,
    pub loud: Option<Instant>,
    /// For tests: picks the first one that's found ("pick"), or says yes to whoever asks ("yes").
    by_itself: String,
}

/// What's about how Yield looks, of all the settings.
fn visual(path: &str) -> bool {
    const WITH: [&str; 24] = [
        "/Sidebar", "/Bar", "/Play", "/Player", "/Control", "/Logo", "/Look", "/LightMode", "/Backdrop", "/HomeVisual", "/MixD", "/MixNames", "/ListD", "/ListNames", "/Genre", "/ServiceCorner", "/TextLooks", "/Glass", "/Cover", "/SideLyrics",
        "/CinemaLyrics", "/CinemaCover", "/CinemaMotion", "/MiniLyric",
    ];
    const NOT: [&str; 3] = ["/SidebarCollapsed", "/PlayOnReplug", "/MiniLyrics"];
    WITH.iter().any(|w| path.starts_with(w)) && !NOT.contains(&path) || ["/MiniStyle", "/MiniFill", "/MiniBack", "/MiniOpacity", "/ThemeId", "/OwnThemes"].contains(&path)
}

/// Every setting of a kind by its path.
fn leaves(v: &Value, at: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) if at.is_empty() || ["/SidebarIcons", "/PlayerIcons", "/ControlIcons", "/SideLyrics", "/CinemaLyrics", "/TextLooks"].iter().any(|g| at.starts_with(g)) => m.iter().for_each(|(k, v)| leaves(v, &format!("{at}/{k}"), out)),
        // (What isn't set has nothing to say. It would look like something that's gone.)
        Value::Null => {}
        _ => out.push((at.to_string(), v.clone())),
    }
}

fn look_of(s: &Settings) -> Vec<(String, Value)> {
    let mut all = vec![];
    leaves(&config::to_take(s), "", &mut all);
    all.retain(|a| visual(&a.0));
    if crate::icon_sets::SETS.iter().any(|x| x.id == s.icon_set) {
        all.push(("/IconSet".into(), json!(s.icon_set)));
    }
    all
}

fn taste_of(s: &Settings) -> Map<String, Value> {
    serde_json::to_value(&s.taste).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default().into_iter().filter(|x| !x.1.is_null()).collect()
}

fn mark(v: impl std::hash::Hash) -> u64 {
    id(v) | 1
}

/// A play has no name; this is how two devices find out which ones the other one has.
fn print(l: &Listen) -> u32 {
    format!("{}|{}", l.at_utc, l.key).bytes().fold(0x811C_9DC5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// How a playlist is called and looks, without its songs.
fn cover_of(p: &UserPlaylist) -> Value {
    json!({ "Id": p.id, "Name": p.name, "Description": p.description, "Author": p.author, "CoverPath": p.cover_path.as_ref().filter(|c| crate::images::is_drawn(c)), "CoverUrl": p.cover_url, "Created": p.created })
}

impl App {
    // ------------------------------------------------------------ everything by its name

    /// All there is, and what each thing looks like. What's only a file on this PC isn't in it.
    fn sync_all(&self) -> Vec<(String, u64)> {
        let set = self.usual_settings();
        let shared = |s: &&Song| s.local_path.is_none();
        let mut out: Vec<(String, u64)> = self.liked.iter().filter(shared).map(|s| (format!("like/{}", s.key()), 1)).collect();
        for p in &self.playlists {
            out.push((format!("list/{}", p.id), mark(cover_of(p).to_string())));
            let keys: Vec<String> = p.tracks.iter().filter(shared).map(|s| s.key()).collect();
            out.push((format!("order/{}", p.id), mark(&keys)));
            let mut met = HashSet::new();
            out.extend(keys.into_iter().filter(|k| met.insert(k.clone())).map(|k| (format!("in/{}/{k}", p.id), 1)));
        }
        out.push(("lists".into(), mark(self.playlists.iter().map(|p| &p.id).collect::<Vec<_>>())));
        out.extend(set.saved_collections.iter().map(|c| (format!("saved/{}", c.id), 1)));
        out.extend(self.imported.iter().filter(|i| !i.1.is_empty()).map(|(k, l)| (format!("tracks/{k}"), 1 + l.len() as u64)));
        out.extend(set.hidden_albums.iter().map(|a| (format!("away/{a}"), 1)));
        out.push(("pinned".into(), mark(&set.pinned_library)));
        out.push(("arranged".into(), mark(&set.library_custom)));
        out.extend(self.releases.artists.iter().filter(|a| a.is_chosen).map(|a| (format!("follow/{}", a.id), 1)));
        out.extend(taste::entries().iter().map(|e| (format!("not/{}|{}", e.kind as u8, e.key.to_lowercase()), 1)));
        out.extend(self.prefs.iter().filter(|p| !p.0.starts_with("file:")).map(|(k, p)| (format!("song/{k}"), mark(serde_json::to_string(p).unwrap_or_default()))));
        out.extend(crate::yt::YT.all_picked().into_iter().map(|(k, v)| (format!("pick/{k}"), mark(v))));
        if !self.sync.known.cleared.is_empty() {
            out.push(("cleared".into(), mark(&self.sync.known.cleared)));
        }
        out.extend(taste_of(&set).into_iter().map(|(k, v)| (format!("taste/{k}"), mark(v.to_string()))));
        out.extend(look_of(&set).into_iter().map(|(k, v)| (format!("look{k}"), mark(v.to_string()))));
        let mut met = HashSet::new();
        out.retain(|o| met.insert(o.0.clone()));
        out
    }

    /// What these look like in full, to send them.
    fn sync_values(&self, keys: &[&str]) -> HashMap<String, Value> {
        let want: HashSet<&str> = keys.iter().copied().collect();
        let has = |k: &str| keys.iter().any(|x| x.starts_with(k));
        let set = self.usual_settings();
        let mut out = HashMap::new();
        let mut put = |k: String, v: &dyn Fn() -> Value| if want.contains(k.as_str()) { out.insert(k, v()); };
        if has("like/") {
            self.liked.iter().for_each(|s| put(format!("like/{}", s.key()), &|| json!(s)));
        }
        for p in &self.playlists {
            put(format!("list/{}", p.id), &|| {
                let mut v = cover_of(p);
                if let Some(b) = p.cover_path.as_ref().filter(|c| !crate::images::is_drawn(c)).and_then(|c| std::fs::read(c).ok()).filter(|b| b.len() < 3 << 20) {
                    v["Picture"] = base64url(&b).into();
                }
                v
            });
            put(format!("order/{}", p.id), &|| json!(p.tracks.iter().filter(|s| s.local_path.is_none()).map(|s| s.key()).collect::<Vec<_>>()));
            if has(&format!("in/{}/", p.id)) {
                p.tracks.iter().for_each(|s| put(format!("in/{}/{}", p.id, s.key()), &|| json!(s)));
            }
        }
        put("lists".into(), &|| json!(self.playlists.iter().map(|p| &p.id).collect::<Vec<_>>()));
        set.saved_collections.iter().for_each(|c| put(format!("saved/{}", c.id), &|| json!(c)));
        self.imported.iter().for_each(|(k, l)| put(format!("tracks/{k}"), &|| json!(l)));
        set.hidden_albums.iter().for_each(|a| put(format!("away/{a}"), &|| json!(true)));
        put("pinned".into(), &|| json!(set.pinned_library));
        put("arranged".into(), &|| json!(set.library_custom));
        self.releases.artists.iter().for_each(|a| put(format!("follow/{}", a.id), &|| json!(a)));
        taste::entries().iter().for_each(|e| put(format!("not/{}|{}", e.kind as u8, e.key.to_lowercase()), &|| json!(e)));
        self.prefs.iter().for_each(|(k, p)| put(format!("song/{k}"), &|| json!(p)));
        if has("pick/") {
            crate::yt::YT.all_picked().into_iter().for_each(|(k, v)| put(format!("pick/{k}"), &|| json!(v)));
        }
        put("cleared".into(), &|| json!(self.sync.known.cleared));
        taste_of(&set).into_iter().for_each(|(k, v)| put(format!("taste/{k}"), &|| v.clone()));
        look_of(&set).into_iter().for_each(|(k, v)| put(format!("look{k}"), &|| v.clone()));
        out
    }

    // ------------------------------------------------------------ changes here

    /// Something may be different from before: what is gets its time, and goes to whoever is there.
    fn sync_notice(&mut self) {
        let all = self.sync_all();
        if self.sync.ledger.notice(&all, now(), None) {
            self.sync.unsaved.get_or_insert(Instant::now());
        }
    }

    fn sync_push(&mut self) {
        for name in self.sync.up.iter().filter(|u| u.1.greeted).map(|u| u.0.clone()).collect::<Vec<_>>() {
            self.sync_push_to(&name);
        }
    }

    fn sync_push_to(&mut self, name: &str) {
        let Some(d) = self.sync.known.devices.iter().find(|d| d.called() == name).cloned() else { return };
        for (g, group) in GROUPS.into_iter().enumerate().filter(|g| d.on(g.1)) {
            let Some(up) = self.sync.up.get(name) else { return };
            let news: Vec<_> = self.sync.ledger.since(up.sent[g], group);
            let Some(upto) = news.last().map(|n| n.0) else { continue };
            let news: Vec<_> = news.into_iter().filter(|n| !up.theirs.contains(&(n.1.k.clone(), n.1.t))).collect();
            for part in news.chunks(300).chain(if news.is_empty() { Some(&news[..]) } else { None }) {
                let keys: Vec<&str> = part.iter().filter(|p| !p.2 && p.1.v.is_none()).map(|p| p.1.k.as_str()).collect();
                let mut values = self.sync_values(&keys);
                let list: Vec<Change> = part.iter().filter_map(|(_, c, gone)| {
                    let v = if *gone { None } else { Some(c.v.clone().or_else(|| values.remove(&c.k))?) };
                    Some(Change { v, ..c.clone() })
                }).collect();
                let upto = part.last().filter(|p| p.0 != news.last().unwrap().0).map_or(upto, |p| p.0);
                self.sync_say(name, json!({ "changes": { "group": group.name(), "list": list, "upto": upto } }));
            }
            self.sync.up.get_mut(name).unwrap().sent[g] = upto;
        }
    }

    pub fn sync_say(&self, to: &str, v: Value) -> bool {
        self.sync.links.as_ref().is_some_and(|l| l.say(to, v))
    }

    // ------------------------------------------------------------ changes from elsewhere

    fn sync_apply(&mut self, list: Vec<Change>, from: &str, sure: bool) {
        // (What was done here a moment ago has its time first.)
        self.sync_notice();
        let mut news: Vec<Change> = list.into_iter().filter(|c| self.sync.ledger.is_news(c)).collect();
        if news.is_empty() {
            return;
        }
        let here: HashMap<String, u64> = self.sync_all().into_iter().collect();
        if !sure {
            let gone = |k: &str| news.iter().filter(|c| c.v.is_none() && c.k.starts_with(k) && here.contains_key(&c.k)).collect::<Vec<_>>();
            let lists: HashSet<&str> = gone("list/").iter().filter(|c| self.playlists.iter().any(|p| c.k[5..] == p.id && p.tracks.len() >= 10)).map(|c| &c.k[5..]).collect();
            let songs = gone("in/").iter().filter(|c| !lists.iter().any(|l| c.k[3..].starts_with(l))).count();
            if gone("like/").len() + songs + gone("saved/").len() + lists.len() * 25 >= 50 {
                let (hold, rest) = news.into_iter().partition(|c| c.v.is_none());
                news = rest;
                let held = self.sync.known.held.get_or_insert((from.into(), vec![]));
                held.1.extend::<Vec<Change>>(hold);
                self.sync_save();
                let words = tf("{0} removed a lot at once. Click to look at it", &[&from]);
                self.offer(&words, |a| {
                    a.overlay = crate::app::Overlay::Settings;
                    a.settings_page = "sync".into();
                });
            }
        }
        // A playlist comes before its songs, and those before their order.
        news.sort_by_key(|c| match c.k.split('/').next().unwrap_or("") { "list" => 0, "in" => 1, "order" => 2, "lists" => 3, _ => 4 });
        let (mut look, mut tastes) = (Map::new(), taste_of(&self.set));
        let (mut touched, mut set) = (HashSet::new(), self.usual_settings());
        let before = serde_json::to_string(&set).unwrap_or_default();
        for c in &news {
            let (kind, rest) = c.k.split_once('/').unwrap_or((&c.k, ""));
            touched.insert(match kind { "list" | "in" | "order" | "lists" => "list", k => k }.to_string());
            match (kind, &c.v) {
                ("like", v) => {
                    self.liked.retain(|s| s.key() != rest);
                    self.liked.extend(v.as_ref().and_then(carry::song).filter(|s| s.key() == rest));
                }
                ("list", None) => self.playlists.retain(|p| p.id != rest),
                ("list", Some(v)) => {
                    let Ok(mut new) = serde_json::from_value::<UserPlaylist>(v.clone()) else { continue };
                    if new.id != rest {
                        continue;
                    }
                    if let Some(p) = v["Picture"].as_str().and_then(carry::keep_picture) {
                        new.cover_path = Some(p);
                    }
                    new.cover_url = carry::picture(new.cover_url);
                    match self.playlists.iter_mut().find(|p| p.id == rest) {
                        Some(p) => {
                            new.tracks = std::mem::take(&mut p.tracks);
                            *p = new;
                        }
                        None => self.playlists.push(UserPlaylist { tracks: vec![], ..new }),
                    }
                }
                ("in", v) => {
                    let Some((list, key)) = rest.split_once('/') else { continue };
                    let Some(p) = self.playlists.iter_mut().find(|p| p.id == list) else { continue };
                    match v {
                        None => p.tracks.retain(|s| s.key() != key),
                        Some(v) if !p.tracks.iter().any(|s| s.key() == key) => p.tracks.extend(carry::song(v).filter(|s| s.key() == key)),
                        _ => {}
                    }
                }
                ("order", Some(v)) => {
                    let place: HashMap<&str, usize> = v.as_array().into_iter().flatten().filter_map(|k| k.as_str()).enumerate().map(|(n, k)| (k, n)).collect();
                    if let Some(p) = self.playlists.iter_mut().find(|p| p.id == rest) {
                        p.tracks.sort_by_key(|s| place.get(s.key().as_str()).copied().unwrap_or(usize::MAX));
                    }
                }
                ("lists", Some(v)) => {
                    let place: HashMap<&str, usize> = v.as_array().into_iter().flatten().filter_map(|k| k.as_str()).enumerate().map(|(n, k)| (k, n)).collect();
                    self.playlists.sort_by_key(|p| place.get(p.id.as_str()).copied().unwrap_or(usize::MAX));
                }
                ("saved", v) => {
                    set.saved_collections.retain(|x| x.id != rest);
                    set.saved_collections.extend(v.as_ref().and_then(|v| serde_json::from_value::<Collection>(v.clone()).ok()).filter(|x| x.id == rest).map(|x| Collection { image_url: carry::picture(x.image_url), ..x }));
                }
                ("tracks", None) => drop(self.imported.remove(rest)),
                ("tracks", Some(v)) => drop(self.imported.insert(rest.into(), carry::songs(v))),
                ("away", v) => {
                    set.hidden_albums.retain(|a| a != rest);
                    set.hidden_albums.extend(v.as_ref().map(|_| rest.to_string()));
                }
                ("pinned", Some(v)) => set.pinned_library = serde_json::from_value(v.clone()).unwrap_or(std::mem::take(&mut set.pinned_library)),
                ("arranged", Some(v)) => set.library_custom = serde_json::from_value(v.clone()).unwrap_or(std::mem::take(&mut set.library_custom)),
                ("follow", v) => {
                    self.releases.artists.retain(|a| a.id != rest);
                    self.releases.artists.extend(v.as_ref().and_then(|v| serde_json::from_value::<Followed>(v.clone()).ok()).filter(|a| a.id == rest).map(|a| Followed { image_url: carry::picture(a.image_url), ..a }));
                }
                ("not", v) => taste::one(rest, v.as_ref()),
                ("song", None) => drop(self.prefs.remove(rest)),
                ("song", Some(v)) => {
                    if let Ok(p) = serde_json::from_value::<SongPref>(v.clone()) {
                        self.prefs.insert(rest.into(), p);
                    }
                }
                ("pick", v) => crate::yt::YT.take_pick(rest, v.as_ref().and_then(|v| v.as_str())),
                ("cleared", Some(v)) => {
                    let Some(at) = v.as_str() else { continue };
                    self.sync.known.cleared = at.into();
                    self.listening.retain(|l| l.at_utc.as_str() > at);
                    crate::month::forget();
                    store::save("listening.json", &self.listening);
                }
                ("taste", Some(v)) => drop(tastes.insert(rest.into(), v.clone())),
                ("look", Some(v)) => config::put(&mut look, &c.k[4..], v.clone()),
                _ => {}
            }
        }
        let did = |k: &str| touched.contains(k);
        if did("list") {
            self.save_playlists();
        }
        if did("tracks") {
            store::save("library-tracks.json", &self.imported);
        }
        if did("follow") {
            store::save("releases.json", &self.releases);
        }
        if did("song") {
            store::save("songs.json", &self.prefs);
        }
        if did("taste") {
            let mut all = serde_json::to_value(&set).unwrap_or_default();
            all["Taste"] = Value::Object(tastes);
            set = serde_json::from_value(all).unwrap_or(set);
        }
        if !look.is_empty() {
            let icons = look.remove("IconSet").and_then(|v| v.as_str().map(String::from)).filter(|s| crate::icon_sets::SETS.iter().any(|x| x.id == s));
            set = config::taken(&set, &Value::Object(look), &Value::Null, &Value::Null);
            set.icon_set = icons.unwrap_or(set.icon_set);
        }
        if serde_json::to_string(&set).unwrap_or_default() != before {
            self.take_settings(set);
            self.write_settings();
        }
        // What it looks like here now, so nobody takes it for something that was done here.
        let all: HashMap<String, u64> = self.sync_all().into_iter().collect();
        for c in &news {
            let h = match &c.v {
                None => Some(0),
                // (Themes of both are kept, and then the other one should have them, too.)
                Some(v) if c.k == "look/OwnThemes" => Some(mark(v.to_string())),
                Some(_) => all.get(&c.k).copied(),
            };
            self.sync.ledger.take(c, h);
        }
        if did("like") {
            // (The order both have: the one that was liked last is first.)
            let ledger = &self.sync.ledger;
            self.liked.sort_by_cached_key(|s| std::cmp::Reverse(if s.local_path.is_some() { LONG_AGO } else { ledger.time(&format!("like/{}", s.key())) }));
            self.liked_keys = self.liked.iter().map(|s| s.key()).collect();
            store::save("liked.json", &self.liked);
        }
        self.sync_notice();
        self.sync.unsaved.get_or_insert(Instant::now());
        if ["like", "list", "saved", "tracks", "pinned", "arranged", "follow"].iter().any(|k| did(k)) && matches!(self.view(), View::Library | View::Liked | View::Mine(_) | View::Kept(_)) {
            self.load_view(false);
        }
        if ["like", "not", "taste", "cleared"].iter().any(|k| did(k)) {
            self.learn_habits();
        }
    }

    /// The songs that were removed elsewhere, very many at once: gone here as well, or kept on both.
    fn sync_held(&mut self, remove: bool) {
        let Some((from, held)) = self.sync.known.held.take() else { return };
        if remove {
            store::save("before-sync.json", &self.package());
            self.sync_apply(held, &from, true);
        } else {
            let keys: HashSet<String> = held.into_iter().map(|c| c.k).collect();
            self.sync.ledger.touch(|k| keys.contains(k), now());
        }
        self.sync_save();
        self.sync_push();
    }

    // ------------------------------------------------------------ what was listened to

    pub fn sync_played(&mut self, l: &Listen) {
        if ON.load(Ordering::Relaxed) {
            self.sync_tell_plays(std::slice::from_ref(l), None);
        }
    }

    fn sync_tell_plays(&self, all: &[Listen], not: Option<&str>) {
        for (name, _) in self.sync.up.iter().filter(|u| u.1.greeted && Some(u.0.as_str()) != not) {
            if self.sync.known.devices.iter().any(|d| d.library.0 && d.called() == *name) {
                for part in all.chunks(200) {
                    self.sync_say(name, json!({ "plays": part }));
                }
            }
        }
    }

    fn sync_plays(&mut self, v: &Value, from: &str) {
        let have: HashSet<u32> = self.listening.iter().map(print).collect();
        let cleared = self.sync.known.cleared.clone();
        let new: Vec<Listen> = carry::each::<Listen>(v).into_iter().filter(|l| l.at_utc.len() >= 19 && l.at_utc > cleared && !have.contains(&print(l))).map(|l| Listen { image_url: carry::picture(l.image_url), ..l }).collect();
        if new.is_empty() {
            return;
        }
        let counted = self.sync.up.get(from).is_some_and(|u| u.new);
        for l in &new {
            self.stats.seconds += if counted { 0.0 } else { l.seconds.clamp(0.0, 86_400.0) };
            if l.seconds >= 30.0 || l.fraction >= 0.5 {
                self.stats.plays += u64::from(!counted);
                self.stats.songs.insert(l.key.clone());
            }
        }
        carry::add_history(&mut self.listening, new.clone());
        let (heard, stats, more) = (self.listening.clone(), self.stats.clone(), new.clone());
        std::thread::spawn(move || {
            store::save("listening.json", &heard);
            store::save("listening-stats.json", &stats);
            crate::month::bring(&heard, &more);
        });
        self.learn_habits();
        self.sync_tell_plays(&new, Some(from));
    }

    /// It was cleared here, so it's cleared everywhere. (Or not, if that wasn't meant.)
    pub fn sync_cleared(&mut self, at: String) -> String {
        let was = std::mem::replace(&mut self.sync.known.cleared, at);
        if ON.load(Ordering::Relaxed) {
            self.sync_notice();
            self.sync_save();
            self.sync_push();
        }
        was
    }

    // ------------------------------------------------------------ beginning and ending

    pub fn sync_start(&mut self) {
        self.sync.known = store::load("devices.json");
        if !self.sync.known.devices.is_empty() || !self.sync.known.left.is_empty() {
            self.sync.ledger = store::load_large("ledger.json");
            self.sync.ledger.forget(now());
            let away: Vec<String> = self.sync.ledger.unused("away/").into_iter().filter(|a| !self.set.hidden_albums.contains(a)).collect();
            self.set.hidden_albums.extend(away);
            self.sync_connect();
            STIRRED.store(true, Ordering::Relaxed);
        }
    }

    fn sync_connect(&mut self) {
        let s = &mut self.sync;
        ON.store(!s.known.devices.is_empty(), Ordering::Relaxed);
        let peers: Vec<Peer> = s.known.devices.iter().chain(&s.known.left).filter_map(|d| Some(Peer { pair: d.pair()?, at: d.at.parse().ok(), deaf: d.system == "ios" })).collect();
        match &s.links {
            Some(l) if !peers.is_empty() => l.set_peers(peers),
            None if !peers.is_empty() => s.links = Some(Links::start(Net::attached(&s.known.id), peers, |e| post(move |app| app.sync_event(e)))),
            _ => s.links = None,
        }
    }

    /// (The ledger first: if it all ends in between, something comes once more. The other way round it would be missing.)
    fn sync_save(&mut self) {
        static NEXT: Mutex<Option<(Ledger, Known)>> = Mutex::new(None);
        static FILES: Mutex<()> = Mutex::new(());
        self.sync.unsaved = None;
        *NEXT.lock().unwrap() = Some((self.sync.ledger.clone(), self.sync.known.clone()));
        let write = || {
            let _one = FILES.lock();
            let next = NEXT.lock().unwrap().take();
            if let Some((ledger, known)) = next {
                if !ledger.epoch.is_empty() {
                    store::save("ledger.json", &ledger);
                }
                store::save("devices.json", &known);
            }
        };
        if self.sync.links.is_none() { write() } else { drop(std::thread::spawn(write)) }
    }

    /// Now and then, and whenever something happened.
    pub fn sync_tick(&mut self) {
        // The page was closed: nobody is looked for any more.
        if self.sync.seen.is_some_and(|s| s.elapsed() > Duration::from_millis(2500)) && !matches!(self.sync.step, Step::Met(..) | Step::Asked(..)) {
            self.sync_rest();
        }
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        if STIRRED.swap(false, Ordering::Relaxed) {
            self.sync_notice();
            self.sync_push();
        }
        self.sync_tell_now(false);
        if self.sync.unsaved.is_some_and(|u| u.elapsed() > Duration::from_secs(3)) {
            self.sync_save();
        }
    }

    /// Before Yield quits.
    pub fn sync_end(&mut self) {
        if ON.load(Ordering::Relaxed) {
            self.sync_notice();
            self.sync.links = None;
            self.sync_save();
        }
    }

    pub fn sync_look_again(&self) {
        if let Some(l) = &self.sync.links {
            l.nudge();
        }
    }

    fn sync_rest(&mut self) {
        self.sync.talks.iter_mut().filter_map(Option::take).for_each(|t| t.stop());
        self.sync.number += 1;
        (self.sync.seen, self.sync.step) = (None, Step::Rest);
        self.sync.near.clear();
    }

    /// The page is open: looks for others that have it open, and can be found by them.
    fn sync_look(&mut self) {
        self.sync.seen = Some(Instant::now());
        if self.sync.talks.iter().any(Option::is_some) || !matches!(self.sync.step, Step::Rest) {
            return;
        }
        if self.sync.known.id.is_empty() {
            let Some(r) = nearby::random() else { return };
            self.sync.known.id = base64url(&r[..12]);
            self.sync_save();
        }
        let Some(key) = nearby::random() else { return };
        self.sync.key = Some(key);
        self.sync.number += 1;
        let (n, me, id) = (self.sync.number, carry::me(), self.sync.known.id.clone());
        let package = json!({ "attach": 1, "id": id, "name": me.name, "system": me.system, "key": base64url(&key) }).to_string().into_bytes();
        // (The one that waits comes first: it needs the door.)
        let waits = nearby::receive(Net::attaching(&id), me.clone(), move |e| post(move |app| app.sync_says(n, false, e)));
        let looks = nearby::send(Net::attaching(&id), me, json!({ "attach": 1 }), package, move |e| post(move |app| app.sync_says(n, true, e)));
        self.sync.talks = [Some(looks), Some(waits)];
    }

    fn sync_says(&mut self, n: u64, looks: bool, e: nearby::Event) {
        use nearby::Event;
        if n != self.sync.number {
            return;
        }
        let who = match &self.sync.step {
            Step::Picked(w) | Step::Met(w, _) | Step::Asked(w, _) => w.clone(),
            _ => Who::default(),
        };
        match e {
            Event::Found(all) => {
                self.sync.near = all;
                if self.sync.by_itself == "pick" && self.sync.up.is_empty() && !self.sync.near.is_empty() && matches!(self.sync.step, Step::Rest) {
                    self.sync_try("pick");
                }
            }
            Event::Met(w, number, _) if looks => self.sync.step = Step::Met(w, number),
            Event::Met(w, number, _) => {
                self.sync.step = Step::Asked(w, number);
                if self.sync.by_itself == "yes" {
                    self.sync_try("yes");
                }
            }
            Event::Sent => {
                if let Some(key) = self.sync.key.take() {
                    self.sync_attach(Attached { key: base64url(&key), name: who.name, system: who.system, ..Default::default() }, true);
                }
            }
            Event::Got(b) => {
                let v: Value = serde_json::from_slice(&b).unwrap_or_default();
                let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                let d = Attached { key: text("key"), id: text("id"), name: who.name, system: who.system, ..Default::default() };
                if v["attach"] == 1 && d.pair().is_some() {
                    self.sync_attach(d, false);
                }
            }
            Event::Failed(why) => {
                // (The one that waits goes on by itself; if it can't, looking still works.)
                let said = match why {
                    Broke::No => tf("{0} said no", &[&who.name]),
                    Broke::Gone if who.name.is_empty() => t("The other device went away").into(),
                    Broke::Gone => tf("{0} can't be reached", &[&who.name]),
                    Broke::Other => t("One of the two needs an update of Yield").into(),
                    Broke::Network(e) => {
                        store::log(&format!("sync: {e}"));
                        t("Yield can't open a connection in this network").into()
                    }
                };
                if looks || matches!(self.sync.step, Step::Asked(..)) {
                    self.sync_rest();
                    self.sync.step = Step::Failed(said);
                }
            }
            _ => {}
        }
    }

    fn sync_attach(&mut self, d: Attached, asked: bool) {
        self.sync_rest();
        // (As it was before, on the disk: whatever goes wrong, nothing is lost. It can be opened in Your data.)
        store::save("before-sync.json", &self.package());
        let s = &mut self.sync;
        s.known.devices.retain(|x| x.key != d.key && (d.id.is_empty() || x.id != d.id));
        s.known.left.retain(|x| d.id.is_empty() || x.id != d.id);
        let name = d.name.clone();
        s.known.devices.push(Attached { library: (true, 1), remote: (true, 1), look: (false, 1), ..d });
        if s.ledger.epoch.is_empty() {
            s.ledger = Ledger::new(&s.known.id, nearby::random().map(|r| base64url(&r[..9])).unwrap_or_else(store::now_iso));
            let all = self.sync_all();
            self.sync.ledger.notice(&all, now(), Some(if asked { 2 } else { 1 }));
        }
        self.sync_save();
        self.sync_connect();
        self.done(&tf("Synced with {0}", &[&name]));
    }

    /// Not attached any more. What's in the library stays on both.
    fn sync_let_go(&mut self, called: &str, tell: bool) {
        let Some(n) = self.sync.known.devices.iter().position(|d| d.called() == called) else { return };
        let d = self.sync.known.devices.remove(n);
        self.far_stop(called);
        let told = tell && self.sync_say(called, json!({ "bye": true }));
        if tell && !told {
            self.sync.known.left.push(d.clone());
            let n = self.sync.known.left.len();
            self.sync.known.left.drain(..n.saturating_sub(8));
        }
        self.sync_save();
        if !tell {
            self.tell(&tf("{0} doesn't sync any more", &[&d.name]));
        }
        if self.sync.known.devices.is_empty() {
            (self.sync.ledger, self.sync.known.held) = Default::default();
            let _ = std::fs::remove_file(store::DATA.join("ledger.json"));
            self.sync_save();
        }
        // (What was just said has to get out first.)
        let wait = if told { 400 } else { 0 };
        crate::app::spawn(move || std::thread::sleep(Duration::from_millis(wait)), |app, _| app.sync_connect());
    }

    fn sync_switch(&mut self, called: &str, what: &str, on: bool) {
        let Some(d) = self.sync.known.devices.iter_mut().find(|d| d.called() == called) else { return };
        let to = match what { "library" => &mut d.library, "remote" => &mut d.remote, _ => &mut d.look };
        *to = (on, now());
        let v = d.switches();
        if what == "remote" && !on {
            self.far_stop(called);
        }
        if what == "look" && on {
            // (Whoever turns it on shows the others how it's done, as long as nothing was changed since they know each other.)
            self.sync.ledger.weigh(|k| k.starts_with("look/"), 3);
        }
        self.sync_save();
        self.sync_say(called, json!({ "switch": v }));
        self.sync_hello(called);
    }

    /// What a device is called, and its system.
    pub fn sync_who(&self, called: &str) -> Option<(String, String)> {
        self.sync.known.devices.iter().find(|d| d.called() == called).map(|d| (d.name.clone(), d.system.clone()))
    }

    /// Whether what's clicked gets there right now.
    pub fn sync_reaches(&self) -> bool {
        self.sync.driving.as_ref().is_some_and(|d| self.sync.up.contains_key(d))
    }

    /// The devices that may be controlled: (which one, its name, its system, whether it's there).
    pub fn sync_remotes(&self) -> Vec<(String, String, String, bool)> {
        self.sync.known.devices.iter().filter(|d| d.remote.0).map(|d| (d.called(), d.name.clone(), d.system.clone(), self.sync.up.get(&d.called()).is_some_and(|u| u.greeted))).collect()
    }

    fn sync_hello(&mut self, called: &str) {
        let Some(d) = self.sync.known.devices.iter().find(|d| d.called() == called) else { return };
        let me = carry::me();
        let heard: Option<Vec<u32>> = d.library.0.then(|| self.listening.iter().map(print).collect());
        let v = json!({ "hello": {
            "v": 1, "id": self.sync.known.id, "name": me.name, "system": me.system, "epoch": self.sync.ledger.epoch,
            "have": { "epoch": d.epoch, "library": d.got[0], "look": d.got[1] }, "switch": d.switches(), "now": now(), "heard": heard,
            "stats": d.library.0.then(|| json!({ "seconds": self.stats.seconds, "plays": self.stats.plays, "since": self.stats.since })),
        } });
        self.sync_say(called, v);
    }

    fn sync_event(&mut self, e: link::Event) {
        match e {
            link::Event::Up(name, at) => {
                if self.sync.known.left.iter().any(|d| d.called() == name) {
                    self.sync_say(&name, json!({ "bye": true }));
                    self.sync.known.left.retain(|d| d.called() != name);
                    return self.sync_save();
                }
                let Some(d) = self.sync.known.devices.iter_mut().find(|d| d.called() == name) else { return };
                (d.at, d.seen) = (at.to_string(), store::now_iso());
                self.sync.up.insert(name.clone(), Up::default());
                self.sync_notice();
                self.sync_hello(&name);
            }
            link::Event::Down(name) => {
                self.sync.up.remove(&name);
                self.far_gone(&name);
                if let Some(d) = self.sync.known.devices.iter_mut().find(|d| d.called() == name) {
                    d.seen = store::now_iso();
                    self.sync_save();
                }
            }
            link::Event::Said(name, v) => self.sync_heard(&name, v),
        }
        self.actions.push(crate::app::WindowAction::State);
    }

    fn sync_heard(&mut self, name: &str, mut v: Value) {
        let Some(n) = self.sync.known.devices.iter().position(|d| d.called() == name) else { return };
        if v["bye"] == true {
            return self.sync_let_go(name, false);
        }
        let take = |d: &mut Attached, v: &Value| {
            let mut changed = false;
            for (what, mine) in [("library", &mut d.library), ("remote", &mut d.remote), ("look", &mut d.look)] {
                if let Ok(s) = serde_json::from_value::<Switch>(v[what].clone()) {
                    if s.1 > mine.1 {
                        changed |= mine.0 != s.0;
                        *mine = s;
                    }
                }
            }
            changed
        };
        if v["hello"].is_object() {
            let h = v["hello"].take();
            let text = |v: &Value| v.as_str().unwrap_or_default().chars().take(60).collect::<String>();
            let d = &mut self.sync.known.devices[n];
            take(d, &h["switch"]);
            (d.id, d.name, d.system) = (text(&h["id"]), text(&h["name"]), text(&h["system"]));
            let new = d.epoch.is_empty();
            if d.epoch != text(&h["epoch"]) {
                (d.epoch, d.got) = (text(&h["epoch"]), [0; 2]);
            }
            let (id, key, library) = (d.id.clone(), d.key.clone(), d.library.0);
            // (It was attached before, and then again.)
            self.sync.known.devices.retain(|x| x.id != id || x.key == key);
            let have = &h["have"];
            let same = have["epoch"] == self.sync.ledger.epoch.as_str();
            let up = self.sync.up.entry(name.into()).or_default();
            up.sent = if same { [have["library"].as_u64().unwrap_or(0), have["look"].as_u64().unwrap_or(0)] } else { [0; 2] };
            (up.greeted, up.said, up.at) = (true, 0, None);
            up.new |= new;
            if new && library {
                let (theirs, mine) = (&h["stats"], &mut self.stats);
                mine.seconds = mine.seconds.max(theirs["seconds"].as_f64().unwrap_or(0.0));
                mine.plays = mine.plays.max(theirs["plays"].as_u64().unwrap_or(0) as _);
                if let Some(s) = theirs["since"].as_str().filter(|s| s.len() >= 10 && (mine.since.is_empty() || **s < *mine.since)) {
                    mine.since = s.into();
                }
            }
            self.sync_save();
            self.sync_push_to(name);
            if let (true, Some(heard)) = (library, h["heard"].as_array()) {
                let heard: HashSet<u32> = heard.iter().filter_map(|h| h.as_u64().map(|h| h as u32)).collect();
                let missing: Vec<Listen> = self.listening.iter().filter(|l| !heard.contains(&print(l))).cloned().collect();
                for part in missing.chunks(200) {
                    self.sync_say(name, json!({ "plays": part }));
                }
            }
            let off = h["now"].as_u64().map_or(0, |t| t.abs_diff(now())) / 60_000;
            if off >= 3 {
                store::log(&format!("sync: the clocks are {off} minutes apart"));
            }
            self.sync_tell_now(true);
        } else if v["switch"].is_object() {
            if take(&mut self.sync.known.devices[n], &v["switch"]) {
                if !self.sync.known.devices[n].remote.0 {
                    self.far_stop(name);
                }
                self.sync_save();
                self.sync_hello(name);
            }
        } else if v["changes"].is_object() {
            let c = v["changes"].take();
            let g = usize::from(c["group"] == "look");
            let d = self.sync.known.devices[n].clone();
            if !d.on(GROUPS[g]) {
                return;
            }
            let list: Vec<Change> = carry::each::<Change>(&c["list"]).into_iter().filter(|c| Group::of(&c.k) == GROUPS[g] && c.k.len() < 2000).collect();
            if let Some(up) = self.sync.up.get_mut(name) {
                up.theirs.extend(list.iter().map(|c| (c.k.clone(), c.t)));
            }
            self.sync_apply(list, &d.name, false);
            if let Some(d) = self.sync.known.devices.iter_mut().find(|d| d.called() == name) {
                d.got[g] = c["upto"].as_u64().unwrap_or(d.got[g]);
            }
            self.sync_save();
            self.sync_push();
        } else if v["plays"].is_array() {
            if self.sync.known.devices[n].library.0 {
                self.sync_plays(&v["plays"], name);
            }
        } else if v["now"].is_object() {
            if self.sync.known.devices[n].remote.0 {
                self.sync.there.insert(name.into(), Far::read(&v["now"]));
                if self.sync.driving.as_deref() == Some(name) {
                    self.far_turned();
                }
            }
        } else if v["at"].is_number() && v["do"].is_null() {
            // (Orders can have a place in them, too.)
            if let Some(f) = self.sync.there.get_mut(name) {
                f.moved(&v);
            }
        } else if v["do"].is_string() && self.sync.known.devices[n].remote.0 {
            self.sync_do(&v);
            self.sync_tell_now(false);
        }
    }

    // ------------------------------------------------------------ being controlled

    /// What's on, for a phone that controls it.
    fn sync_now(&self) -> Value {
        json!({
            "song": self.current.as_ref().map(crate::far::taken), "liked": self.current.as_ref().is_some_and(|s| self.liked_keys.contains(&s.key())), "playing": self.playing_here() || self.resolving && !self.hold, "length": self.length,
            "volume": self.set.volume, "shuffle": u8::from(self.shuffle) + u8::from(self.shuffle && self.smart), "repeat": self.repeat as u8,
            "queue": self.coming_here(60).iter().map(|(s, queued, at)| json!({ "song": crate::far::taken(s), "queued": queued, "at": at })).collect::<Vec<_>>(),
            "lists": self.playlists.iter().map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>(),
        })
    }

    fn sync_tell_now(&mut self, again: bool) {
        let who: Vec<String> = self.sync.known.devices.iter().filter(|d| d.remote.0).map(|d| d.called()).filter(|n| self.sync.up.get(n).is_some_and(|u| u.greeted)).collect();
        if who.is_empty() {
            return;
        }
        let (v, at, playing) = (self.sync_now(), self.position_here(), self.playing_here());
        let h = mark(v.to_string());
        for name in who {
            let up = self.sync.up.get_mut(&name).unwrap();
            let moved = up.at.is_none_or(|(a, since, on)| on != playing || (a + if on { since.elapsed().as_secs_f64() * self.set.speed } else { 0.0 } - at).abs() > 1.2);
            if up.said != h || again {
                let mut v = v.clone();
                v["at"] = at.into();
                v["speed"] = self.set.speed.into();
                (up.said, up.at) = (h, Some((at, Instant::now(), playing)));
                self.sync_say(&name, json!({ "now": v }));
            } else if moved {
                up.at = Some((at, Instant::now(), playing));
                self.sync_say(&name, json!({ "at": at, "playing": playing }));
            }
        }
    }

    /// Somebody controls this PC. (Whoever it controls itself has nothing to do with that.)
    fn sync_do(&mut self, v: &Value) {
        let driving = self.sync.driving.take();
        self.sync_obey(v);
        self.sync.driving = driving;
    }

    fn sync_obey(&mut self, v: &Value) {
        let (n, on) = (|k: &str| v[k].as_u64().unwrap_or(0) as usize, |k: &str| v[k] == true);
        match v["do"].as_str().unwrap_or_default() {
            "toggle" => self.toggle_play(),
            "play" if !self.playing() => self.toggle_play(),
            "pause" if self.playing() => self.toggle_play(),
            "next" => self.skip(true),
            "previous" => self.previous(),
            "seek" => self.seek(v["at"].as_f64().unwrap_or(0.0)),
            "volume" => self.set_volume(v["to"].as_f64().unwrap_or(self.set.volume)),
            "shuffle" => self.toggle_shuffle(),
            "repeat" => self.cycle_repeat(),
            "like" => {
                if let Some(s) = self.current.clone().filter(|s| v["key"].as_str().is_none_or(|k| k == s.key() || k == Track { local_path: None, ..(**s).clone() }.key())) {
                    self.toggle_like(&s);
                }
            }
            "keep" => {
                if let (Some(s), Some(list)) = (self.current.clone(), v["list"].as_str()) {
                    self.add_to(list, &[s]);
                }
            }
            "go" => self.play_coming(on("queued"), n("at")),
            "take" => self.take_out(on("queued"), n("at")),
            "move" => self.move_coming(n("from"), n("to")),
            "add" => self.queue(carry::songs(&v["songs"]), on("next")),
            "clear" => self.clear_queue(),
            "start" => {
                let songs = carry::songs(&v["songs"]);
                if let Some(shuffled) = v["shuffled"].as_bool() {
                    self.play_all(songs, shuffled);
                } else if !songs.is_empty() {
                    let at = v["at"].as_u64().map(|n| (n as usize).min(songs.len() - 1));
                    self.play_list(songs, at, on("picked"));
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- the page

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    app.sync_look();
    let p = ui.p;
    if let Some((from, held)) = app.sync.known.held.clone() {
        r.label(ui, "Should this go here, too?");
        r.card(ui);
        let songs = held.iter().filter(|c| c.k.starts_with("like/") || c.k.starts_with("in/")).count();
        let lists = held.iter().filter(|c| c.k.starts_with("list/")).count();
        r.row(ui, &icons::REMOVE, &tf("{0} removed a lot at once", &[&from]), &tf("{0} songs and {1} playlists. Nothing was removed here yet", &[&songs, &lists]), 0.0);
        if let Some(yes) = carry::two_of(ui, r, "Remove here too", "Keep them") {
            app.sync_held(yes);
        }
    }
    match app.sync.step.clone() {
        Step::Asked(w, number) => {
            r.label(ui, "A device wants to sync");
            r.card(ui);
            r.row(ui, carry::picture_of(&w.system), &tf("{0} wants to sync with this device", &[&w.name]), "Only say yes if that's your device, and if it shows the same number. You can always unsync:", 0.0);
            carry::the_number(ui, r, &number);
            if let Some(yes) = carry::two_of(ui, r, "Sync", "Decline") {
                if let Some(t) = &app.sync.talks[1] {
                    t.answer(yes);
                }
                if !yes {
                    app.sync.step = Step::Rest;
                }
            }
        }
        Step::Failed(why) => {
            r.label(ui, "That didn't work");
            r.card(ui);
            if r.button(ui, &icons::ABOUT, &why, "Nothing was changed. You can try again", (None, "OK")) {
                app.sync.step = Step::Rest;
            }
        }
        _ => {}
    }

    for d in app.sync.known.devices.clone() {
        let (name, up) = (d.called(), app.sync.up.get(&d.called()).is_some_and(|u| u.greeted));
        r.within((name.bytes().fold(7u32, |h, b| h.wrapping_mul(31) + b as u32) % 250) as u8 + 1);
        r.card(ui);
        let about = if up { t("Connected").to_string() } else { t("Not in this network right now. It catches up when it's back").into() };
        if r.sure(ui, carry::picture_of(&d.system), &d.name, &about, (None, "Unsync"), "Unsync?") {
            app.sync_let_go(&name, true);
        }
        let (mut library, mut remote, mut look) = (d.library.0, d.remote.0, d.look.0);
        if r.switch(ui, &icons::LIBRARY, "Library Sync", "Liked songs, playlists, saved albums, artists you follow, your history and recommendations", &mut library) {
            app.sync_switch(&name, "library", library);
        }
        if r.switch(ui, &icons::PLAY, "Remote Control", "See what plays on your other device, control it, and add songs to its queue. It can do the same here", &mut remote) {
            app.sync_switch(&name, "remote", remote);
        }
        if r.switch(ui, &icons::PALETTE, "Appearance Sync", "Theme, colors, fonts and everything else you see. If you turn it on here, this device's look goes first", &mut look) {
            app.sync_switch(&name, "look", look);
        }
    }
    r.within(0);

    r.label(ui, "Add a device");
    r.card(ui);
    let waits = |ui: &mut Ui, r: &mut Rows, title: &str, about: &str| {
        let y = r.y();
        r.row(ui, &icons::NOTHING, title, about, 0.0);
        ui.spinner(r.x() + 37.0, (y + r.y()) / 2.0, 8.5, ui.p.text);
    };
    match &app.sync.step {
        Step::Picked(w) => waits(ui, r, &tf("Asking {0}…", &[&w.name]), ""),
        Step::Met(w, number) => {
            waits(ui, r, &tf("Waiting for a yes on {0}", &[&w.name]), "It has to show the same number:");
            carry::the_number(ui, r, number);
        }
        _ => {
            waits(ui, r, "Looking for your devices…", "Open Yield on the other one and go to Settings, Device Sync. Both have to be in the same Wi-Fi");
            let known: HashSet<String> = app.sync.up.keys().filter_map(|n| app.sync.known.devices.iter().find(|d| d.called() == *n)).map(|d| d.id.clone()).collect();
            let near = app.sync.near.clone();
            for (n, d) in near.iter().enumerate().filter(|(_, d)| !known.contains(&d.from)) {
                let w = ui.small_width(t("Sync"), false);
                let (right, mid) = r.row(ui, carry::picture_of(&d.who.system), &d.who.name, carry::called(&d.who.system), w + 10.0);
                if ui.small(id(("sync with", n)), t("Sync"), None, rect(right - w, mid - 18.0, w, 36.0), true, false) {
                    if let Some(t) = &app.sync.talks[0] {
                        t.pick(d.clone());
                    }
                    app.sync.step = Step::Picked(d.who.clone());
                }
            }
        }
    }
    r.words(ui, t("You can unsync a device at any time. Everything goes straight from one of your devices to the other, encrypted, and never to a server."), 21.0, 12.0, p.subtle);
    r.go(14.0);
}

/// For tests with two Yields next to each other: picks the first one that's found, says yes, turns a switch, and says how things are.
impl App {
    pub fn sync_try(&mut self, what: &str) {
        let first = self.sync.known.devices.first().map(|d| d.called()).unwrap_or_default();
        match what.split_once(',').unwrap_or((what, "")) {
            ("pick", _) => {
                if let (Some(t), Some(d)) = (&self.sync.talks[0], self.sync.near.first()) {
                    t.pick(d.clone());
                    self.sync.step = Step::Picked(d.who.clone());
                }
            }
            ("itself", how) => self.sync.by_itself = how.into(),
            ("yes", _) => self.sync.talks[1].iter().for_each(|t| t.answer(true)),
            ("switch", how) => {
                let (what, on) = how.split_once('=').unwrap_or((how, "on"));
                self.sync_switch(&first, what, on == "on");
            }
            ("say", how) => drop(self.sync_say(&first, serde_json::from_str(&how.replace('\'', "\"")).unwrap_or_default())),
            ("held", how) => self.sync_held(how == "remove"),
            ("unsync", _) => self.sync_let_go(&first, true),
            ("unlike", n) => {
                let all: Vec<Song> = self.liked.iter().take(n.parse().unwrap_or(1)).cloned().collect();
                all.iter().for_each(|s| self.toggle_like(s));
            }
            ("like", title) => self.toggle_like(&Arc::new(Track { title: title.into(), artist: "Test".into(), ..Default::default() })),
            ("look", to) => {
                self.set.look = to.into();
                self.reload_look();
                self.save_settings();
            }
            ("delete", n) => {
                let all: Vec<String> = self.playlists.iter().take(n.parse().unwrap_or(1)).map(|p| p.id.clone()).collect();
                all.iter().for_each(|p| self.delete_playlist(p));
            }
            ("drop", _) => {
                let (id, s) = (self.playlists[0].id.clone(), self.playlists[0].tracks[0].clone());
                self.remove_from(&id, &s);
            }
            // This one controls the first device: "drive", "drive,off", "do,toggle", "do,next", "do,shuffled", "do,liked", "do,queue", "do,clear", "do,loud".
            ("drive", how) => self.drive((how != "off").then_some(first)),
            ("do", how) => match how {
                "toggle" => self.toggle_play(),
                "next" => self.skip(true),
                "list" => self.play_list(self.playlists[0].tracks.clone(), Some(2), false),
                "shuffled" => self.play_all(self.playlists[1].tracks.clone(), true),
                "liked" => if let Some(s) = self.now_song() { self.toggle_like(&s) },
                "queue" => self.queue(self.liked.iter().take(2).cloned().collect(), true),
                "clear" => self.clear_queue(),
                "loud" => self.set_volume(0.0),
                _ => self.seek(61.0),
            },
            _ => {}
        }
        let list = self.playlists.first().map(|p| format!("{} {}", p.name, p.tracks.len()));
        println!(
            "sync: {what}: step {}, near {}, attached {:?}, up {}, liked {} ({:?}), playlists {} ({list:?}), plays {}, hours {:.1}, look {}, theme {:?}, held {}, queue {}, playing {:?}, volume {}, shows {:?} {} at {:.0} of {:.0}, {} next, shuffle {}, liked {}",
            match &self.sync.step { Step::Rest => "rest".into(), Step::Picked(_) => "picked".into(), Step::Met(_, n) => format!("met {n}"), Step::Asked(_, n) => format!("asked {n}"), Step::Failed(w) => format!("failed {w}") },
            self.sync.near.len(), self.sync.known.devices.iter().map(|d| format!("{}/{} {}{}{} {:?}", d.name, d.system, d.library.0 as u8, d.remote.0 as u8, d.look.0 as u8, d.got)).collect::<Vec<_>>(), self.sync.up.values().filter(|u| u.greeted).count(),
            self.liked.len(), self.liked.first().map(|s| s.title.clone()), self.playlists.len(), self.listening.len(), self.stats.seconds / 3600.0, self.set.look, self.set.theme_id, self.sync.known.held.as_ref().map_or(0, |h| h.1.len()),
            self.up_next.len(), self.current.as_ref().map(|s| s.title.clone()), self.set.volume,
            self.now_song().map(|s| s.title.clone()), if self.playing() { "plays" } else { "rests" }, self.position(), self.now_length(), self.coming(400).len(), self.now_shuffle(), self.now_song().is_some_and(|s| self.is_liked(&s)),
        );
    }
}

/// For pictures: a phone that's attached, one that's near, one that asks.
impl App {
    pub fn pretend_sync(&mut self, what: &str) {
        let d = |name: &str, system: &str, n: u8| Attached { key: base64url(&[n; 32]), id: name.into(), name: name.into(), system: system.into(), library: (true, 1), remote: (true, 1), look: (n == 1, 1), ..Default::default() };
        self.sync.known.devices = vec![d("iPhone", "ios", 1), d("Pixel 9", "android", 2)];
        self.sync.up.insert(self.sync.known.devices[0].called(), Up { greeted: true, ..Default::default() });
        self.sync.near = vec![Device::pretend("Living room PC", "windows")];
        self.sync.talks = [Some(Default::default()), None];
        self.sync.seen = Some(Instant::now());
        if what == "drive" {
            let all: Vec<Value> = self.liked.iter().skip(2).take(14).map(crate::far::taken).collect();
            let name = self.sync.known.devices[0].called();
            let queue: Vec<Value> = all.iter().skip(1).enumerate().map(|(n, s)| json!({ "song": s, "queued": n < 2, "at": n })).collect();
            self.sync.there.insert(name.clone(), Far::read(&json!({ "song": all[0], "liked": true, "playing": true, "length": 200.0, "volume": 0.6, "shuffle": 1, "repeat": 0, "at": 84.0, "speed": 1.0, "queue": queue })));
            self.sync.driving = Some(name);
            self.far_turned();
        }
        if what == "asked" {
            self.sync.known.devices.clear();
            self.sync.step = Step::Asked(Who { name: "iPhone".into(), system: "ios".into() }, "482 913".into());
        }
        if what == "held" {
            self.sync.known.held = Some(("iPhone".into(), (0..120).map(|n| Change { k: format!("like/{n}"), t: 1, d: "x".into(), v: None }).collect()));
        }
    }
}
