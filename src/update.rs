// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Updates. Yield looks for a newer release on GitHub when it starts and every few hours. Getting one goes on behind
//! whatever you do and can be paused: the download goes to Yield's own folder, carries on from what's there after a pause
//! or a lost connection, and has to match GitHub's checksum. Nothing restarts unless you say so: a finished update goes in
//! when Yield closes, or else the next time it starts. Windows lets a running program be renamed (not deleted), so the old
//! one steps aside and is cleared away by the new one.

use crate::app::{App, Notice, Overlay, Tone, WindowAction, post, spawn};
use crate::gfx::*;
use crate::lang::{t, tf};
use crate::marks::{self, Going};
use crate::ui::{Ui, id};
use crate::{icons, net, store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// The day this copy was made: "2026.12.19", with a number after it when there were more that day (YIELD_VERSION, when
/// it's built).
pub const VERSION: &str = match option_env!("YIELD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const PROGRAM: &str = if cfg!(windows) { "Yield.exe" } else { "Yield.AppImage" };
/// Where someone gets a new version who has it as a package.
const RELEASES: &str = "https://github.com/YesD3v/Yield/releases/latest";
const OLD: &str = "yield-old";

/// Where releases are listed, and how the address of a release's file has to start. A test has its own, on this PC.
static FROM: LazyLock<(String, String)> = LazyLock::new(|| match std::env::var("YIELD_UPDATE_FROM") {
    Ok(at) if at.starts_with("http://127.0.0.1:") => (format!("{at}/releases"), format!("{at}/files/")),
    _ => ("https://api.github.com/repos/YesD3v/Yield/releases?per_page=20".into(), "https://github.com/YesD3v/Yield/releases/download/".into()),
});

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub tag: String,
    pub title: String,
    pub tagline: String,
    pub published: String,
    pub size: u64,
    /// Markdown.
    pub notes: String,
    pub url: String,
    pub sha256: String,
    /// How many versions newer than this copy there are.
    pub behind: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Step {
    /// There's none, or it was skipped.
    #[default]
    None,
    Found,
    Getting,
    Paused,
    /// The connection is gone; it carries on by itself.
    Waiting,
    Checking,
    /// It goes in the next time Yield starts, or now.
    Ready,
    /// It has gone in: what's new in the version that's running.
    Installed,
}

/// What's here of an update, also from before Yield was last closed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Kept {
    update: Info,
    /// All of it, checked and waiting to go in.
    file: Option<PathBuf>,
    paused: bool,
}

#[derive(Default)]
pub struct Update {
    pub step: Step,
    pub info: Option<Info>,
    part: Option<f32>,
    detail: String,
    error: Option<String>,
    /// What Settings says about it.
    status: String,
    /// It started by itself: nothing is said about it.
    quiet: bool,
    checking: bool,
    checked: Option<Instant>,
    stop: Arc<AtomicBool>,
    /// Which download is the one going on.
    run: u64,
    number: u64,
}

/// The file that's Yield. (An AppImage runs out of a folder that's only there meanwhile; it says where its file is.)
pub fn program() -> Option<PathBuf> {
    if !cfg!(windows) {
        if let Some(f) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|f| f.is_file()) {
            return Some(f);
        }
    }
    std::env::current_exe().ok()
}

/// This copy belongs to a package: the system puts a new one in, not Yield.
fn packaged() -> bool {
    !cfg!(windows) && std::env::var_os("APPIMAGE").is_none()
}

/// Next to the program, with something after its name.
fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{end}"));
    exe.with_file_name(name)
}

/// Whether a file can go from one folder to the other by just getting another name.
fn same_drive(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
        root(a) == root(b)
    }
    #[cfg(unix)]
    {
        let on = |p: &Path| std::fs::metadata(p.parent()?).ok().map(|m| std::os::unix::fs::MetadataExt::dev(&m));
        on(a).is_some() && on(a) == on(b)
    }
}

// ---------------------------------------------------------------- versions and releases

fn numbers(v: &str) -> Vec<u32> {
    v.trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect()
}

