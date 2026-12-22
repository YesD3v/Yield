// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Small JSON files in %APPDATA%\Yield (on Linux ~/.local/share/Yield), written to a temporary file and swapped in, so a crash can't break them.

use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::path::PathBuf;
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
    std::env::var_os("YIELD_DATA_DIR").filter(|d| !d.is_empty()).map(PathBuf::from)
}

pub static DATA: LazyLock<PathBuf> = LazyLock::new(|| scratch().unwrap_or_else(|| home(false).join("Yield")));

/// What can always be downloaded again (covers), and the log.
pub static LOCAL: LazyLock<PathBuf> = LazyLock::new(|| scratch().map(|d| d.join("local")).unwrap_or_else(|| home(true).join("Yield")));

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let path = DATA.join(name);
    let Ok(bytes) = fs::read(&path) else { return T::default() };
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(bytes).unwrap_or_else(|e| {
        log(&format!("{name} couldn't be read ({e}); kept as {name}.broken"));
        let _ = fs::copy(&path, DATA.join(format!("{name}.broken")));
        T::default()
    })
}

pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) {
    let Ok(bytes) = serde_json::to_vec(value) else { return };
    let _ = fs::create_dir_all(&*DATA);
    let tmp = DATA.join(format!("{name}.tmp"));
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, DATA.join(name));
    }
}

pub fn log(line: &str) {
    use std::io::Write;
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
