// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Accounts at other services that were linked while Settings had a page for that. Nothing new can be linked, but whoever
//! has one keeps it: the public playlists on that profile stay up to date in the library until it's unlinked.

use crate::app::{App, post, spawn};
use crate::lang::tf;
use crate::links::{self, Link};
use crate::model::*;
use crate::net::{self, Result};
use crate::services::Service;
use crate::{store, ytm};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// An account whose playlists are in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Linked {
    pub service: String,
    /// The profile's address.
    pub who: String,
    pub name: String,
    pub picture: Option<String>,
    pub lists: Vec<Entry>,
    /// Taken out of the library here: they don't come back.
    pub left: Vec<String>,
    pub at: String,
}

/// A playlist there, and what it's called in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Entry {
    pub there: String,
    pub here: String,
}

impl Linked {
    pub fn service(&self) -> Option<Service> {
        crate::services::ALL.into_iter().find(|s| s.name() == self.service)
    }
}

struct Found {
    /// Everything that's there is in `lists`: what isn't is gone.
    whole: bool,
    name: String,
    picture: Option<String>,
    /// Its name there, and what opens it.
    lists: Vec<(String, Link)>,
}

/// What a page says about itself: og:title, og:image.
fn og(html: &str, what: &str) -> Option<String> {
    let at = html.find(&format!("property=\"og:{what}\""))?;
    let rest = &html[at..at + html[at..].find('>')?];
    let from = rest.find("content=\"")? + 9;
    Some(net::unescape_html(&rest[from..from + rest[from..].find('"')?]))
}

/// The public playlists on a profile's page.
fn read_profile(s: Service, url: &str) -> Result<Found> {
    let own = |name: Option<String>| name.filter(|n| !n.is_empty()).unwrap_or_else(|| url.rsplit('/').next().unwrap_or("").trim_start_matches('@').into());
    let (name, picture, lists): (_, _, Vec<(String, Link)>) = match s {
        Service::Spotify => {
            let html = net::get_text(url, &[])?;
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, "href=\"/playlist/").into_iter().map(|id| (id.clone(), (Link::Spotify { kind: "playlist".into(), id }))).collect())
        }
        Service::YouTube => {
            let html = net::get_text(&format!("{url}/playlists"), &[("Accept-Language", "en"), ("Cookie", "SOCS=CAI")])?;
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, "\"playlistId\":\"").into_iter().filter(|i| i.starts_with("PL")).map(|id| (id.clone(), (Link::Playlist(id)))).collect())
        }
        Service::SoundCloud => {
            let html = net::get_text(&format!("{url}/sets"), &[])?;
            let who = url.rsplit('/').next().unwrap_or("");
            (own(og(&html, "title")), og(&html, "image"), all_after(&html, &format!("href=\"/{who}/sets/")).into_iter().map(|id| (id.clone(), (Link::SoundCloud { kind: "playlist".into(), url: format!("{url}/sets/{id}") }))).collect())
        }
        Service::Deezer => {
            let id = url.rsplit('/').next().unwrap_or("");
            let me = net::get_json(&format!("https://api.deezer.com/user/{id}"), &[])?;
            let v = net::get_json(&format!("https://api.deezer.com/user/{id}/playlists?limit=200"), &[])?;
            let lists = v["data"].as_array().into_iter().flatten().filter(|p| p["public"] != false && p["nb_tracks"].as_u64() != Some(0)).filter_map(|p| p["id"].as_u64()).map(|id| (id.to_string(), (Link::Deezer { kind: "playlist".into(), id: id.to_string() }))).collect();
            (own(me["name"].as_str().map(Into::into)), me["picture_medium"].as_str().map(Into::into), lists)
        }
        _ => return net::other(""),
    };
    if lists.is_empty() {
        return net::other("no public playlists on that profile");
    }
    // (The other pages show the first few only.)
    Ok(Found { whole: s == Service::Deezer, name, picture, lists })
}

/// Every id that comes after some words, once each, in their order.
fn all_after(html: &str, words: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    html.split(words).skip(1).filter_map(|p| p.split(['"', '?', '\\', '/', '&']).next()).filter(|i| !i.is_empty() && i.len() < 200).filter(|i| seen.insert(i.to_string())).map(Into::into).collect()
}

fn open(l: &Linked, link: &Link) -> Result<Page> {
    let Link::Playlist(id) = link else { return links::open(link, &|_, _| {}) };
    let mut p = ytm::playlist(id, 1000)?;
    // (For a channel's own playlists, YouTube says the year where the name would be.)
    if let Some(c) = p.collection.as_mut().filter(|_| !l.name.is_empty()) {
        c.owner = l.name.clone();
    }
    Ok(p)
}

// ---------------------------------------------------------------- in the app