/// Whether one version comes after another: 2026.12.19.2 after 2026.12.19, which is after 2026.12.9.
fn newer(a: &str, than: &str) -> bool {
    let (mut a, mut b) = (numbers(a), numbers(than));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// "Yield 2026.12.19 — an updater" is a name and what's in it.
fn split_name(name: &str) -> (String, String) {
    [" — ", " – ", " - ", ": "].iter().find_map(|s| name.split_once(s)).map_or((name.trim().into(), String::new()), |(a, b)| (a.trim().into(), b.trim().into()))
}

/// Just the "what's new" part of a release's notes: no download instructions or checksums.
fn clean_notes(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let start = lines.iter().position(|l| l.trim_start_matches(['#', ' ']).to_lowercase().starts_with("new in")).map_or(0, |i| i + 1);
    lines[start..].iter().filter(|l| !l.trim_start().to_lowercase().starts_with("sha-256")).copied().collect::<Vec<_>>().join("\n").trim().into()
}

/// The newest release after this version, with the notes of every one in between. Only ones whose file is where it
/// should be and has a checksum count.
fn pick(releases: &Value, mine: &str, from: &str) -> Option<Info> {
    let mut found: Vec<Info> = releases.as_array()?.iter().filter(|r| r["draft"] != true && r["prerelease"] != true).filter_map(|r| {
        let tag = r["tag_name"].as_str().filter(|v| !numbers(v).is_empty() && newer(v, mine))?;
        let file = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(PROGRAM)))?;
        let sha = file["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
        let url = file["browser_download_url"].as_str()?;
        if !url.starts_with(from) || sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let (title, tagline) = split_name(r["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(tag));
        Some(Info { tag: tag.into(), title, tagline, published: r["published_at"].as_str().unwrap_or("").into(), size: file["size"].as_u64().filter(|s| (1..=200 << 20).contains(s))?, notes: clean_notes(r["body"].as_str().unwrap_or("")), url: url.into(), sha256: sha, behind: 0 })
    }).collect();
    found.sort_by(|a, b| numbers(&b.tag).cmp(&numbers(&a.tag)));
    let mut newest = found.first()?.clone();
    newest.behind = found.len();
    if found.len() > 1 {
        // Several versions behind: what's new in each of them.
        newest.notes = found.iter().map(|i| format!("## {}{}{}\n{}", i.title, if i.tagline.is_empty() { "" } else { ": " }, i.tagline, i.notes)).collect::<Vec<_>>().join("\n");
    }
    Some(newest)
}

fn look() -> net::Result<Option<Info>> {
    match net::get_json(&FROM.0, &[("User-Agent", "Yield-Updater"), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")]) {
        Ok(v) => Ok(pick(&v, VERSION, &FROM.1)),
        Err(net::Error::Status(404)) => Ok(None), // no release yet
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------- what's here of one

fn dir() -> PathBuf {
    store::LOCAL.join("update")
}

fn part_file() -> PathBuf {
    dir().join(format!("{PROGRAM}.part"))
}

fn read<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(dir().join(name)).ok()?).ok()
}

fn kept() -> Option<Kept> {
    read("update.json")
}

fn keep(k: Option<&Kept>) {
    let file = dir().join("update.json");
    match k.and_then(|k| serde_json::to_vec(k).ok()) {
        Some(b) => {
            let _ = std::fs::create_dir_all(dir());
            let _ = std::fs::write(file, b);
        }
        None => { let _ = std::fs::remove_file(file); }
    }
}

fn length(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// Throws away what there is of an update.
fn discard() {
    if let Some(f) = kept().and_then(|k| k.file) {
        let _ = std::fs::remove_file(f);
    }
    let _ = std::fs::remove_file(part_file());
    keep(None);
}

fn checksum(bytes: &[u8]) -> Option<String> {
    Some(crate::hash::sha256(bytes).iter().map(|b| format!("{b:02x}")).collect())
}

fn is_it(file: &Path, update: &Info) -> bool {
    std::fs::read(file).ok().and_then(|b| checksum(&b)).is_some_and(|s| s == update.sha256)
}

pub fn megabytes(n: u64) -> String {
    let m = n as f64 / 1_048_576.0;
    if m >= 10.0 { format!("{m:.0} MB") } else { format!("{m:.1} MB") }
}

// ---------------------------------------------------------------- getting it

enum Trouble {
    /// No answer, or one that stopped partway: worth another try, unlike a full disk.
    Lost,
    Stopped,
    No(String),
}

fn fetch_rest(info: &Info, stop: &AtomicBool, said: &dyn Fn(Step, f32, String)) -> Result<(), Trouble> {
    let file = part_file();
    let had = length(&file);
    if net::is_offline() {
        return Err(Trouble::Lost);
    }
    let mut req = net::AGENT.get(&info.url).header("User-Agent", "Yield-Updater").header("Accept-Encoding", "identity");
    if had > 0 {
        req = req.header("Range", format!("bytes={had}-"));
    }
    let mut answer = req.call().map_err(|_| Trouble::Lost)?;
    let status = answer.status().as_u16();
    match status {
        200 | 206 => {}
        416 => {
            let _ = std::fs::remove_file(&file); // not a part of this file
            return Err(Trouble::Lost);
        }
        408 | 429 | 500.. => return Err(Trouble::Lost),
        _ => return Err(Trouble::No(t("GitHub didn't give out the update. Try again in a moment.").into())),
    }
    let mut done = if status == 206 { had } else { 0 };
    let cant = |e: std::io::Error| Trouble::No(e.to_string());
    let mut out = std::fs::OpenOptions::new().create(true).write(true).append(status == 206).truncate(status != 206).open(&file).map_err(cant)?;
    let mut from = answer.body_mut().as_reader();
    let mut buf = vec![0u8; 1 << 16];
    let (clock, began) = (Instant::now(), done);
    let mut last = None::<Instant>;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Trouble::Stopped);
        }
        let n = from.read(&mut buf).map_err(|_| Trouble::Lost)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > info.size {
            return Err(Trouble::No(t("The download didn't match GitHub's checksum, so it was thrown away.").into()));
        }
        out.write_all(&buf[..n]).map_err(cant)?;
        if last.is_none_or(|l| l.elapsed() > Duration::from_millis(150)) {
            last = Some(Instant::now());
            let secs = clock.elapsed().as_secs_f64();
            let speed = (done - began) as f64 / secs.max(0.001);
            let mut words = tf("{0} of {1}", &[&megabytes(done), &megabytes(info.size)]);
            if secs > 0.8 && speed > 1000.0 {
                words += &format!("  ·  {}/s", megabytes(speed as u64));
            }
            said(Step::Getting, done as f32 / info.size as f32, words);
        }
    }
    if done < info.size { Err(Trouble::Lost) } else { Ok(()) }
}

/// Gets an update onto this PC, checked and ready to go in; the running copy isn't touched. Stopping is how it's paused:
/// called again, it carries on from what's there.
fn prepare(info: &Info, stop: &AtomicBool, said: &dyn Fn(Step, f32, String)) -> Result<(), Trouble> {
    match kept() {
        Some(k) if k.update.sha256 == info.sha256 => {
            if k.file.as_ref().is_some_and(|f| f.exists()) {
                return Ok(());
            }
        }
        _ => discard(),
    }
    let no = |s: &str| Trouble::No(t(s).into());
    let exe = program().ok_or_else(|| no(crate::lang::here("Couldn't find Yield.exe.", "Couldn't find Yield's own file.")))?;
    let home = exe.parent().unwrap_or(Path::new("."));
    // Better to say so now than after the whole download.
    let probe = home.join(format!(".yield-{}", std::process::id()));
    if std::fs::write(&probe, []).is_err() {
        return Err(Trouble::No(tf(crate::lang::here("Yield can't change files in {0}. Move Yield.exe to a folder you own, like Documents, and try again.", "Yield can't change files in {0}. Move Yield.AppImage to a folder you own, like Documents, and try again."), &[&home.display()])));
    }
    let _ = std::fs::remove_file(probe);
    keep(Some(&Kept { update: info.clone(), file: None, paused: false }));
    let part = part_file();
    let mut wait = 1;
    while length(&part) != info.size {
        let before = length(&part);
        match fetch_rest(info, stop, said) {
            Ok(()) => {}
            Err(Trouble::Lost) => {
                wait = if length(&part) > before { 1 } else { (wait * 2).min(30) };
                said(Step::Waiting, length(&part) as f32 / info.size as f32, t("Waiting for a connection").into());
                for _ in 0..wait * 10 {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Trouble::Stopped);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Err(Trouble::No(why)) => {
                discard();
                return Err(Trouble::No(why));
            }
            Err(e) => return Err(e),
        }
    }
    said(Step::Checking, 1.0, t("Comparing it with GitHub's checksum").into());
    if !is_it(&part, info) {
        discard();
        return Err(no("The download didn't match GitHub's checksum, so it was thrown away."));
    }
    // On the same drive as the program, so that putting it in is only a rename.
    let mut ready = dir().join(PROGRAM);
    if same_drive(&exe, &ready) {
        std::fs::rename(&part, &ready).map_err(|e| Trouble::No(e.to_string()))?;
    } else {
        ready = beside(&exe, "update");
        std::fs::copy(&part, &ready).map_err(|e| Trouble::No(e.to_string()))?;
        let _ = std::fs::remove_file(&part);
    }
    keep(Some(&Kept { update: info.clone(), file: Some(ready), paused: false }));
    Ok(())
}

// ---------------------------------------------------------------- putting it in

/// An update that's ready goes in place of the running copy. Returns what to start, or None if there is none. Only the
/// very file that was checked goes in, and never over a copy that's newer by now.
pub fn put_in() -> Result<Option<PathBuf>, String> {
    let Some(k) = kept() else { return Ok(None) };
    let Some(ready) = k.file.as_ref() else { return Ok(None) };
    if !newer(&k.update.tag, VERSION) || !is_it(ready, &k.update) {
        discard();
        return Ok(None);
    }
    let exe = program().ok_or("where Yield is isn't known")?;
    let old = beside(&exe, &format!("{}.{OLD}", store::now_secs()));
    #[cfg(unix)]
    std::fs::set_permissions(ready, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(|e| e.to_string())?;
    std::fs::rename(&exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(ready, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.to_string());
    }
    let _ = std::fs::write(dir().join("updated.json"), serde_json::to_vec(&k.update).unwrap_or_default());
    keep(None);
    Ok(Some(exe))
}

/// Starts the new copy, which waits for this one to be gone.
pub fn start(exe: &Path, args: &[&str]) {
    let me = std::process::id().to_string();
    if let Err(e) = std::process::Command::new(exe).args(["--updated", &me]).args(args).spawn() {
        store::log(&format!("update: couldn't start again: {e}"));
    }
}

/// `--updated <process>`: waits for the copy this one takes over from.
pub fn wait_for(process: &str) {
    #[cfg(unix)]
    if let Ok(n) = process.parse::<i32>() {
        let since = Instant::now();
        while n > 1 && unsafe { libc::kill(n, 0) } == 0 && since.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        let Ok(n) = process.parse() else { return };
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, n) {
            WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
}

/// The programs that stepped aside for an update go.
fn clean_up() {
    let Some(exe) = program() else { return };
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    for f in exe.parent().and_then(|d| d.read_dir().ok()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_lowercase();
        if n.starts_with(&name) && n.ends_with(&format!(".{OLD}")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

// ---------------------------------------------------------------- what the app does with it

fn ago(iso: &str) -> String {
    let days = crate::home::days_since(iso);
    if days < 1.0 / 24.0 {
        t("just now").into()
    } else if days < 1.0 {
        tf("{0} h ago", &[&((days * 24.0) as i64)])
    } else if days < 2.0 {
        t("yesterday").into()
    } else {
        tf("{0} days ago", &[&(days as i64)])
    }
}

impl App {
    /// Called by the window once it's up.
    pub fn start_updates(&mut self) {
        if let Some(now) = read::<Info>("updated.json") {
            let _ = std::fs::remove_file(dir().join("updated.json"));
            if now.tag.trim_start_matches('v') == VERSION {
                let words = tf("{0} is in", &[&now.title]);
                (self.update.info, self.update.step) = (Some(now), Step::Installed);
                self.offer(&words, |a| a.show_update());
                self.tip_notice("See what's new");
            }
        }
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(3)); // out of the way of starting up
            clean_up();
            loop {
                post(|app| if app.update.checked.is_none_or(|c| c.elapsed() > Duration::from_secs(6 * 3600)) { app.look_for_update(false) });
                std::thread::sleep(Duration::from_secs(30 * 60));
            }
        });
    }

    fn tip_notice(&mut self, tip: &'static str) {
        if let Some(n) = &mut self.notice {
            n.tip = tip;
        }
    }

    pub fn look_for_update(&mut self, asked: bool) {
        let u = &mut self.update;
        if u.checking || !matches!(u.step, Step::None | Step::Found | Step::Installed) || net::is_offline() && !asked {
            return;
        }
        u.checking = true;
        if asked {
            u.status = t("Looking for a newer version").into();
        }
        spawn(look, move |app, found| app.looked(found, asked));
    }

    fn looked(&mut self, found: net::Result<Option<Info>>, asked: bool) {
        self.update.checking = false;
        let info = match found {
            Err(e) => {
                // Offline, GitHub's limit, ...: it looks again later.
                store::log(&format!("update: {e}"));
                if asked {
                    self.update.status = t("Couldn't reach GitHub").into();
                    self.fail_by(t("Couldn't look for updates"), &e);
                }
                return;
            }
            Ok(None) => {
                self.update.checked = Some(Instant::now());
                self.update.status = t("You have the newest version").into();
                return;
            }
            Ok(Some(i)) => i,
        };
        self.update.checked = Some(Instant::now());
        if !asked && self.set.skipped_update.as_ref() == Some(&info.tag) {
            self.update.status = tf("{0} is out. You skipped it", &[&info.title]);
            return;
        }
        self.update.status = tf("{0} is out", &[&info.title]);
        if self.update.step == Step::Found && self.update.info.as_ref().is_some_and(|i| i.tag == info.tag) {
            if asked {
                self.show_update();
            }
            return;
        }
        // Part of it (or all) may be here from last time.
        let here = kept().filter(|k| k.update.sha256 == info.sha256);
        let words = self.update.status.clone();
        let size = info.size;
        (self.update.info, self.update.error, self.update.part) = (Some(info), None, None);
        match here {
            Some(Kept { file: Some(f), .. }) if f.exists() => self.update.step = Step::Ready,
            Some(Kept { paused: true, .. }) => {
                self.update.part = Some(length(&part_file()) as f32 / size as f32);
                self.update.step = Step::Paused;
                self.update.detail = self.paused_words();
            }
            here => {
                self.update.step = Step::Found;
                if (here.is_some() || self.set.updates_auto) && !packaged() {
                    self.get_update(true);
                } else if !asked {
                    self.offer(&words, |a| a.show_update());
                    self.tip_notice("See what's new");
                }
            }
        }
        if asked {
            self.show_update();
        }
    }

    pub fn show_update(&mut self) {
        if self.update.info.is_some() {
            self.cinema = false;
            self.overlay = Overlay::Update;
        }
    }

    fn paused_words(&self) -> String {
        match (&self.update.info, self.update.part) {
            (Some(i), Some(p)) => tf("Paused at {0} of {1}", &[&megabytes((p as f64 * i.size as f64) as u64), &megabytes(i.size)]),
            _ => t("Paused").into(),
        }
    }

    pub fn get_update(&mut self, quiet: bool) {
        let run = self.next_number();
        let u = &mut self.update;
        let Some(info) = u.info.clone().filter(|_| matches!(u.step, Step::Found | Step::Paused)) else { return };
        (u.quiet, u.error, u.step, u.run) = (quiet, None, Step::Getting, run);
        u.number = run;
        u.detail = t("Getting ready").into();
        let before = std::mem::replace(&mut u.stop, Default::default());
        before.store(true, Ordering::Relaxed);
        let stop = u.stop.clone();
        let work = move || {
            // One that was just paused still has the file open.
            static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _one = ONE.lock();
            if stop.load(Ordering::Relaxed) {
                return Err(Trouble::Stopped);
            }
            let said = |step: Step, part: f32, words: String| post(move |app| if app.update.run == run {
                (app.update.step, app.update.part, app.update.detail) = (step, Some(part), words);
            });
            prepare(&info, &stop, &said)
        };
        spawn(work, move |app, done| app.update_came(run, done));
    }

    fn update_came(&mut self, run: u64, done: Result<(), Trouble>) {
        if self.update.run != run {
            return; // paused or called off, and that's been said
        }
        let ours = self.update.number;
        self.drop_notice(ours);
        match done {
            Ok(()) => {
                let title = self.update.info.as_ref().map_or(String::new(), |i| i.title.clone());
                self.update.step = Step::Ready;
                self.update.status = tf("{0} goes in the next time Yield starts", &[&title]);
                if self.overlay != Overlay::Update {
                    self.done(t("Update ready"));
                    if let Some(n) = &mut self.notice {
                        n.click = Some(Box::new(|a: &mut App| a.show_update()));
                        n.tip = "Restart now, or let it go in next time";
                        n.until = Some(Instant::now() + Duration::from_secs(6));
                    }
                }
            }
            Err(Trouble::No(why)) => {
                (self.update.step, self.update.part, self.update.error) = (Step::Found, None, Some(why.clone()));
                if self.overlay != Overlay::Update {
                    self.fail(t("Couldn't get the update"), &why);
                }
            }
            Err(_) => {}
        }
    }

    /// Lets go of the download that's going on.
    fn let_go(&mut self) {
        self.update.stop.store(true, Ordering::Relaxed);
        self.update.run = 0;
        let ours = self.update.number;
        self.drop_notice(ours);
    }

    /// The main button, and the mark itself: download, pause, carry on, restart.
    fn update_main(&mut self) {
        match self.update.step {
            Step::Found | Step::Paused if packaged() => {
                self.overlay = Overlay::None;
                crate::win::open(RELEASES);
            }
            Step::Found | Step::Paused => self.get_update(false),
            Step::Getting | Step::Waiting => {
                self.let_go();
                self.update.detail = self.paused_words();
                self.update.step = Step::Paused;
                if let Some(k) = kept().filter(|k| k.file.is_none()) {
                    keep(Some(&Kept { paused: true, ..k }));
                }
            }
            Step::Ready => self.actions.push(WindowAction::Update),
            Step::Installed => self.overlay = Overlay::None,
            _ => {}
        }
    }

    /// Skip this version, or call the download off.
    fn update_link(&mut self) {
        if self.update.step == Step::Found {
            if let Some(i) = &self.update.info {
                self.set.skipped_update = Some(i.tag.clone());
                self.update.status = tf("{0} is out. You skipped it", &[&i.title]);
            }
            self.save_settings();
            self.update.step = Step::None;
            self.overlay = Overlay::None;
            return;
        }
        self.let_go();
        (self.update.step, self.update.part) = (Step::Found, None);
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(400)); // once it has let go of it
            post(|app| if app.update.step == Step::Found { discard() });
        });
    }

    /// The sidebar has it while there's one to get, or it's coming in.
    pub fn has_update(&self) -> bool {
        self.update.info.is_some() && !matches!(self.update.step, Step::None | Step::Installed)
    }

    pub fn update_name(&self) -> String {
        match (self.update.step, self.update.part) {
            (Step::Getting, Some(p)) => tf("Updating {0}%", &[&((p * 100.0) as i32)]),
            (Step::Getting, None) => t("Updating").into(),
            (Step::Paused, _) => t("Update paused").into(),
            (Step::Waiting, _) => t("No connection").into(),
            (Step::Checking, _) => t("Checking update").into(),
            (Step::Ready, _) => t("Restart to update").into(),
            _ => t("Update").into(),
        }
    }

    pub fn update_status(&self) -> &str {
        if self.update.status.is_empty() { t("Looks for a newer version when it starts, and every few hours") } else { &self.update.status }
    }

    /// While its screen is closed, a notice says how it's going. Anything else that's said goes first.
    pub fn show_updating(&mut self) {
        let u = &self.update;
        if u.number == 0 {
            return;
        }
        let going = matches!(u.step, Step::Getting | Step::Waiting | Step::Checking) && !u.quiet && self.overlay != Overlay::Update;
        let ours = self.notice.as_ref().is_some_and(|n| n.number == u.number);
        if !going {
            if ours {
                self.notice = None;
            }
            return;
        }
        let text = match (u.step, u.part) {
            (Step::Waiting, _) => t("Update: waiting for a connection").to_string(),
            (Step::Checking, _) => t("Checking the update").into(),
            (_, Some(p)) => tf("Downloading the update {0}%", &[&((p * 100.0) as i32)]),
            _ => t("Getting the update").into(),
        };
        match &mut self.notice {
            Some(n) if ours => (n.text, n.part) = (text, u.part),
            Some(_) => {}
            None => self.notice = Some(Notice { text, tone: Tone::Busy, part: u.part, until: None, click: Some(Box::new(|a: &mut App| a.show_update())), tip: "See the details", number: u.number }),
        }
    }

    /// For pictures of the screen: an update that isn't there.
    pub fn pretend_update(&mut self, step: &str) {
        let notes = "### New\n- **An updater**, so this is the last version you have to fetch by hand.\n- **Downloads** can be paused and called off.\n\n### Fixes\n- Songs from the cache know how long they are again.\n- The highlight glides from one row to the next.";
        self.update.info = Some(Info { tag: "v2099.1.1".into(), title: "Yield 2099.1.1".into(), tagline: "a pretend update".into(), published: store::now_iso(), size: 8_105_472, notes: notes.into(), behind: 1, ..Default::default() });
        (self.update.step, self.update.part) = match step {
            "getting" => (Step::Getting, Some(0.42)),
            "paused" => (Step::Paused, Some(0.42)),
            "ready" => (Step::Ready, None),
            _ => (Step::Found, None),
        };
        self.update.detail = if step == "getting" { "3.2 MB of 7.7 MB  ·  2.1 MB/s".into() } else { self.paused_words() };
        self.show_update();
    }
}

// ---------------------------------------------------------------- the screen

impl Update {
    /// The mark: whether it turns, how much of it is lit, and whether it's a check mark.
    pub fn mark(&self) -> (Going, Option<f32>, bool) {
        let going = match self.step {
            Step::Getting | Step::Checking => Going::Yes,
            Step::Paused | Step::Waiting => Going::Paused,
            _ => Going::No,
        };
        let part = self.part.filter(|_| matches!(self.step, Step::Getting | Step::Paused | Step::Waiting));
        (going, part, matches!(self.step, Step::Ready | Step::Installed))
    }

    fn line(&self) -> String {
        match (self.step, &self.info) {
            (Step::Found, Some(i)) => {
                let mut facts = vec![tf("Released {0}", &[&ago(&i.published)]), megabytes(i.size)];
                if i.behind > 1 {
                    facts.push(tf("{0} versions since yours", &[&i.behind]));
                }
                facts.join("  ·  ")
            }
            (Step::Ready, _) => t("Downloaded and checked").into(),
            (Step::Installed, _) => t("You're on it now").into(),
            _ => self.detail.clone(),
        }
    }
}

/// Like Settings, it opens over the blurred app.
pub fn draw(app: &mut App, ui: &mut Ui) {
    let Some(info) = app.update.info.clone() else {
        app.overlay = Overlay::None;
        return;
    };
    let p = ui.p;
    let step = app.update.step;
    let r = rect(0.0, 6.0, ui.w, ui.h).center(580f32.min(ui.w - 48.0), 680f32.min(ui.h - 92.0));
    crate::overlays::card(ui, r);
    let (x, w, cx) = (r.x + 30.0, r.w - 60.0, r.mid().0);
    let main = match step {
        Step::Found if app.update.error.is_some() => "Try again",
        Step::Found => "Download",
        Step::Getting | Step::Waiting => "Pause",
        Step::Paused => "Carry on",
        Step::Ready => "Restart now",
        Step::Installed => "Close",
        _ => "",
    };
    let b = rect(cx - 58.0, r.y + 26.0, 116.0, 116.0);
    let mut hit = false;
    if !main.is_empty() {
        let got = ui.press(id("update mark"), b);
        ui.light(id("update mark"), b, 58.0, got.hover);
        if got.hover {
            ui.tip(id("update mark"), b, t(main));
        }
        hit = got.clicked;
    }
    let (going, part, done) = app.update.mark();
    marks::download(ui, id("update mark"), b.mid(), 92.0, 24, going, part, done, p.accent);
    let mut y = b.bottom() + 10.0;
    ui.g.text(&info.title, rect(x, y, w, 38.0), &Font { display: true, ..Font::new(28.0, 700) }.center(), p.text);
    y += 40.0;
    if !info.tagline.is_empty() {
        ui.g.text(&info.tagline, rect(x, y, w, 22.0), &Font::new(14.5, 500).center(), p.text);
        y += 23.0;
    }
    ui.g.text(&app.update.line(), rect(x, y + 6.0, w, 20.0), &Font::new(13.0, 500).center(), p.subtle);
    y += 27.0;
    if let Some(e) = app.update.error.clone() {
        let f = Font::new(13.0, 600).center().wrap(0);
        y += ui.g.text(&e, rect(x, y + 4.0, w, 60.0), &f, p.warn).1 + 6.0;
    }
    // What's new, between the facts and the buttons.
    let foot = r.bottom() - 24.0 - 36.0;
    let hint = match step {
        Step::Found => "Your library, playlists and settings stay as they are.",
        Step::Getting | Step::Paused | Step::Waiting | Step::Checking => "Hide this and keep listening. If it's cut off, it picks up where it was.",
        Step::Ready => "It goes in the next time Yield starts. Restart now and your song carries on.",
        _ => "",
    };
    let box_ = rect(x, y + 14.0, w, (foot - 16.0 - if hint.is_empty() { 0.0 } else { 34.0 } - y - 14.0).max(40.0));
    ui.plate(box_, 14.0, p.card);
    notes(ui, box_.inset(1.0), &info.notes);
    if !hint.is_empty() {
        ui.g.text(t(hint), rect(x, box_.bottom() + 14.0, w, 18.0), &Font::new(12.5, 500).center(), p.subtle);
    }
    let link = match step {
        Step::Found => "Skip this version",
        Step::Getting | Step::Paused | Step::Waiting => "Cancel",
        _ => "",
    };
    if !link.is_empty() {
        let lw = ui.small_width(t(link), false);
        let l = rect(x, foot, lw, 36.0);
        let got = ui.press(id("update link"), l);
        ui.light(id("update link"), l, 12.0, got.hover);
        ui.g.text_mid(t(link), l, &Font::new(13.0, 600).center(), p.subtle);
        if got.clicked {
            return app.update_link();
        }
    }
    let mut right = x + w;
    if !main.is_empty() {
        let bw = ui.pill_width(t(main), false).max(112.0);
        hit |= ui.pill(id("update main"), t(main), None, rect(right - bw, foot, bw, 36.0), true);
        right -= bw + 8.0;
    }
    let other = match step {
        Step::Found => "Not now",
        Step::Ready => "Later",
        Step::None | Step::Installed => "",
        _ => "Hide",
    };
    if !other.is_empty() {
        let bw = ui.pill_width(t(other), false).max(92.0);
        if ui.pill(id("update other"), t(other), None, rect(right - bw, foot, bw, 36.0), false) {
            app.overlay = Overlay::None; // whatever is going on goes on
        }
    }
    if hit {
        app.update_main();
    }
}

/// The notes are Markdown: headings, bullets and **bold** are drawn; the rest is plain text.
fn notes(ui: &mut Ui, r: Rect, text: &str) {
    let p = ui.p;
    let text = if text.trim().is_empty() { t("Fixes and improvements.") } else { text };
    let sid = Ui::scroll_id("update notes", false);
    let known = ui.sizes.get(&sid).copied().unwrap_or(r.h);
    let off = ui.scroll(sid, r, known);
    ui.fade(sid, r);
    ui.clip(r);
    let (x, w) = (r.x + 20.0, r.w - 40.0);
    let top = r.y + 16.0 - off;
    let mut y = top;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let first = y == top;
        if line.starts_with('#') {
            let big = line.starts_with("## ");
            y += if first { 0.0 } else if big { 24.0 } else { 16.0 };
            y += flow(ui, line.trim_start_matches(['#', ' ']), x, y, w, if big { 15.5 } else { 13.5 }, true) + 4.0;
        } else if let Some(rest) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
            y += 4.0;
            ui.g.circle(x + 4.2, y + 9.7, 2.25, p.subtle);
            y += flow(ui, rest, x + 16.0, y, w - 16.0, 13.0, false);
        } else {
            y += if first { 0.0 } else { 8.0 };
            y += flow(ui, line, x, y, w, 13.0, false);
        }
    }
    ui.unclip();
    ui.unfade();
    let tall = y - top + 40.0;
    if (tall - known).abs() > 0.5 {
        ui.sizes.insert(sid, tall);
        ui.busy = true;
    }
    ui.scrollbar(sid, r);
}

