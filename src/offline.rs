// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Songs downloaded to play without the internet: the Offline folder and its list.

use crate::model::{Song, Track};
use crate::net::{Error, Result};
use crate::store;
use crate::yt::{Source, YT};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    file: String,
    track: Song,
}

static LIST: LazyLock<Mutex<HashMap<String, Kept>>> = LazyLock::new(|| Mutex::new(store::load("downloads.json")));

pub fn dir() -> PathBuf {
    crate::place::OFFLINE.clone()
}

/// The song's file, if it's downloaded.
pub fn find(key: &str) -> Option<String> {
    let path = dir().join(&LIST.lock().unwrap().get(key)?.file);
    path.exists().then(|| path.to_string_lossy().into_owned())
}

/// How many there are.
pub fn count() -> usize {
    LIST.lock().unwrap().len()
}

pub fn has(key: &str) -> bool {
    LIST.lock().unwrap().contains_key(key)
}

/// The newest first.
pub fn songs() -> Vec<Song> {
    let when = |f: &str| std::fs::metadata(dir().join(f)).and_then(|m| m.modified()).ok();
    let mut all: Vec<_> = LIST.lock().unwrap().values().map(|k| (when(&k.file), k.track.clone())).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    all.into_iter().map(|a| a.1).collect()
}

/// Downloads a song and keeps it (blocks until it's all in, or it's called off).
pub fn download(t: &Track, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<()> {
    if t.local_path.is_some() || has(&t.key()) {
        return Ok(());
    }
    // (Somebody may skip it while it's downloaded: it comes all the same.)
    let id = YT.video_id(t)?;
    YT.holding(&id, || fetch(t, stop, part))
}

fn fetch(t: &Track, stop: &AtomicBool, part: &dyn Fn(f32)) -> Result<()> {
    let b = match YT.audio(t)? {
        Source::Memory(b) => b,
        Source::File(f) => {
            // It's in the cache already: just a copy.
            let path = std::path::Path::new(&f);
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            std::fs::create_dir_all(dir()).and_then(|_| std::fs::copy(path, dir().join(&file))).map_err(|e| Error::Other(format!("couldn't save it: {e}")))?;
            return kept(t, file);
        }
    };
    while !b.complete() {
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Other("called off".into()));
        }
        match b.failed() {
            // It starts over by itself with the file that's there as a whole.
            Some(Error::OtherFile) => return fetch(t, stop, part),
            Some(e) => return Err(e),
            None => {}
        }
        part(b.available() as f32 / b.length.max(1) as f32);
        std::thread::sleep(Duration::from_millis(100));
    }
    let file = format!("{}.{}", b.id, b.extension);
    let save = || {
        std::fs::create_dir_all(dir())?;
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let part = dir().join(format!("{file}.{}.part", N.fetch_add(1, Ordering::Relaxed)));
        b.copy_to(&mut std::fs::File::create(&part)?)?;
        std::fs::rename(&part, dir().join(&file))
    };
    save().map_err(|e: std::io::Error| Error::Other(format!("couldn't save it: {e}")))?;
    kept(t, file)
}

fn kept(t: &Track, file: String) -> Result<()> {
    let mut all = LIST.lock().unwrap();
    all.insert(t.key(), Kept { file, track: Arc::new(t.clone()) });
    store::save("downloads.json", &*all);
    Ok(())
}

pub fn remove(key: &str) {
    let mut all = LIST.lock().unwrap();
    if let Some(k) = all.remove(key) {
        // Two songs can share one upload.
        if !all.values().any(|o| o.file == k.file) {
            let _ = std::fs::remove_file(dir().join(&k.file));
        }
        store::save("downloads.json", &*all);
    }
}
