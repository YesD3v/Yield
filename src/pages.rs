// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Pages that were opened are kept on the disk for a while: going back to an album shows it at once, without asking for it
//! again, and what was open before is still there when nobody answers. Covers are kept there too (`images`); how much room
//! both may take is up to whoever uses Yield.

use crate::model::Page;
use crate::net::{Error, Result};
use crate::store;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const MB: u64 = 1 << 20;
/// What can be picked for each, in MB: pages (0 keeps none), covers on the disk (0 is no limit), and covers in memory.
pub const PAGES: [i64; 6] = [0, 5, 10, 25, 50, 100];
pub const COVERS: [i64; 7] = [25, 50, 100, 250, 500, 1024, 0];
pub const HELD: [i64; 6] = [8, 16, 28, 48, 96, 192];

static LIMIT: AtomicU64 = AtomicU64::new(0);

pub fn folder() -> PathBuf {
    store::LOCAL.join("pages")
}

fn place(key: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    // (Names of songs and genres come in the language that's set, and what's in the file changes with Yield.)
    (key, crate::lang::now(), crate::update::VERSION).hash(&mut h);
    folder().join(format!("{:016x}.json", h.finish()))
}

fn read(p: &Path) -> Option<Page> {
    serde_json::from_reader(std::io::BufReader::with_capacity(64 << 10, std::fs::File::open(p).ok()?)).ok()
}

/// A page as it was kept if that's not older than `fresh`, or as it's fetched now. If that fails, an old one will do.
pub fn kept(key: &str, fresh: Duration, work: impl FnOnce() -> Result<Page>) -> Result<Page> {
    if LIMIT.load(Ordering::Relaxed) == 0 {
        return work();
    }
    let file = place(key);
    let old = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if old.is_some_and(|o| o < fresh) {
        if let Some(p) = read(&file) {
            return Ok(p);
        }
    }
    match work() {
        Ok(p) => {
            if !p.songs.is_empty() || !p.sections.is_empty() {
                let _ = std::fs::create_dir_all(folder());
                let tmp = file.with_extension("part");
                let written = std::fs::File::create(&tmp).map(std::io::BufWriter::new).is_ok_and(|mut w| serde_json::to_writer(&mut w, &p).is_ok() && std::io::Write::flush(&mut w).is_ok());
                if written && std::fs::rename(&tmp, &file).is_ok() {
                    trim(&folder(), LIMIT.load(Ordering::Relaxed));
                }
            }
            Ok(p)
        }
        Err(e @ (Error::Down(_) | Error::Status(_) | Error::Refused(_))) => old.and_then(|_| read(&file)).ok_or(e),
        Err(e) => Err(e),
    }
}

/// The oldest files go until what's left fits.
fn trim(dir: &Path, limit: u64) {
    let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let m = e.metadata().ok().filter(|m| m.is_file())?;
        Some((m.modified().ok()?, m.len(), e.path()))
    }).collect();
    let mut total: u64 = all.iter().map(|f| f.1).sum();
    if total <= limit {
        return;
    }
    all.sort();
    for (_, n, p) in all {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(p).is_ok() {
            total -= n;
        }
    }
}

/// How much room they may take. Asked for again it's looked after right away.
pub fn set_limits(pages: i64, covers: i64) {
    static BEFORE: std::sync::Mutex<Option<(i64, i64)>> = std::sync::Mutex::new(None);
    LIMIT.store(pages.max(0) as u64 * MB, Ordering::Relaxed);
    let first = BEFORE.lock().unwrap().replace((pages, covers));
    if first == Some((pages, covers)) {
        return;
    }
    std::thread::spawn(move || {
        if first.is_none() {
            std::thread::sleep(Duration::from_secs(25)); // (not while Yield is starting)
        }
        trim(&folder(), pages.max(0) as u64 * MB);
        if covers > 0 {
            trim(&store::LOCAL.join("covers"), covers as u64 * MB);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_comes_back_as_it_was() {
        let page = Page { title: "Tidewater".into(), year: "2026".into(), numbers: vec![("73.9M".into(), "monthly listeners".into())], songs: vec![std::sync::Arc::new(crate::model::Track { title: "Slow Tide".into(), duration: 214.5, youtube_id: Some("abc".into()), is_explicit: Some(true), ..Default::default() })], ..Default::default() };
        let text = serde_json::to_string(&page).unwrap();
        let back: Page = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
        assert_eq!((back.songs[0].title.as_str(), back.songs[0].duration, back.numbers.len()), ("Slow Tide", 214.5, 1));
    }

    #[test]
    fn the_oldest_go_first() {
        let dir = std::env::temp_dir().join(format!("yield-pages-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in 0..5u64 {
            let p = dir.join(format!("{n}"));
            std::fs::write(&p, vec![0; 1000]).unwrap();
            std::fs::File::options().append(true).open(&p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(1000 - n * 100)).unwrap();
        }
        trim(&dir, 2500);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["3", "4"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
