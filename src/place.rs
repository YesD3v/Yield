// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Where the big things are: downloads, your own files and the song cache. Usually with the rest of Yield's data;
//! Settings, Storage can move them to another folder or drive.
//!
//! A move copies everything first, while Yield goes on playing. Only once it's all there is the new place written
//! down, and Yield starts again: then, before anything is loaded, the saved lists are pointed at the new folder and the
//! old copies go. So whatever happens on the way, the songs are in one place or the other.

use crate::lang::{t, tf};
use crate::store::{self, DATA, LOCAL};
use serde::{Deserialize, Serialize};
use crate::model::Song;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

const FOLDERS: [&str; 3] = ["Offline", "Music", "cache"];

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Place {
    /// The folder they were moved to; None for the usual places.
    dir: Option<String>,
    /// Where they were before a move that still has to be finished.
    from: Option<Vec<String>>,
}

static NOW: LazyLock<Place> = LazyLock::new(|| store::load("place.json"));
pub static OFFLINE: LazyLock<PathBuf> = LazyLock::new(|| place(NOW.dir.as_deref(), 0));
pub static MUSIC: LazyLock<PathBuf> = LazyLock::new(|| place(NOW.dir.as_deref(), 1));
/// (Songs go on without their cache: with the drive unplugged, it's kept in its usual place.)
pub static CACHE: LazyLock<PathBuf> = LazyLock::new(|| place(NOW.dir.as_deref().filter(|d| Path::new(d).is_dir()), 2));

fn place(dir: Option<&str>, which: usize) -> PathBuf {
    match dir {
        Some(d) => Path::new(d).join(FOLDERS[which]),
        None => (if which == 2 { &*LOCAL } else { &*DATA }).join(FOLDERS[which]),
    }
}

pub fn moved_to() -> Option<&'static str> {
    NOW.dir.as_deref()
}

fn files(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() { files(&e.path(), out) } else { out.push((e.path(), m.len())) }
    }
}

pub fn size(dir: &Path) -> u64 {
    let mut all = vec![];
    files(dir, &mut all);
    all.iter().map(|f| f.1).sum()
}

fn partial(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "part" || e == "tmp")
}

/// Why a folder can't be used.
pub fn problem(dir: &Path) -> Option<String> {
    for here in [&*OFFLINE, &*MUSIC, &*CACHE, &*DATA, &*LOCAL] {
        let low = |p: &Path| if cfg!(windows) { PathBuf::from(p.to_string_lossy().replace('/', "\\").to_lowercase()) } else { p.to_path_buf() };
        if low(dir).starts_with(low(here)) {
            return Some(t("That's inside Yield's own folder").into());
        }
    }
    let test = dir.join(".yield");
    if fs::create_dir_all(dir).and_then(|_| fs::write(&test, "")).is_err() {
        return Some(t(crate::lang::here("Windows doesn't allow Yield to write there", "Yield isn't allowed to write there")).into());
    }
    let _ = fs::remove_file(test);
    let need = size(&OFFLINE) + size(&MUSIC) + size(&CACHE);
    free(dir).is_some_and(|f| f < need + (200 << 20)).then(|| tf("There isn't enough room: it needs {0} GB", &[&format!("{:.1}", need as f64 / (1u64 << 30) as f64)]))
}

/// How much room is left there.
fn free(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        let mut free = 0;
        unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&windows::core::HSTRING::from(dir), Some(&mut free), None, None) }.ok().map(|()| free)
    }
    #[cfg(unix)]
    {
        let path = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(dir.as_os_str())).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(path.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
}

