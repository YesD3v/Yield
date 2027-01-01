// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Small JSON files in %APPDATA%\Yield (on Linux ~/.local/share/Yield), written to a temporary file and swapped in, so a crash can't break them.

use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The folder every program's own data goes to: what can't be made again (or, with `local`, what can).
fn home(local: bool) -> PathBuf {
    let of = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        return of(if local { "LOCALAPPDATA" } else { "APPDATA" }).unwrap_or_else(|| ".".into());
    }
    let (name, usual) = if local { ("XDG_CACHE_HOME", ".cache") } else { ("XDG_DATA_HOME", ".local/share") };
    of(name).filter(|p| p.is_absolute()).unwrap_or_else(|| of("HOME").unwrap_or_else(|| ".".into()).join(usual))
}

/// Tests point YIELD_DATA_DIR at a scratch folder, so they never touch a real library.
fn scratch() -> Option<PathBuf> {
    let given = std::env::var_os("YIELD_DATA_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    // (`cargo test` doesn't say so itself: what it logged was in the log of whoever ran it.)
    given.or_else(|| cfg!(test).then(|| std::env::temp_dir().join("yield-tests")))
}

pub static DATA: LazyLock<PathBuf> = LazyLock::new(|| scratch().unwrap_or_else(|| home(false).join("Yield")));

/// What can always be downloaded again (covers), and the log.
pub static LOCAL: LazyLock<PathBuf> = LazyLock::new(|| scratch().map(|d| d.join("local")).unwrap_or_else(|| home(true).join("Yield")));

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    or_default(name, read)
}

/// For a file of several MB.
pub fn load_large<T: DeserializeOwned + Default>(name: &str) -> T {
    or_default(name, read_large)
}

fn or_default<T: Default>(name: &str, read: fn(&Path) -> Option<serde_json::Result<T>>) -> T {
    let path = DATA.join(name);
    let Some(found) = read(&path) else { return T::default() };
    found.unwrap_or_else(|e| {
        log(&format!("{name} couldn't be read ({e}); kept as {name}.broken"));
        let _ = fs::copy(&path, DATA.join(format!("{name}.broken")));
        T::default()
    })
}

/// What some programs put in front of a text file.
const MARK: &[u8] = b"\xEF\xBB\xBF";

/// None if there's no such file.
fn read<T: DeserializeOwned>(path: &Path) -> Option<serde_json::Result<T>> {
    let bytes = fs::read(path).ok()?;
    Some(serde_json::from_slice(bytes.strip_prefix(MARK).unwrap_or(&bytes)))
}

/// The same a piece at a time, so the file isn't in memory as a whole next to what's made of it.
fn read_large<T: DeserializeOwned>(path: &Path) -> Option<serde_json::Result<T>> {
    let mut r = BufReader::with_capacity(64 << 10, fs::File::open(path).ok()?);
    if r.fill_buf().ok()?.starts_with(MARK) {
        r.consume(MARK.len());
    }
    Some(serde_json::from_reader(r))
}

pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) {
    crate::sync::stir(name);
    let _ = fs::create_dir_all(&*DATA);
    let tmp = DATA.join(format!("{name}.tmp"));
    if write(&tmp, value).is_ok() {
        let _ = fs::rename(&tmp, DATA.join(name));
    }
}

fn write<T: Serialize + ?Sized>(path: &Path, value: &T) -> std::io::Result<()> {
    let mut w = BufWriter::with_capacity(64 << 10, fs::File::create(path)?);
    serde_json::to_writer(&mut w, value)?;
    w.flush()
}

pub fn log(line: &str) {
    static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _gate = GATE.lock();
    let dir = LOCAL.join("logs");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("yield.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = fs::rename(&path, dir.join("yield.old.log"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {line}", now_iso());
    }
    if std::env::var_os("YIELD_LOG").is_some() {
        eprintln!("{line}");
    }
}

/// How many seconds the clock on the wall is ahead of the one everybody shares.
pub fn ahead() -> i64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut z = TIME_ZONE_INFORMATION::default();
        // (2: it's summer time.)
        let which = unsafe { GetTimeZoneInformation(&mut z) };
        -60 * (z.Bias + if which == 2 { z.DaylightBias } else { z.StandardBias }) as i64
    }
    #[cfg(unix)]
    unsafe {
        let (now, mut there): (libc::time_t, libc::tm) = (now_secs() as _, std::mem::zeroed());
        if libc::localtime_r(&now, &mut there).is_null() { 0 } else { there.tm_gmtoff as i64 }
    }
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Days since 1970 to (year, month, day).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

pub fn now_iso() -> String {
    let t = now_secs();
    let (y, m, d) = civil(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_back_the_same() {
        let path = std::env::temp_dir().join(format!("yield-store-{}.json", std::process::id()));
        let all: Vec<String> = (0..60_000).map(|i| format!("Song {i} \u{e9}\u{1F3B5}")).collect();
        for read in [read::<Vec<String>>, read_large::<Vec<String>>] {
            write(&path, &all).unwrap();
            assert_eq!(read(&path).unwrap().unwrap(), all);
            // As other programs may save it: with a mark in front.
            let marked = [MARK, &fs::read(&path).unwrap()].concat();
            fs::write(&path, &marked).unwrap();
            assert_eq!(read(&path).unwrap().unwrap(), all);
            fs::write(&path, &marked[..marked.len() / 2]).unwrap();
            assert!(read(&path).unwrap().is_err(), "half a file isn't taken for a whole one");
            let _ = fs::remove_file(&path);
            assert!(read(&path).is_none());
        }
    }
}
