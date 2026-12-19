// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Songs, playlists and pages. The saved shapes match Yesify's files, so a library can be carried over as it is.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

pub type Song = Arc<Track>;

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
    /// "496M plays", in lists of an artist's songs.
    #[serde(skip)]
    pub plays: String,
}

impl Track {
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

/// Stored by number, as Yesify does.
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
}

impl Kind {
    pub fn is_album(self) -> bool {
        matches!(self, Kind::Album | Kind::MusicAlbum | Kind::AppleAlbum | Kind::DeezerAlbum)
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
        self.cover_path.clone().or_else(|| self.cover_url.clone()).or_else(|| self.tracks.iter().find_map(|t| t.image_url.clone()))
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
#[derive(Clone, Debug, Default)]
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