/// Copies everything to its new place (None: the usual ones). Yield has to start again afterwards.
pub fn copy(dir: Option<&Path>, stop: &std::sync::atomic::AtomicBool, progress: impl Fn(u64, u64)) -> Result<(), String> {
    let from = [&*OFFLINE, &*MUSIC, &*CACHE];
    let dir = dir.map(|d| d.to_string_lossy().into_owned());
    let to: Vec<PathBuf> = (0..3).map(|i| place(dir.as_deref(), i)).collect();
    let mut all = vec![];
    for i in 0..3 {
        let mut found = vec![];
        files(from[i], &mut found);
        all.extend(found.into_iter().filter(|f| !partial(&f.0)).map(|(p, n)| (to[i].join(p.strip_prefix(from[i]).unwrap_or(&p)), p, n)));
    }
    let total = all.iter().map(|f| f.2).sum();
    let mut done = 0;
    let mut made = vec![];
    let mut go = || -> std::io::Result<()> {
        to.iter().try_for_each(fs::create_dir_all)?;
        for (target, file, n) in &all {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(std::io::Error::other("called off"));
            }
            if fs::metadata(target).map_or(true, |m| m.len() != *n) {
                fs::create_dir_all(target.parent().unwrap())?;
                made.push(target.clone());
                if fs::copy(file, target)? != *n {
                    return Err(std::io::Error::other(format!("{} didn't copy whole", file.display())));
                }
            }
            done += n;
            progress(done, total);
        }
        Ok(())
    };
    if let Err(e) = go() {
        made.iter().for_each(|f| { let _ = fs::remove_file(f); });
        return Err(e.to_string());
    }
    store::save("place.json", &Place { dir, from: Some(from.iter().map(|p| p.to_string_lossy().into_owned()).collect()) });
    Ok(())
}

/// As a path is written inside a JSON file.
fn json(path: &str) -> String {
    const END: char = std::path::MAIN_SEPARATOR;
    let s = serde_json::to_string(&format!("{}{END}", path.trim_end_matches(END))).unwrap_or_default();
    s[1..s.len() - 1].to_string()
}

/// The text with one folder's name in place of the other's, whatever its capitals (where they don't matter); keys
/// ("file:…") stay small.
fn point(text: &str, from: &str, to: &str) -> String {
    if !cfg!(windows) {
        // (The keys first: they're the same path, in small letters.)
        let (from, to) = (json(from), json(to));
        return text.replace(&format!("file:{}", from.to_lowercase()), &format!("file:{}", to.to_lowercase())).replace(&from, &to);
    }
    let (low, from) = (text.to_lowercase(), json(from).to_lowercase());
    if low.len() != text.len() || from.len() < 4 {
        return text.replace(&from, &json(to));
    }
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    while let Some(i) = low[at..].find(&from) {
        out.push_str(&text[at..at + i]);
        let key = out.ends_with("file:");
        out.push_str(&if key { json(to).to_lowercase() } else { json(to) });
        at += i + from.len();
    }
    out + &text[at..]
}

/// At the next start, before anything is loaded: the lists that name your own files are pointed at the new folder, and
/// the old copies are deleted.
pub fn finish() {
    let Some(from) = NOW.from.clone().filter(|f| f.len() == 3) else { return };
    let to = [&*OFFLINE, &*MUSIC, &*CACHE];
    for f in fs::read_dir(&*DATA).into_iter().flatten().flatten().map(|e| e.path()) {
        if f.extension().is_none_or(|e| e != "json") || f.ends_with("place.json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&f) else { continue };
        let now = (0..3).fold(text.clone(), |s, i| point(&s, &from[i], &to[i].to_string_lossy()));
        if now != text {
            let tmp = f.with_extension("tmp");
            if fs::write(&tmp, now).and_then(|_| fs::rename(&tmp, &f)).is_err() {
                return; // tried again at the next start
            }
        }
    }
    store::save("place.json", &Place { dir: NOW.dir.clone(), from: None });
    store::log(&format!("storage: moved to {}", NOW.dir.as_deref().unwrap_or("the usual place")));
    for i in 0..3 {
        let old = PathBuf::from(&from[i]);
        if old == *to[i] {
            continue;
        }
        let mut all = vec![];
        files(&old, &mut all);
        for (f, n) in all {
            // Only what's safely in the new place (and leftovers of downloads).
            let copy = to[i].join(f.strip_prefix(&old).unwrap_or(&f));
            if partial(&f) || fs::metadata(copy).is_ok_and(|m| m.len() == n) {
                let _ = fs::remove_file(f);
            }
        }
        prune(&old);
    }
}

/// Deletes folders with nothing in them.
fn prune(dir: &Path) {
    for d in fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        prune(&d.path());
    }
    let _ = fs::remove_dir(dir); // (fails, and rightly so, with something in it)
}

// ---------------------------------------------------------------- the song cache

