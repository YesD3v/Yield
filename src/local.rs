// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Your own music files: the Music folder in Yield's data, with titles, artists and covers from their tags.

use crate::model::{Song, Track, clean_title, squash};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
    let mut whole = HashMap::new();
    let mut songs: Vec<Song> = files.iter().map(|p| {
        let (t, w) = read(p);
        if let (Some(w), Some(path)) = (w, &t.local_path) {
            whole.insert(path.clone(), w);
        }
        Arc::new(t)
    }).collect();
    songs.sort_by_key(|s| (s.artist.to_lowercase(), s.album.to_lowercase(), s.title.to_lowercase()));
    let mut l = LOSSLESS.lock().unwrap();
    l.by_name.clear();
    for s in songs.iter().filter(|s| s.local_path.as_ref().is_some_and(|p| whole.contains_key(p))) {
        l.by_name.entry(squash(&clean_title(&s.title))).or_default().push(s.clone());
    }
    l.files = whole;
    songs
}

fn read(p: &Path) -> (Track, Option<Whole>) {
    let path = p.to_string_lossy().into_owned();
    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut t = Track { title: name.clone(), local_path: Some(path.clone()), ..Default::default() };
    // "Artist - Title.mp3", for files without tags.
    if let Some((a, b)) = name.split_once(" - ") {
        (t.artist, t.title) = (a.trim().into(), b.trim().into());
    }
    let mut whole = None;
    if let Ok(file) = lofty::read_from_path(p) {
        let what = file.properties();
        t.duration = what.duration().as_secs_f64();
        whole = Whole::of(p, what.bit_depth(), what.sample_rate());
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
    (t, whole)
}

// ---------------------------------------------------------------- lossless

/// What's in a file that has every bit of the recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    kind: &'static str,
    bits: u8,
    rate: u32,
}

impl Whole {
    fn of(p: &Path, bits: Option<u8>, rate: Option<u32>) -> Option<Whole> {
        // (A .m4a is AAC, which says nothing about bits, or ALAC, which does.)
        let kind = match p.extension()?.to_string_lossy().to_lowercase().as_str() {
            "flac" => "FLAC",
            "wav" => "WAV",
            "m4a" => "ALAC",
            _ => return None,
        };
        let bits = bits.filter(|b| *b >= 16)?;
        Some(Whole { kind, bits, rate: rate? })
    }

    /// "FLAC, 24-bit, 96 kHz"
    pub fn words(&self) -> String {
        format!("{}, {}-bit, {} kHz", self.kind, self.bits, (self.rate as f64 / 100.0).round() / 10.0)
    }
}

/// Your lossless files, and whether they're played instead of the stream of the same song.
struct Lossless {
    on: bool,
    files: HashMap<String, Whole>,
    by_name: HashMap<String, Vec<Song>>,
}

static LOSSLESS: std::sync::LazyLock<Mutex<Lossless>> = std::sync::LazyLock::new(|| Mutex::new(Lossless { on: false, files: HashMap::new(), by_name: HashMap::new() }));

pub fn want_lossless(on: bool) {
    LOSSLESS.lock().unwrap().on = on;
}

/// How many of your files are lossless.
pub fn lossless_files() -> usize {
    LOSSLESS.lock().unwrap().files.len()
}

/// The lossless file of a song that would be streamed otherwise, if that's wanted and you have one.
pub fn better(t: &Track) -> Option<String> {
    if t.local_path.is_some() {
        return None;
    }
    let l = LOSSLESS.lock().unwrap();
    if !l.on || l.by_name.is_empty() {
        return None;
    }
    l.by_name.get(&squash(&clean_title(&t.title)))?.iter().filter(|s| same(s, t)).max_by_key(|s| l.files.get(s.local_path.as_ref().unwrap()).map_or((0, 0), |w| (w.bits, w.rate))).and_then(|s| s.local_path.clone()).filter(|p| Path::new(p).exists())
}

/// What this song really plays from, if that's lossless (and wanted).
pub fn lossless(t: &Track) -> Option<Whole> {
    let path = t.local_path.clone().or_else(|| better(t))?;
    let l = LOSSLESS.lock().unwrap();
    if l.on { l.files.get(&path).copied() } else { None }
}

/// The very same recording: by the same artist, as long, and neither of them a live one or a remix when the other isn't.
fn same(a: &Track, b: &Track) -> bool {
    const OTHERS: [&str; 13] = ["live", "remix", "acoustic", "instrumental", "karaoke", "spedup", "slowed", "nightcore", "demo", "cover", "edit", "mix", "version"];
    let by = |t: &Track| crate::taste::split(&t.artist).iter().map(|n| squash(n)).collect::<Vec<_>>();
    let (x, y) = (by(a), by(b));
    let kind = |t: &Track| {
        let extra = squash(t.title.get(clean_title(&t.title).len()..).unwrap_or("")).replace("edition", "").replace("remasteredversion", "");
        OTHERS.map(|o| extra.contains(o))
    };
    x.iter().any(|n| !n.is_empty() && y.contains(n)) && kind(a) == kind(b) && (a.duration < 1.0 || b.duration < 1.0 || (a.duration - b.duration).abs() < 3.5)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artist: &str, duration: f64) -> Track {
        Track { title: title.into(), artist: artist.into(), duration, ..Default::default() }
    }

    #[test]
    fn only_the_same_recording_takes_its_place() {
        let mine = song("Flashing Lights (feat. Dwele)", "Kanye West", 237.5);
        assert!(same(&mine, &song("Flashing Lights", "Kanye West, Dwele", 238.0)));
        assert!(!same(&mine, &song("Flashing Lights (Live)", "Kanye West", 237.0)));
        assert!(!same(&mine, &song("Flashing Lights", "Lil Wayne", 237.0)));
        assert!(!same(&mine, &song("Flashing Lights", "Kanye West", 260.0)));
        assert!(same(&mine, &song("Flashing Lights", "Kanye West", 0.0)));
    }

    #[test]
    fn it_says_what_a_file_is() {
        let of = |name: &str, bits, rate| Whole::of(Path::new(name), bits, Some(rate)).map(|w| w.words());
        assert_eq!(of("a.flac", Some(16), 44100).as_deref(), Some("FLAC, 16-bit, 44.1 kHz"));
        assert_eq!(of("a.M4A", Some(24), 96000).as_deref(), Some("ALAC, 24-bit, 96 kHz"));
        assert_eq!(of("a.m4a", None, 44100), None); // AAC
        assert_eq!(of("a.mp3", Some(16), 44100), None);
    }
}
