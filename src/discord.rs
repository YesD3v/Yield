// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The status on Discord: the song, its artist, a bar with the time and the cover. It talks to the Discord app on
//! this PC over its pipe (on Linux a socket); without Discord it quietly looks again now and then.

use crate::app::App;
use crate::links;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::io::{Read, Write};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const APP: &str = "1583849382069936184";
/// The app's icon there, until Discord has said which it is now.
const ICON: &str = "28be8cc2c89ba77b3a46f2c7c41b27f9";
const HOME: &str = "https://yesdev.net/yield/";
static NEWEST: OnceLock<String> = OnceLock::new();

fn icon() -> String {
    let hash = NEWEST.get().map_or(ICON, |s| s);
    format!("https://cdn.discordapp.com/app-icons/{APP}/{hash}.png?size=256")
}

static TO: OnceLock<Sender<Option<Value>>> = OnceLock::new();

/// Whose Discord it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub name: String,
    pub picture: String,
}

/// Discord should be asked who it belongs to, even with nothing to show.
static MEET: AtomicBool = AtomicBool::new(false);

/// What Discord says when it's greeted: also whose it is.
fn account(hello: &Value) -> Option<Account> {
    let u = hello.pointer("/data/user")?;
    let number = u["id"].as_str().filter(|i| i.bytes().all(|b| b.is_ascii_digit()))?;
    let name = u["global_name"].as_str().filter(|n| !n.is_empty()).or(u["username"].as_str())?.to_string();
    let picture = match u["avatar"].as_str().filter(|a| a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        Some(a) => format!("https://cdn.discordapp.com/avatars/{number}/{a}.png?size=128"),
        // Without a picture of its own, Discord gives an account one of six.
        None => format!("https://cdn.discordapp.com/embed/avatars/{}.png", (number.parse::<u64>().ok()? >> 22) % 6),
    };
    Some(Account { name, picture })
}

/// Discord wants 2 to 128 letters.
fn fit(s: &str) -> Option<String> {
    let s = s.trim();
    match s.chars().count() {
        0 => None,
        1 => Some(format!("{s} ")),
        n if n > 128 => Some(s.chars().take(127).chain(['…']).collect()),
        _ => Some(s.into()),
    }
}

/// What Discord is told; None for nothing.
pub fn activity(app: &App, now_ms: i64) -> Option<Value> {
    let (set, t) = (&app.set, app.current.as_ref()?);
    // (A song that's still loading counts: it's about to play.)
    let playing = app.playing_here() || app.resolving && !app.hold;
    if !set.discord_rpc || !playing && !set.discord_while_paused {
        return None;
    }
    let song = set.discord_show_song;
    // The cover would give the song away, so it only shows along with it.
    let cover = links::cover(t).filter(|u| song && set.discord_show_cover && u.starts_with("http"));
    let mut assets = json!({"large_image": cover.clone().unwrap_or_else(icon)});
    // In its corner: whoever plays, or the app.
    let face = t.everyone().first().and_then(|a| app.faces.get(&a.name.to_lowercase())).filter(|u| song && set.discord_show_artist && u.starts_with("http"));
    if let Some(f) = face {
        assets["small_image"] = f.clone().into();
        assets["small_text"] = t.everyone().first().and_then(|a| fit(&a.name)).unwrap_or("Yield".into()).into();
    } else if cover.is_some() || !playing {
        assets["small_image"] = icon().into();
        assets["small_text"] = if playing { "Yield" } else { "Paused" }.into();
    }
    if !song {
        assets["large_text"] = "Yield".into();
    } else if let Some(album) = fit(&t.album).filter(|a| set.discord_show_album && a != "YouTube") {
        assets["large_text"] = album.into();
    }
    let mut a = json!({"type": 2, "assets": assets});
    if song {
        a["details"] = fit(&t.title).unwrap_or("Unknown song".into()).into();
        a["state"] = fit(&t.artist).unwrap_or("Unknown artist".into()).into();
        a["status_display_type"] = match set.discord_status.as_str() { "artist" => 1, "song" => 2, _ => 0 }.into();
    }
    // Until it runs there's no telling where it is.
    if set.discord_show_progress && app.playing_here() && app.length > 0.0 {
        // Discord counts in real time: at another speed the song takes longer or shorter.
        let speed = set.speed.clamp(0.5, 2.0);
        let start = now_ms - (app.position_here() / speed * 1000.0) as i64;
        a["timestamps"] = json!({"start": start, "end": start + (app.length / speed * 1000.0) as i64});
    }
    if set.discord_buttons {
        let mut b = Vec::new();
        if let Some(id) = t.youtube_id.as_ref().filter(|_| song && t.local_path.is_none()) {
            b.push(json!({"label": "Play this song", "url": format!("https://music.youtube.com/watch?v={id}")}));
        }
        b.push(json!({"label": "Get Yield", "url": HOME}));
        a["buttons"] = b.into();
    }
    Some(a)
}

