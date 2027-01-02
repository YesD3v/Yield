// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Following artists: their pages on YouTube Music are looked at now and then, and what wasn't there before is news.

use crate::app::{App, View, spawn};
use crate::lang::{t, tf};
use crate::model::*;
use crate::{net, store, taste, ytm};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Followed {
    pub id: String,
    pub name: String,
    pub image_url: Option<String>,
    /// You follow them; otherwise they're watched because you play them a lot.
    pub is_chosen: bool,
    /// What they had out already: ids, and "t:" and the title (the same album is sometimes put up again).
    pub seen: HashSet<String>,
    pub checked_utc: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Found {
    pub id: String,
    pub title: String,
    /// "Album", "Single" or "EP".
    pub kind: String,
    pub artist: String,
    pub artist_id: String,
    pub image_url: Option<String>,
    pub found_utc: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Releases {
    pub artists: Vec<Followed>,
    /// What came out lately, the latest first.
    pub found: Vec<Found>,
    pub checked_utc: String,
    #[serde(skip)]
    pub busy: bool,
    #[serde(skip)]
    looked: Option<Instant>,
}

/// What's new on an artist's page since the last look. The first look only remembers.
fn compare(a: &mut Followed, sections: &[Section], now: &str) -> Vec<Found> {
    let first = a.seen.is_empty();
    let (year, month) = (now.get(..4).and_then(|y| y.parse::<i32>().ok()).unwrap_or(0), now.get(5..7).and_then(|m| m.parse::<u32>().ok()).unwrap_or(1));
    let mut out = Vec::new();
    for i in sections.iter().filter(|s| s.title.contains("Album") || s.title.contains("Single")).flat_map(|s| &s.items) {
        let Some(id) = i.id.clone().filter(|_| i.kind == TileKind::Album) else { continue };
        let title = format!("t:{}", i.title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>());
        let known = a.seen.contains(&id) || a.seen.contains(&title);
        a.seen.insert(id.clone());
        a.seen.insert(title);
        // An old record that's only new to the page isn't news.
        let lately = i.subtitle.contains(&year.to_string()) || month <= 2 && i.subtitle.contains(&(year - 1).to_string());
        if known || first || !lately {
            continue;
        }
        let kind = if i.subtitle.contains("Single") { "Single" } else if i.subtitle.contains("EP") { "EP" } else { "Album" };
        out.push(Found { id, title: i.title.clone(), kind: kind.into(), artist: a.name.clone(), artist_id: a.id.clone(), image_url: i.image.clone(), found_utc: now.into() });
    }
    a.checked_utc = now.into();
    out
}

pub fn tile(f: &Found) -> Tile {
    Tile { kind: TileKind::Album, id: Some(f.id.clone()), title: f.title.clone(), subtitle: format!("{} · {}", f.artist, t(&f.kind)), by: f.artist.clone(), image: f.image_url.clone(), ..Default::default() }
}

pub const ROW: &str = "New from artists you follow";

impl App {
    pub fn follows(&self, id: &str) -> bool {
        self.releases.artists.iter().any(|a| a.id == id && a.is_chosen)
    }

    /// The bell on an artist's page.
    pub fn toggle_follow(&mut self) {
        let Some(id) = self.open.page.collection.as_ref().map(|c| c.id.clone()).filter(|_| self.open.page.is_artist) else { return };
        let (name, image) = (self.open.page.title.clone(), self.open.page.image.clone());
        if self.follows(&id) {
            self.releases.artists.retain(|a| a.id != id);
            self.tell(&tf("You won’t hear about {0}’s new music any more", &[&name]));
        } else {
            match self.releases.artists.iter_mut().find(|a| a.id == id) {
                Some(a) => a.is_chosen = true,
                None => self.releases.artists.insert(0, Followed { id: id.clone(), name: name.clone(), image_url: image, is_chosen: true, ..Default::default() }),
            }
            // What's out already is remembered right away: the next thing is new.
            let sections = self.open.page.sections.clone();
            if let Some(a) = self.releases.artists.iter_mut().find(|a| a.id == id) {
                compare(a, &sections, &store::now_iso());
            }
            self.set.new_music = true;
            self.save_settings();
            self.done(&tf("You’ll hear when {0} has something new", &[&name]));
        }
        store::save("releases.json", &self.releases);
    }

    pub fn unfollow(&mut self, id: &str) {
        self.releases.artists.retain(|a| a.id != id);
        store::save("releases.json", &self.releases);
    }

    /// A while after the start, then every few hours.
    pub fn watch_releases(&mut self) {
        let due = match self.releases.looked {
            None => self.started.elapsed() > Duration::from_secs(45),
            Some(l) => l.elapsed() > Duration::from_secs(2400),
        };
        if due && self.set.new_music {
            self.releases.looked = Some(Instant::now());
            if !net::is_offline() && crate::home::days_since(&self.releases.checked_utc) > 8.0 / 24.0 {
                self.check_releases(false);
            }
        }
    }

    pub fn check_releases(&mut self, asked: bool) {
        if std::mem::replace(&mut self.releases.busy, true) {
            return;
        }
        let mut r = self.releases.clone();
        // The artists you've played most in the last two months are watched as well, if that's wanted.
        let mut played: HashMap<String, (usize, String)> = HashMap::new();
        if self.set.new_music_from == "played" {
            for l in self.listening.iter().filter(|l| l.fraction > 0.4 && crate::home::days_since(&l.at_utc) < 60.0) {
                if let Some(a) = taste::split(&l.artist).into_iter().next() {
                    played.entry(a.to_lowercase()).or_insert((0, a)).0 += 1;
                }
            }
        }
        let mut names: Vec<(usize, String)> = played.into_values().filter(|p| p.0 >= 4).collect();
        names.sort_by(|a, b| b.0.cmp(&a.0));
        let work = move || {
            let mut keep = HashSet::new();
            for (_, name) in names.into_iter().take(12) {
                if let Some(a) = r.artists.iter().find(|a| a.name.eq_ignore_ascii_case(&name)) {
                    keep.insert(a.id.clone());
                } else if !crate::yt::YT.may_look_aside() {
                    continue; // (a search, and there were many: the next time)
                } else if let Some(f) = ytm::find_artist(&name).filter(|f| f.title.eq_ignore_ascii_case(&name)) {
                    let id = f.id.unwrap_or_default();
                    keep.insert(id.clone());
                    r.artists.push(Followed { id, name: f.title, image_url: f.image, ..Default::default() });
                }
            }
            r.artists.retain(|a| a.is_chosen || keep.contains(&a.id));
            if r.artists.is_empty() {
                return (r, vec![], None);
            }
            let (mut fresh, mut failed, mut why) = (Vec::new(), 0, None);
            r.artists.sort_by(|a, b| a.checked_utc.cmp(&b.checked_utc));
            for a in &mut r.artists {
                match ytm::releases(&a.id) {
                    Ok(s) => {
                        fresh.extend(compare(a, &s, &store::now_iso()));
                        failed = 0;
                    }
                    Err(e) => {
                        store::log(&format!("releases: {}: {e}", a.name));
                        failed += 1;
                        if failed >= 3 {
                            why = Some(e); // no connection: the rest another time
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(600)); // (no hurry)
            }
            if why.is_none() {
                r.checked_utc = store::now_iso();
            }
            r.found.retain(|f| crate::home::days_since(&f.found_utc) < 120.0 && fresh.iter().all(|n| n.id != f.id));
            r.found.splice(0..0, fresh.iter().cloned());
            (r, fresh, why)
        };
        spawn(work, move |app, (r, fresh, why)| {
            // (Someone may have been followed or let go of in the meantime.)
            let now = std::mem::take(&mut app.releases);
            let mut r = r;
            r.artists.retain(|a| !a.is_chosen || now.artists.iter().any(|n| n.id == a.id));
            r.artists.extend(now.artists.into_iter().filter(|n| n.is_chosen && !r.artists.iter().any(|a| a.id == n.id)).collect::<Vec<_>>());
            (r.busy, r.looked) = (false, now.looked);
            app.releases = r;
            store::save("releases.json", &app.releases);
            if !fresh.is_empty() {
                app.tell_releases(fresh);
            } else if asked && app.releases.artists.is_empty() {
                app.tell(t("Follow an artist first, with the bell on their page"));
            } else if let (true, Some(e)) = (asked, &why) {
                app.fail_by(t("Couldn't look for new music"), &e);
            } else if asked {
                app.done(t("Nothing new since the last time"));
            }
        });
    }

    fn tell_releases(&mut self, fresh: Vec<Found>) {
        let mut who: Vec<&str> = Vec::new();
        fresh.iter().for_each(|f| if !who.contains(&f.artist.as_str()) { who.push(&f.artist) });
        let line = match (fresh.len(), who.len()) {
            (1, _) => tf("New from {0}: “{1}”", &[&fresh[0].artist, &fresh[0].title]),
            (n, 1) => tf("{0} new releases from {1}", &[&n, &who[0]]),
            (_, 2) => tf("New music from {0} and {1}", &[&who[0], &who[1]]),
            (_, n) => tf("New music from {0}, {1} and {2} more", &[&who[0], &who[1], &(n - 2)]),
        };
        let one = (fresh.len() == 1).then(|| fresh[0].id.clone());
        self.offer(&line, move |a| a.go(one.map_or(View::Releases, View::Album)));
        self.balloon = Some((t("New music").into(), line));
    }

    /// Takes something out of the news. It stays known, so it doesn't come back.
    pub fn ignore_release(&mut self, id: &str) {
        let Some(at) = self.releases.found.iter().position(|f| f.id == id) else { return };
        let gone = self.releases.found.remove(at);
        store::save("releases.json", &self.releases);
        self.offer(&tf("“{0}” won't be shown here. Click to undo", &[&gone.title]), move |a| {
            let at = at.min(a.releases.found.len());
            a.releases.found.insert(at, gone);
            store::save("releases.json", &a.releases);
        });
    }

    /// Home's row of what came out in the last month.
    pub fn release_row(&self) -> Option<Section> {
        let items: Vec<Tile> = self.releases.found.iter().filter(|f| crate::home::days_since(&f.found_utc) < 30.0).map(tile).collect();
        (!items.is_empty()).then(|| Section { title: ROW.into(), subtitle: "As it comes out".into(), items, ..Default::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_wasnt_there_is_news() {
        let album = |id: &str, title: &str, sub: &str| Tile { kind: TileKind::Album, id: Some(id.into()), title: title.into(), subtitle: sub.into(), ..Default::default() };
        let page = |items: Vec<Tile>| vec![Section { title: "Albums".into(), items, ..Default::default() }];
        let mut a = Followed { name: "Ye".into(), ..Default::default() };
        let old = vec![album("1", "Donda", "Album · 2021")];
        assert!(compare(&mut a, &page(old.clone()), "2026-12-19T00:00:00Z").is_empty());
        let mut now = old;
        now.extend([album("2", "BULLY", "Album · 2026"), album("3", "Donda", "Album · 2026"), album("4", "Found tape", "Album · 1999"), album("5", "One", "Single · 2026")]);
        let new = compare(&mut a, &page(now.clone()), "2026-12-19T00:00:00Z");
        assert_eq!(new.iter().map(|f| (f.title.as_str(), f.kind.as_str())).collect::<Vec<_>>(), [("BULLY", "Album"), ("One", "Single")]);
        assert!(compare(&mut a, &page(now), "2026-12-19T00:00:00Z").is_empty());
    }
}
