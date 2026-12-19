// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Your own music files: the Music folder in Yield's data, with titles, artists and covers from their tags.

use crate::model::{Song, Track};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const KINDS: [&str; 6] = ["mp3", "m4a", "aac", "flac", "wav", "ogg"];

fn is_music(p: &Path) -> bool {
    p.extension().is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

pub fn folder() -> PathBuf {
    crate::place::MUSIC.clone()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if is_music(&p) {
            out.push(p);
        }
    }
}

pub fn scan() -> Vec<Song> {
    let mut files = Vec::new();
    walk(&folder(), &mut files);
    let mut songs: Vec<Song> = files.iter().map(|p| Arc::new(read(p))).collect();
    songs.sort_by_key(|s| (s.artist.to_lowercase(), s.album.to_lowercase(), s.title.to_lowercase()));
    songs
}

fn read(p: &Path) -> Track {
    let path = p.to_string_lossy().into_owned();
    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut t = Track { title: name.clone(), local_path: Some(path.clone()), ..Default::default() };
    // "Artist - Title.mp3", for files without tags.
    if let Some((a, b)) = name.split_once(" - ") {
        (t.artist, t.title) = (a.trim().into(), b.trim().into());
    }
    if let Ok(file) = lofty::read_from_path(p) {
        t.duration = file.properties().duration().as_secs_f64();
        if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
            let mut set = |to: &mut String, v: Option<std::borrow::Cow<'_, str>>| {
                if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
                    *to = v.trim().into();
                }
            };
            set(&mut t.title, tag.title());
            set(&mut t.artist, tag.artist());
            set(&mut t.album, tag.album());
            if !tag.pictures().is_empty() {
                t.image_url = Some(path);
            }
        }
    }
    t
}

/// A song file stands for the cover inside it; any other file is a picture already.
pub fn picture(path: &str, bytes: Vec<u8>) -> Vec<u8> {
    if !is_music(Path::new(path)) {
        return bytes;
    }
    let cover = || lofty::read_from_path(path).ok()?.primary_tag()?.pictures().first().map(|p| p.data().to_vec());
    cover().unwrap_or_default()
}

/// Copies songs (and whole folders of them) into the Music folder. Returns how many.
pub fn take(files: &[String]) -> usize {
    let mut all = Vec::new();
    for f in files.iter().map(Path::new) {
        if f.is_dir() { walk(f, &mut all) } else if is_music(f) { all.push(f.into()) }
    }
    let _ = std::fs::create_dir_all(folder());
    all.iter().filter(|f| {
        let Some(name) = f.file_name() else { return false };
        let to = folder().join(name);
        to.exists() || std::fs::copy(f, to).is_ok()
    }).count()
}