/// Fetches what's new in an account; each playlist is in the library as soon as it's here.
fn bring(mut l: Linked, found: Found) {
    let there: Option<HashSet<String>> = found.whole.then(|| found.lists.iter().map(|x| x.0.clone()).collect());
    let known: HashSet<String> = l.lists.iter().map(|e| e.there.clone()).chain(l.left.iter().cloned()).collect();
    let new: Vec<(String, Link)> = found.lists.into_iter().filter(|x| !known.contains(&x.0)).collect();
    (l.name, l.picture, l.at) = (found.name, found.picture, store::now_iso());
    let mine = l.clone();
    post(move |app| app.linked_now(mine, there));
    for (id, link) in new.into_iter().rev() {
        let (page, who) = (open(&l, &link), l.who.clone());
        post(move |app| app.linked_list(&who, id, page.ok()));
        std::thread::sleep(Duration::from_millis(150));
    }
    post(|app| {
        app.save_linked();
        store::save("library-tracks.json", &app.imported);
        app.save_settings();
    });
}

impl App {
    pub fn save_linked(&self) {
        store::save("linked.json", &self.linked);
    }

    fn linked_now(&mut self, mut l: Linked, there: Option<HashSet<String>>) {
        // (Unlinked while its page was read: it stays that way.)
        if !self.linked.iter().any(|o| o.who == l.who) {
            return;
        }
        // What's gone there is gone here.
        if let Some(there) = there {
            let (stay, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut l.lists).into_iter().partition(|e| there.contains(&e.there));
            self.drop_lists(&gone.into_iter().map(|e| e.here).collect::<Vec<_>>());
            l.lists = stay;
        }
        if let Some(o) = self.linked.iter_mut().find(|o| o.who == l.who) {
            *o = Linked { left: o.left.clone(), ..l };
        }
        self.save_linked();
    }

    fn linked_list(&mut self, who: &str, there: String, page: Option<Page>) {
        let Some(p) = page else { return };
        let Some(c) = p.collection.filter(|_| !p.songs.is_empty()) else { return };
        let Some(l) = self.linked.iter_mut().find(|l| l.who == who) else { return };
        if l.lists.iter().any(|e| e.there == there) {
            return;
        }
        // One that was in the library before stays when the account is unlinked.
        let had = self.set.saved_collections.iter().any(|k| k.id == c.id);
        l.left.retain(|x| *x != there);
        l.lists.push(Entry { there, here: if had { String::new() } else { c.id.clone() } });
        if !had {
            self.imported.insert(c.id.clone(), p.songs);
            self.set.saved_collections.insert(0, Collection { added: Some(store::now_iso()), ..c });
        }
    }

    fn drop_lists(&mut self, gone: &[String]) {
        if gone.iter().all(String::is_empty) {
            return;
        }
        self.set.saved_collections.retain(|c| !gone.contains(&c.id));
        for g in gone {
            self.imported.remove(g);
        }
        store::save("library-tracks.json", &self.imported);
        self.save_settings();
    }

    /// Taken out of the library by hand: it doesn't come back with the next look.
    pub fn forget_linked(&mut self, id: &str) {
        for l in &mut self.linked {
            if let Some(at) = l.lists.iter().position(|e| e.here == id) {
                let e = l.lists.remove(at);
                l.left.push(e.there);
            }
        }
        self.save_linked();
    }

    pub fn unlink(&mut self, who: &str) {
        let Some(at) = self.linked.iter().position(|l| l.who == who) else { return };
        let l = self.linked.remove(at);
        self.drop_lists(&l.lists.iter().map(|e| e.here.clone()).collect::<Vec<_>>());
        self.save_linked();
        self.done(&tf("{0} isn't linked any more", &[&l.service]));
    }

    /// Whether anything changed there: after the start, and every few hours.
    pub fn look_at_linked(&mut self) {
        if self.linked.is_empty() || net::gone() || self.linked_look.is_some_and(|t| t.elapsed() < Duration::from_secs(4 * 3600)) {
            return;
        }
        self.linked_look = Some(Instant::now());
        let all = self.linked.clone();
        let work = move || {
            for l in all {
                let Some(s) = l.service() else { continue };
                match read_profile(s, &l.who) {
                    Ok(f) => bring(l, f),
                    Err(e) => store::log(&format!("{} couldn't be looked at: {e}", l.service)),
                }
            }
        };
        spawn(work, |_, ()| {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_once_each() {
        assert_eq!(all_after(r#"<a href="/playlist/A1"><a href="/playlist/B2?x"><a href="/playlist/A1">"#, "href=\"/playlist/"), ["A1", "B2"]);
        assert_eq!(og(r#"<meta property="og:title" content="A &amp; B"/>"#, "title").as_deref(), Some("A & B"));
    }

    /// The services' own profiles, over the internet: `cargo test real_profiles -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_profiles() {
        for (s, url) in [(Service::Spotify, "https://open.spotify.com/user/spotify"), (Service::YouTube, "https://www.youtube.com/@NoCopyrightSounds"), (Service::SoundCloud, "https://soundcloud.com/soundcloud")] {
            let f = read_profile(s, url).unwrap();
            println!("{}: {} with {} playlists, a picture: {}", s.name(), f.name, f.lists.len(), f.picture.is_some());
            let p = open(&Linked::default(), &f.lists[0].1).unwrap();
            println!("  the first: {} ({} songs) by {}", p.title, p.songs.len(), p.subtitle);
            assert!(!p.songs.is_empty() && !f.name.is_empty());
        }
    }
}