/// Songs streamed lately, kept on disk up to a size, so they start at once the next time. 0 keeps none.
static LIMIT: AtomicU64 = AtomicU64::new(0);
static PLAYS: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(|| Mutex::new(store::load("song-cache.json")));

pub fn set_limit(mb: i64) {
    let bytes = mb.max(0) as u64 * (1 << 20);
    if LIMIT.swap(bytes, Ordering::Relaxed) != bytes {
        std::thread::spawn(|| trim(None));
    }
}

/// Whether a song's file is kept, without counting it as played.
pub fn has(video: &str) -> bool {
    ["m4a", "webm"].iter().any(|e| CACHE.join(format!("{video}.{e}")).is_file())
}

/// Every song that's kept whole, the one heard last first.
pub fn all_cached() -> Vec<String> {
    let mut all: Vec<(SystemTime, String)> = fs::read_dir(&*CACHE).into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path();
        let whole = p.extension().is_some_and(|x| x == "m4a" || x == "webm");
        whole.then(|| Some((e.metadata().ok()?.modified().ok()?, p.file_stem()?.to_string_lossy().into_owned()))).flatten()
    }).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().map(|a| a.1).collect()
}

/// Which song each of them is: the files themselves don't say.
static NAMES: LazyLock<Mutex<HashMap<String, Song>>> = LazyLock::new(|| Mutex::new(store::load("cached-songs.json")));

pub fn remember(video: &str, song: &Song) {
    let mut all = NAMES.lock().unwrap();
    if all.get(video).is_some_and(|s| s.key() == song.key()) {
        return;
    }
    if all.len() > 3000 {
        all.retain(|v, _| has(v));
    }
    all.insert(video.into(), song.clone());
    store::save("cached-songs.json", &*all);
}

pub fn remembered(video: &str) -> Option<Song> {
    NAMES.lock().unwrap().get(video).cloned()
}

/// The song's file, if it's kept.
pub fn cached(video: &str) -> Option<String> {
    ["m4a", "webm"].iter().map(|e| CACHE.join(format!("{video}.{e}"))).find(|p| p.is_file()).map(|p| {
        *PLAYS.lock().unwrap().entry(video.into()).or_default() += 1;
        if let Ok(f) = fs::File::options().append(true).open(&p) {
            let _ = f.set_modified(SystemTime::now());
        }
        p.to_string_lossy().into_owned()
    })
}

/// Whether a song of this size is kept at all.
pub fn wants(bytes: u64) -> bool {
    LIMIT.load(Ordering::Relaxed) >= bytes
}

/// Returns the file it's in now.
pub fn keep(video: &str, extension: &str, write: impl FnOnce(&mut fs::File) -> std::io::Result<()>) -> Option<PathBuf> {
    let (tmp, to) = (CACHE.join(format!("{video}.part")), CACHE.join(format!("{video}.{extension}")));
    if fs::create_dir_all(&*CACHE).and_then(|_| write(&mut fs::File::create(&tmp)?)).and_then(|_| fs::rename(&tmp, &to)).is_ok() {
        *PLAYS.lock().unwrap().entry(video.into()).or_default() += 1;
        trim(Some(video));
        return Some(to);
    }
    None
}

/// An empty file that's gone as soon as nobody has it open any more.
pub fn aside() -> Option<fs::File> {
    let _ = fs::create_dir_all(&*LOCAL);
    let path = LOCAL.join(format!("now-{:016x}", crate::app::dice()));
    let mut how = fs::File::options();
    how.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_ATTRIBUTE_TEMPORARY: Windows only writes it to the disk if it runs out of room. FILE_FLAG_DELETE_ON_CLOSE.
        how.attributes(0x100).custom_flags(0x0400_0000);
    }
    let f = how.open(&path).ok()?;
    #[cfg(unix)]
    let _ = fs::remove_file(&path);
    Some(f)
}

/// All of it, at this place in the file.
pub fn write_at(f: &fs::File, mut bytes: &[u8], mut at: u64) -> std::io::Result<()> {
    while !bytes.is_empty() {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_write(f, bytes, at)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::write_at(f, bytes, at)?;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        (bytes, at) = (&bytes[n..], at + n as u64);
    }
    Ok(())
}

pub fn read_at(f: &fs::File, to: &mut [u8], at: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    return std::os::windows::fs::FileExt::seek_read(f, to, at);
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_at(f, to, at);
}

