// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Songs, playlists and pages. The saved shapes stay as they are, so a library can be carried over from any version.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

pub type Song = Arc<Track>;

/// Something large that's handed on without being copied, until somebody changes it: every frame looks at all of a page.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    /// Whether nothing was changed since this was handed on.
    pub fn same(&self, o: &Shared<T>) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> From<T> for Shared<T> {
    fn from(t: T) -> Self {
        Shared(Arc::new(t))
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

/// null reads as the default.
pub fn lenient<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Lengths are saved as "00:03:12.3450000".
pub mod span {
    use super::*;
    pub fn serialize<S: Serializer>(secs: &f64, s: S) -> Result<S::Ok, S::Error> {
        let ms = (secs.max(0.0) * 1000.0).round() as u64;
        let (h, m, sec, ms) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000);
        s.serialize_str(&if ms > 0 { format!("{h:02}:{m:02}:{sec:02}.{ms:03}0000") } else { format!("{h:02}:{m:02}:{sec:02}") })
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(Option::<String>::deserialize(d)?.map_or(0.0, |s| s.split(':').fold(0.0, |t, p| t * 60.0 + p.parse::<f64>().unwrap_or(0.0))))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Track {
    #[serde(deserialize_with = "lenient")]
    pub title: String,
    #[serde(deserialize_with = "lenient")]
    pub artist: String,
    #[serde(deserialize_with = "lenient")]
    pub album: String,
    /// In seconds; 0 when it isn't known.
    #[serde(with = "span")]
    pub duration: f64,
    pub spotify_id: Option<String>,
    /// None when unknown.
    pub is_explicit: Option<bool>,
    pub image_url: Option<String>,
    #[serde(rename = "YouTubeId")]
    pub youtube_id: Option<String>,
    /// A song from your own files.
    pub local_path: Option<String>,
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    /// Everyone on it, where the service says so by name; otherwise empty, and `everyone` reads them out of `artist`.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "lenient")]
    pub artists: Vec<Credit>,
    /// "496M plays", in lists of an artist's songs.
    #[serde(skip)]
    pub plays: String,
}

/// One of a song's artists.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Credit {
    pub name: String,
    pub id: Option<String>,
}

/// Names with a comma or an "&" in them that are one artist.
const ONE: [&str; 22] = [
    "tyler, the creator", "earth, wind & fire", "simon & garfunkel", "hall & oates", "daryl hall & john oates", "mumford & sons", "above & beyond", "chase & status",
    "crosby, stills & nash", "crosby, stills, nash & young", "emerson, lake & palmer", "blood, sweat & tears", "peter, paul & mary", "iron & wine", "angus & julia stone",
    "macklemore & ryan lewis", "now, now", "belle & sebastian", "she & him", "sam & dave", "coheed & cambria", "brooks & dunn",
];

/// "A, B & C feat. D" as its names.
pub fn names(line: &str) -> Vec<String> {
    names_between(line, &[", ", " & ", " feat. ", " ft. "])
}

/// The names on a line that has these between them.
pub fn names_between(line: &str, marks: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        let low = rest.to_lowercase();
        // (Lowercase letters can be longer than their capitals: only names that cut cleanly count.)
        let whole = ONE.iter().find(|o| low.starts_with(**o) && rest.is_char_boundary(o.len()) && !rest[o.len()..].starts_with(char::is_alphanumeric)).map(|o| o.len());
        let band = |at: usize| low.get(at + 3..).is_some_and(|r| r.starts_with("the ") || r.starts_with("his ") || r.starts_with("her "));
        let from = whole.unwrap_or(0);
        let cut = marks.iter().filter_map(|m| {
            let at = low.get(from..)?.match_indices(*m).map(|f| f.0 + from).find(|at| *m != " & " || !band(*at))?;
            Some((at, m.len()))
        }).min().filter(|c| low.len() == rest.len() && rest.is_char_boundary(c.0) && rest.is_char_boundary(c.0 + c.1));
        let (name, more) = match cut {
            Some((at, n)) => (&rest[..at], &rest[at + n..]),
            None => (rest, ""),
        };
        let name = name.trim().trim_end_matches(',');
        if !name.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.into());
        }
        rest = more.trim();
    }
    out
}

impl Track {
    /// Everyone on it, one by one.
    pub fn everyone(&self) -> Vec<Credit> {
        if !self.artists.is_empty() {
            return self.artists.clone();
        }
        names(&self.artist).into_iter().enumerate().map(|(n, name)| Credit { name, id: self.artist_id.clone().filter(|_| n == 0) }).collect()
    }

    /// Who a song is, the same across playlists.
    pub fn key(&self) -> String {
        if let Some(p) = &self.local_path {
            return format!("file:{}", p.to_lowercase());
        }
        if let Some(s) = &self.spotify_id {
            return format!("sp:{s}");
        }
        match &self.youtube_id {
            Some(y) if self.album == "YouTube" => format!("yt:{y}"),
            _ => format!("{}|{}", self.artist, self.title).to_lowercase(),
        }
    }