impl App {
    /// The settings are open: whose Discord it is should be known.
    pub fn meet_discord(&mut self) {
        if self.discord_account.is_none() && self.set.discord_rpc && !self.pretend && !MEET.swap(true, Ordering::Relaxed) {
            self.show_discord();
        }
    }

    pub fn show_discord(&mut self) {
        // (A test out of sight has nothing to say to whoever's Discord is open here.)
        if self.pretend || std::env::var_os("YIELD_OFFSCREEN").is_some() {
            return;
        }
        // Its picture is looked up along with the song.
        if let Some(a) = self.current.as_ref().filter(|_| self.set.discord_rpc && self.set.discord_show_artist).and_then(|s| s.everyone().into_iter().next()) {
            let _ = self.face(&a.name);
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let a = activity(self, now);
        if a.is_none() && TO.get().is_none() && !MEET.load(Ordering::Relaxed) {
            return; // nothing to show, and never connected: no need for Discord at all
        }
        let to = TO.get_or_init(|| {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                // A new icon put up in the developer portal has a new address: it's asked for once.
                let found = crate::net::get_json(&format!("https://discord.com/api/v10/applications/{APP}/rpc"), &[]).ok();
                if let Some(hash) = found.as_ref().and_then(|v| v["icon"].as_str()) {
                    let _ = NEWEST.set(hash.into());
                    crate::app::post(|app| app.show_discord());
                }
            });
            std::thread::spawn(move || talk(rx, "discord-ipc-"));
            tx
        });
        let _ = to.send(a);
    }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;

/// Discord's end, wherever it is. (There can be more than one Discord: they're numbered.)
fn reach(name: &str) -> Option<Pipe> {
    #[cfg(windows)]
    return (0..10).find_map(|i| Pipe::options().read(true).write(true).open(format!(r"\\.\pipe\{name}{i}")).ok());
    #[cfg(unix)]
    {
        // In a Flatpak or a Snap it has a folder of its own.
        let places = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(std::env::var_os).chain(["/tmp".into()]).map(std::path::PathBuf::from);
        let all = places.flat_map(|p| ["", "app/com.discordapp.Discord", "snap.discord", ".flatpak/com.discordapp.Discord/xdg-run", "app/dev.vencord.Vesktop", ".flatpak/dev.vencord.Vesktop/xdg-run"].map(|d| p.join(d)));
        let found = all.into_iter().find_map(|d| (0..10).find_map(|i| Pipe::connect(d.join(format!("{name}{i}"))).ok()))?;
        let _ = found.set_read_timeout(Some(Duration::from_secs(20)));
        Some(found)
    }
}

fn say(pipe: &mut Pipe, op: u32, v: &Value) -> std::io::Result<Value> {
    let body = v.to_string();
    let mut frame = op.to_le_bytes().to_vec();
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    pipe.write_all(&frame)?;
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let n = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    let bad = || std::io::Error::other("Discord closed the connection");
    if n > 1 << 20 {
        return Err(bad());
    }
    let mut body = vec![0; n];
    pipe.read_exact(&mut body)?;
    if head[0] == 2 { Err(bad()) } else { Ok(serde_json::from_slice(&body).unwrap_or_default()) }
}