/// Words one after the other, the **bold** ones heavier; `code` and [links](url) as their text. Returns how high it is.
fn flow(ui: &mut Ui, text: &str, x: f32, y: f32, w: f32, size: f32, heading: bool) -> f32 {
    let p = ui.p;
    let mut plain = String::new();
    let mut rest = text;
    while let Some(a) = rest.find('[') {
        match rest[a..].find("](").and_then(|b| rest[a + b..].find(')').map(|c| (a + b, a + b + c))) {
            Some((b, c)) => {
                plain += &rest[..a];
                plain += &rest[a + 1..b];
                rest = &rest[c + 1..];
            }
            None => break,
        }
    }
    plain += rest;
    let plain = plain.replace('`', "");
    let (light, heavy) = (Font::new(size, if heading { 700 } else { 400 }), Font::new(size, if heading { 700 } else { 600 }));
    let high = if heading { size * 1.4 } else { 19.0 };
    let space = ui.g.measure("a b", &light, 0.0).0 - ui.g.measure("ab", &light, 0.0).0;
    let (mut cx, mut cy) = (0.0, 0.0);
    for (i, part) in plain.split("**").enumerate() {
        let bold = i % 2 == 1;
        let (f, c) = if bold { (&heavy, p.text) } else { (&light, if heading { p.text } else { p.subtle }) };
        if part.starts_with(' ') && cx > 0.0 {
            cx += space;
        }
        let mut words = part.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let ww = ui.g.measure(word, f, 0.0).0;
            if cx > 0.0 && cx + ww > w {
                (cx, cy) = (0.0, cy + high);
            }
            ui.g.text(word, rect(x + cx, y + cy, ww + 2.0, high), f, c);
            cx += ww + if words.peek().is_some() || part.ends_with(' ') { space } else { 0.0 };
        }
    }
    cy + high
}