/// The ones played least go first, and of those the ones not heard for the longest.
fn trim(except: Option<&str>) {
    let limit = LIMIT.load(Ordering::Relaxed);
    let mut all = vec![];
    files(&CACHE, &mut all);
    let mut total: u64 = all.iter().map(|f| f.1).sum();
    let mut plays = PLAYS.lock().unwrap();
    let name = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    all.sort_by_key(|(p, _)| (plays.get(&name(p)).copied().unwrap_or(0), fs::metadata(p).and_then(|m| m.modified()).ok()));
    for (p, n) in all {
        if total <= limit {
            break;
        }
        // (One that's playing can't be deleted: it goes the next time.)
        if Some(name(&p).as_str()) != except && fs::remove_file(&p).is_ok() {
            total -= n;
        }
    }
    if plays.len() > 2000 {
        plays.retain(|_, n| *n > 1);
    }
    store::save("song-cache.json", &*plays);
}

pub fn clear_cache() {
    let mut all = vec![];
    files(&CACHE, &mut all);
    all.iter().for_each(|f| { let _ = fs::remove_file(&f.0); });
    PLAYS.lock().unwrap().clear();
    store::save("song-cache.json", &HashMap::<String, u32>::new());
}

// ---------------------------------------------------------------- secrets

#[cfg(windows)]
pub use of_windows::{lock, random, unlock};
#[cfg(unix)]
pub use of_linux::{lock, random, unlock};

#[cfg(windows)]
mod of_windows {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::*;

    /// Bytes nobody can guess.
    pub fn random(out: &mut [u8]) {
        let ok = unsafe { BCryptGenRandom(None, out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
        assert!(ok, "Windows gave no random numbers");
    }

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ }
    }

    /// Locked with a key Windows keeps for this account on this PC: elsewhere it's only noise.
    pub fn lock(data: &[u8]) -> Vec<u8> {
        let (from, mut to) = (blob(data), CRYPT_INTEGER_BLOB::default());
        match unsafe { CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) } {
            Ok(()) => take(to),
            Err(_) => vec![],
        }
    }

    pub fn unlock(data: &[u8]) -> Option<Vec<u8>> {
        let (from, mut to) = (blob(data), CRYPT_INTEGER_BLOB::default());
        unsafe { CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to) }.ok().map(|()| take(to))
    }

    fn take(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let out = unsafe { std::slice::from_raw_parts(b.pbData, b.cbData as usize) }.to_vec();
        unsafe { LocalFree(Some(HLOCAL(b.pbData as _))) };
        out
    }
}

/// (On Linux nothing holds a key for a program by itself. What's kept is in a folder only this account can open.)
#[cfg(unix)]
mod of_linux {
    /// Bytes nobody can guess.
    pub fn random(out: &mut [u8]) {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).expect("random numbers");
    }

    pub fn lock(data: &[u8]) -> Vec<u8> {
        data.to_vec()
    }

    pub fn unlock(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn lists_are_pointed_at_the_new_folder_on_linux() {
        let text = r#"{"LocalPath":"/home/Me/Yield/Music/a.mp3","k":"file:/home/me/yield/music/a.mp3","x":"/home/me/yield/music/b.mp3"}"#;
        let now = point(text, "/home/Me/Yield/Music", "/mnt/Songs/Music");
        assert_eq!(now, r#"{"LocalPath":"/mnt/Songs/Music/a.mp3","k":"file:/mnt/songs/music/a.mp3","x":"/home/me/yield/music/b.mp3"}"#);
    }

    #[cfg(windows)]
    #[test]
    fn lists_are_pointed_at_the_new_folder() {
        let text = r#"{"LocalPath":"C:\\Users\\Me\\Yield\\Music\\a.mp3","k":"file:c:\\users\\me\\yield\\music\\a.mp3","x":"C:\\Other\\b.mp3"}"#;
        let now = point(text, "C:\\Users\\Me\\Yield\\Music", "D:\\Songs\\Music");
        assert_eq!(now, r#"{"LocalPath":"D:\\Songs\\Music\\a.mp3","k":"file:d:\\songs\\music\\a.mp3","x":"C:\\Other\\b.mp3"}"#);
    }
}