/// The same thing to show. (Where the song started is worked out anew each time: a moment's difference isn't one.)
fn same(a: &Option<Value>, b: &Option<Value>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    let start = |v: &Value| v["timestamps"]["start"].as_i64();
    let rest = |v: &Value| {
        let mut v = v.clone();
        v.as_object_mut().map(|o| o.remove("timestamps"));
        v
    };
    let near = match (start(a), start(b)) {
        (Some(x), Some(y)) => (x - y).abs() < 1200 && {
            let long = |v: &Value| v["timestamps"]["end"].as_i64().unwrap_or(0) - start(v).unwrap_or(0);
            (long(a) - long(b)).abs() < 1200
        },
        (None, None) => true,
        _ => false,
    };
    near && rest(a) == rest(b)
}

/// Discord takes five changes in 20 seconds and forgets about any more. So the last one of a few quick skips waits for
/// its turn instead of getting lost: this is how long.
fn turn(sent: &[Instant], now: Instant) -> Duration {
    const MOST: usize = 5;
    let each = Duration::from_secs(21);
    if sent.len() < MOST { Duration::ZERO } else { (sent[sent.len() - MOST] + each).saturating_duration_since(now) }
}

/// The internet is back: Discord is told once more, as it may have missed the cover.
pub static AGAIN: AtomicBool = AtomicBool::new(false);

/// Discord fetches the pictures itself and answers with its own copies of them ("mp:..."). Whether the cover isn't among
/// them: then it shows the app's icon, and goes on doing so until it's told again.
fn lost_cover(told: &Option<Value>, answer: &Value) -> bool {
    let sent = told.as_ref().and_then(|v| v["assets"]["large_image"].as_str()).is_some_and(|u| u.starts_with("http"));
    let got = || answer["data"]["assets"]["large_image"].as_str().is_some_and(|u| u.starts_with("mp:"));
    sent && (answer["evt"] == "ERROR" || answer["data"].is_object() && !got())
}

/// How long until it's told again, the first time, the second...; after the last it's left at that.
const LATER: [u64; 6] = if cfg!(test) { [100; 6] } else { [4_000, 8_000, 15_000, 30_000, 60_000, 120_000] };