/// Settings, About: which version this is, whether there's a newer one, and whether it may fetch it by itself.
pub fn settings(app: &mut App, ui: &mut Ui, r: &mut crate::settings::Rows) {
    let words = if app.has_update() { "Open" } else { "Check now" };
    let status = app.update_status().to_string();
    if r.button(ui, &icons::AGAIN, &format!("Yield {VERSION}"), &status, (None, words)) {
        if app.has_update() { app.show_update() } else { app.look_for_update(true) }
    }
    let mut on = app.set.updates_auto;
    if r.switch(ui, &icons::DOWNLOAD, "Download updates by themselves", "Yield never restarts on its own: an update goes in the next time it starts", &mut on) {
        app.set.updates_auto = on;
        app.save_settings();
        if on && app.update.step == Step::Found {
            app.get_update(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FROM: &str = "https://github.com/YesD3v/Yield/releases/download/";

    fn release(tag: &str) -> Value {
        json!({ "tag_name": tag, "name": format!("Yield {} — something new", &tag[1..]), "published_at": "2026-12-20T10:00:00Z", "draft": false, "prerelease": false,
            "body": format!("Download it.\n\n## New in this build\n- **{tag}** has news\n\nSHA-256: `abc`"),
            "assets": [{ "name": PROGRAM, "size": 100, "digest": format!("sha256:{}", "a".repeat(64)), "browser_download_url": format!("{FROM}{tag}/{PROGRAM}") }] })
    }

    #[test]
    fn versions_are_numbers() {
        assert!(newer("v2026.12.19.2", "2026.12.19"));
        assert!(newer("2026.12.19", "2026.12.9"));
        assert!(newer("2027.1.1", "2026.12.31.4"));
        assert!(!newer("v2026.12.19", "2026.12.19"));
        assert!(!newer("2026.12.18", "2026.12.19"));
    }

    #[test]
    fn the_newest_release_is_picked() {
        let all = json!([release("v2026.12.20"), release("v2026.12.21"), release("v2026.12.19"), release("v2026.12.1")]);
        let i = pick(&all, "2026.12.19", FROM).unwrap();
        assert_eq!((i.tag.as_str(), i.title.as_str(), i.tagline.as_str(), i.behind), ("v2026.12.21", "Yield 2026.12.21", "something new", 2));
        assert!(i.notes.contains("v2026.12.20") && !i.notes.contains("SHA-256") && !i.notes.contains("Download it"));
        assert_eq!(pick(&all, "2026.12.21", FROM), None);
    }

    #[test]
    fn only_files_that_can_be_trusted_count() {
        let with = |change: &dyn Fn(&mut Value)| {
            let mut r = release("v2027.1.1");
            change(&mut r);
            pick(&json!([r]), "2026.12.19", FROM)
        };
        assert!(with(&|_| {}).is_some());
        assert_eq!(with(&|r| r["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(with(&|r| r["assets"][0]["digest"] = json!("sha256:1234")), None);
        assert_eq!(with(&|r| r["assets"][0]["browser_download_url"] = json!("https://github.com/someone/else/releases/download/v1/x")), None);
        assert_eq!(with(&|r| r["assets"][0]["name"] = json!("Other.exe")), None);
        assert_eq!(with(&|r| r["draft"] = json!(true)), None);
        assert_eq!(with(&|r| r["prerelease"] = json!(true)), None);
    }

    #[test]
    fn checksums_are_right() {
        assert_eq!(checksum(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    /// Asks the real GitHub: cargo test the_real_releases -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_real_releases() {
        let v = net::get_json(&super::FROM.0, &[("User-Agent", "Yield-Updater"), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")]);
        println!("{} -> {}", super::FROM.0, v.as_ref().map_or_else(|e| format!("error {e}"), |v| v.to_string().chars().take(200).collect()));
        let found = pick(&v.unwrap(), "2026.1.1", &super::FROM.1).expect("a release");
        println!("{} {} bytes {}", found.title, found.size, found.url);
        // Its file answers, and goes on from the middle.
        let part = net::AGENT.get(&found.url).header("User-Agent", "Yield-Updater").header("Range", format!("bytes={}-", found.size - 10)).call().unwrap();
        assert_eq!(part.status().as_u16(), 206);
    }
}