    pub fn primary_artist(&self) -> &str {
        self.artist.split(',').next().unwrap_or("").trim()
    }

    pub fn duration_text(&self) -> String {
        if self.duration > 0.0 { clock(self.duration) } else { String::new() }
    }
}

pub fn clock(secs: f64) -> String {
    let t = secs.max(0.0) as u64;
    if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) }
}

/// Stored by number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Playlist = 1,
    Album = 2,
    YouTubePlaylist = 4,
    MusicAlbum = 8,
    MusicPlaylist = 16,
    ApplePlaylist = 32,
    AppleAlbum = 64,
    SoundCloudPlaylist = 128,
    DeezerPlaylist = 256,
    DeezerAlbum = 512,
    AmazonPlaylist = 1024,
    AmazonAlbum = 2048,
}

impl Kind {
    pub fn is_album(self) -> bool {
        matches!(self, Kind::Album | Kind::MusicAlbum | Kind::AppleAlbum | Kind::DeezerAlbum | Kind::AmazonAlbum)
    }
}

impl Serialize for Kind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(*self as u32)
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match u32::deserialize(d)? {
            2 => Kind::Album,
            4 => Kind::YouTubePlaylist,
            8 => Kind::MusicAlbum,
            16 => Kind::MusicPlaylist,
            32 => Kind::ApplePlaylist,
            64 => Kind::AppleAlbum,
            128 => Kind::SoundCloudPlaylist,
            256 => Kind::DeezerPlaylist,
            512 => Kind::DeezerAlbum,
            1024 => Kind::AmazonPlaylist,
            2048 => Kind::AmazonAlbum,
            _ => Kind::Playlist,
        })
    }
}

/// A playlist or album somewhere else, kept in the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub owner: String,
    pub image_url: Option<String>,
    pub kind: Kind,
    pub added: Option<String>,
}

/// A playlist of your own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct UserPlaylist {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub description: String,
    #[serde(deserialize_with = "lenient")]
    pub author: String,
    pub cover_path: Option<String>,
    pub cover_url: Option<String>,
    pub tracks: Vec<Song>,
    pub created: Option<String>,
}

impl UserPlaylist {
    pub fn cover(&self) -> Option<String> {
        let own = self.cover_path.clone().or_else(|| self.cover_url.clone()).or_else(|| self.tracks.iter().find_map(|t| t.image_url.clone()));
        Some(match own {
            Some(w) if w.starts_with("wave:") => format!("{w}|{}", self.name),
            Some(u) => u,
            None => crate::presets::for_id(&self.id, &self.name),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileKind {
    #[default]
    Track,
    Mix,
    Album,
    Artist,
    Playlist,
    Category,
    /// An album on Spotify, an artist on Spotify, and an album known by its name only.
    SpotAlbum,
    SpotArtist,
    Named,
}

/// Something to click on a page: an album, an artist, a playlist, a mood, a mix or a song.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub kind: TileKind,
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub id: Option<String>,
    pub params: Option<String>,
    /// A mix's songs, or the row a song plays on through.
    pub tracks: Vec<Song>,
    pub index: usize,
    pub color: Option<u32>,
    /// Who it's by, where the line under it says more than that.
    pub by: String,
    pub description: String,
    /// The letters on a mix's cover: "MIX|1", "KANYE\nWEST".
    pub cover_text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Section {
    pub title: String,
    pub subtitle: String,
    pub items: Vec<Tile>,
    pub more_id: Option<String>,
    pub more_params: Option<String>,
    /// Every tile on show, in lines, instead of one row that goes on sideways.
    pub wrap: bool,
    /// Two lines of tiles that go on sideways together.
    pub double: bool,
}

/// A page: a playlist, an album, an artist, a genre...
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub image: Option<String>,
    pub banner: Option<String>,
    pub year: String,
    pub songs: Vec<Song>,
    pub songs_title: String,
    pub all_songs_id: Option<String>,
    pub sections: Vec<Section>,
    pub collection: Option<Collection>,
    pub is_artist: bool,
    /// An artist's story, whether it's Wikipedia's, and numbers about them: ("73.9M", "monthly listeners").
    pub bio: String,
    pub bio_from_wikipedia: bool,
    pub numbers: Vec<(String, String)>,
    pub radio: Option<(Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Listen {
    pub key: String,
    pub spotify_id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub title: String,
    #[serde(deserialize_with = "lenient")]
    pub artist: String,
    pub image_url: Option<String>,
    pub at_utc: String,
    pub fraction: f64,
    pub seconds: f64,
}

/// Letters and digits only, in lower case: how names are compared.
pub fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// "Song (feat. X) - Remastered 2011" gives "Song".
pub fn clean_title(title: &str) -> String {
    let mut t = title;
    if let Some(i) = t.find(" - ").filter(|i| *i > 0) {
        t = &t[..i];
    }
    if let Some(i) = t.find(['(', '[']).filter(|i| *i > 0) {
        t = &t[..i];
    }
    t.trim().to_string()
}