fn talk(rx: Receiver<Option<Value>>, name: &str) {
    let mut pipe: Option<Pipe> = None;
    // What it should show, and what it was told last (None: nothing yet).
    let (mut want, mut sent): (Option<Value>, Option<Option<Value>>) = (None, None);
    let mut n = 0u64;
    let mut times: Vec<Instant> = vec![];
    // The cover got lost: when to say it again, and how often that was done.
    let (mut again, mut tries): (Option<Instant>, usize) = (None, 0);
    loop {
        // (Something is left to say when it isn't its turn yet, or Discord isn't there.)
        let wait = if pipe.is_none() { want.is_some().then_some(Duration::from_secs(20)) } else if sent.as_ref().is_none_or(|s| !same(&want, s)) { Some(turn(&times, Instant::now()).max(Duration::from_millis(50))) } else { again.map(|at| at.saturating_duration_since(Instant::now()).max(turn(&times, Instant::now())).max(Duration::from_millis(50))) };
        let got = if let Some(w) = wait { rx.recv_timeout(w) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match got {
            Ok(v) => want = v,
            Err(RecvTimeoutError::Disconnected) => return, // closing the pipe clears the status
            Err(RecvTimeoutError::Timeout) => {}
        }
        // What follows at once (a new song, then its length, then its cover) goes along.
        while let Ok(v) = rx.recv_timeout(Duration::from_millis(250)) {
            want = v;
        }
        if pipe.is_none() {
            if want.is_none() && !MEET.load(Ordering::Relaxed) {
                continue;
            }
            pipe = reach(name);
            sent = None;
            match pipe.as_mut().map(|p| say(p, 0, &json!({"v": 1, "client_id": APP}))) {
                Some(Ok(hello)) => {
                    if let Some(a) = account(&hello) {
                        crate::app::post(move |app| app.discord_account = Some(a));
                    }
                }
                _ => pipe = None,
            }
        }
        let Some(p) = pipe.as_mut() else { continue };
        if AGAIN.swap(false, Ordering::Relaxed) {
            (sent, tries) = (None, 0);
        }
        let news = sent.as_ref().is_none_or(|s| !same(&want, s));
        if !news && again.is_none_or(|at| Instant::now() < at) || !turn(&times, Instant::now()).is_zero() {
            continue;
        }
        n += 1;
        let cmd = json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": want}, "nonce": n.to_string()});
        if news {
            tries = 0;
        }
        again = None;
        if let Ok(answer) = say(p, 1, &cmd) {
            if lost_cover(&want, &answer) {
                if tries == 0 {
                    crate::store::log(&format!("discord: the cover didn't get there: {}", answer["data"]["message"].as_str().unwrap_or("left out")));
                }
                again = LATER.get(tries).map(|ms| Instant::now() + Duration::from_millis(*ms));
                tries += 1;
            }
            sent = Some(want.clone());
            times.push(Instant::now());
            if times.len() > 20 {
                times.drain(..10);
            }
        } else {
            pipe = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something to talk to instead of Discord, once it's asked for.
    #[cfg(windows)]
    fn stand_in(name: &str) -> impl FnMut() -> Pipe + Send + 'static {
        use std::os::windows::io::FromRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
        use windows::Win32::System::Pipes::*;
        let first = windows::core::HSTRING::from(format!(r"\\.\pipe\{name}0"));
        let handle = unsafe { CreateNamedPipeW(&first, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT, 1, 4096, 4096, 0, None) };
        assert!(!handle.is_invalid());
        let server = handle.0 as isize;
        move || unsafe {
            let _ = ConnectNamedPipe(HANDLE(server as _), None);
            Pipe::from_raw_handle(server as _)
        }
    }

    #[cfg(unix)]
    fn stand_in(name: &str) -> impl FnMut() -> Pipe + Send + 'static {
        let at = std::path::Path::new("/tmp").join(format!("{name}0"));
        let _ = std::fs::remove_file(&at);
        let l = std::os::unix::net::UnixListener::bind(&at).unwrap();
        move || {
            let p = l.accept().unwrap().0;
            let _ = std::fs::remove_file(&at);
            p
        }
    }

    /// A stand-in for Discord: the handshake comes first, then what to show, and nothing is sent twice.
    #[test]
    fn talks_like_discord_expects() {
        let name = format!("yield-test-{}-", std::process::id());
        let mut accept = stand_in(&name);
        let (tx, rx) = channel();
        let (said, hears) = channel();
        std::thread::spawn(move || {
            let mut pipe = accept();
            loop {
                let mut head = [0u8; 8];
                if pipe.read_exact(&mut head).is_err() {
                    return;
                }
                let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
                pipe.read_exact(&mut body).unwrap();
                said.send((head[0], serde_json::from_slice::<Value>(&body).unwrap())).unwrap();
                pipe.write_all(&[1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']).unwrap();
            }
        });
        std::thread::spawn(move || talk(rx, &name));
        let next = || hears.recv_timeout(Duration::from_secs(5));
        tx.send(Some(json!({"details": "One"}))).unwrap();
        let (op, v) = next().unwrap();
        assert_eq!((op, v["client_id"].as_str()), (0, Some(APP)));
        let (op, v) = next().unwrap();
        assert_eq!((op, v["cmd"].as_str(), v.pointer("/args/activity/details").and_then(Value::as_str)), (1, Some("SET_ACTIVITY"), Some("One")));
        tx.send(Some(json!({"details": "One"}))).unwrap(); // the same again: nothing to say
        tx.send(None).unwrap();
        let (_, v) = next().unwrap();
        assert!(v["args"]["activity"].is_null(), "paused: it's cleared");
    }

    /// Discord had no internet when it was told: the cover is sent again until it's there, and then no more.
    #[test]
    fn a_lost_cover_is_sent_again() {
        let name = format!("yield-cover-{}-", std::process::id());
        let mut accept = stand_in(&name);
        let (tx, rx) = channel();
        let (said, hears) = channel();
        std::thread::spawn(move || {
            let mut pipe = accept();
            // The handshake, the cover left out, an error, and then it's there.
            let answers = [json!({"evt": "READY"}), json!({"evt": null, "data": {"assets": {}}}), json!({"evt": "ERROR", "data": {"message": "no"}}), json!({"evt": null, "data": {"assets": {"large_image": "mp:external/a"}}})];
            for n in 0.. {
                let mut head = [0u8; 8];
                if pipe.read_exact(&mut head).is_err() {
                    return;
                }
                let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
                pipe.read_exact(&mut body).unwrap();
                said.send(serde_json::from_slice::<Value>(&body).unwrap()).unwrap();
                let text = answers[n.min(3)].to_string();
                pipe.write_all(&1u32.to_le_bytes()).unwrap();
                pipe.write_all(&(text.len() as u32).to_le_bytes()).unwrap();
                pipe.write_all(text.as_bytes()).unwrap();
            }
        });
        std::thread::spawn(move || talk(rx, &name));
        tx.send(Some(json!({"details": "One", "assets": {"large_image": "https://a/b.jpg"}}))).unwrap();
        hears.recv_timeout(Duration::from_secs(5)).unwrap();
        for _ in 0..3 {
            let v = hears.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(v.pointer("/args/activity/assets/large_image").and_then(Value::as_str), Some("https://a/b.jpg"));
        }
        assert!(hears.recv_timeout(Duration::from_millis(900)).is_err(), "it's there: nothing more to say");
    }

    #[test]
    fn quick_skips_wait_their_turn() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(turn(&[at(0), at(1), at(2), at(3)], at(4)).is_zero());
        assert_eq!(turn(&[at(0), at(1), at(2), at(3), at(4)], at(5)), Duration::from_secs(16));
        assert!(turn(&[at(0), at(1), at(2), at(3), at(4)], at(21)).is_zero());
        let song = |start: i64, cover: &str| Some(json!({"details": "One", "assets": {"large_image": cover}, "timestamps": {"start": start, "end": start + 200_000}}));
        assert!(same(&song(1000, "a"), &song(1300, "a")));
        assert!(!same(&song(1000, "a"), &song(9000, "a")), "a jump in the song");
        assert!(!same(&song(1000, "a"), &song(1000, "b")), "its cover came");
    }

    #[test]
    fn whose_it_is() {
        let a = account(&json!({"evt": "READY", "data": {"user": {"id": "175928847299117063", "username": "nelly", "global_name": "Nelly", "avatar": "8342729096ea3675442027381ff50dfe"}}})).unwrap();
        assert_eq!((a.name.as_str(), a.picture.as_str()), ("Nelly", "https://cdn.discordapp.com/avatars/175928847299117063/8342729096ea3675442027381ff50dfe.png?size=128"));
        let b = account(&json!({"data": {"user": {"id": "175928847299117063", "username": "nelly", "global_name": null, "avatar": null}}})).unwrap();
        assert_eq!((b.name.as_str(), b.picture.as_str()), ("nelly", "https://cdn.discordapp.com/embed/avatars/2.png"));
        assert_eq!(account(&json!({"evt": "READY"})), None);
    }

    #[test]
    fn names_fit() {
        assert_eq!(fit(" a ").as_deref(), Some("a "));
        assert_eq!(fit(&"x".repeat(200)).unwrap().chars().count(), 128);
        assert_eq!(fit("  "), None);
    }
}
