// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

#![cfg_attr(windows, windows_subsystem = "windows")]

mod account;
mod ai;
mod app;
mod audio;
mod bar;
mod blend;
mod basics;
mod care;
mod carry;
mod check;
mod clip;
mod config;
mod covers;
mod decode;
mod discord;
mod downloads;
mod dsp;
mod equalizer;
mod explore;
mod far;
mod fly;
#[cfg(not(windows))]
#[path = "linux/fell.rs"]
mod fell;
mod fonts;
mod quick_fonts;
#[cfg(all(windows, not(feature = "skia")))]
mod gfx;
#[cfg(any(not(windows), feature = "skia"))]
#[path = "linux/gfx.rs"]
mod gfx;
#[cfg_attr(not(windows), path = "linux/h264.rs")]
mod h264;
mod glass;
mod habits;
mod hash;
#[cfg(windows)]
mod heap;
mod home;
mod icon_sets;
mod icons;
mod images;
mod keys;
mod lang;
mod ledger;
mod link;
mod links;
mod local;
mod logo;
mod look;
mod lookup;
mod lyric_view;
mod lyrics;
mod manners;
mod marks;
#[cfg_attr(not(windows), path = "linux/memory.rs")]
mod memory;
mod mini;
mod model;
mod month;
mod nearby;
mod net;
mod news;
mod offline;
#[cfg_attr(any(not(windows), feature = "skia"), path = "linux/opus.rs")]
mod opus;
mod outline;
mod overlays;
mod pages;
mod picture;
mod place;
mod places;
mod queue;
#[cfg(all(windows, not(feature = "skia")))]
mod redraw;
mod releases;
mod scene;
mod seal;
mod screens;
mod settings;
mod shape;
mod shots;
mod sidebar;
mod skeleton;
mod sound;
mod space;
#[cfg_attr(not(windows), path = "linux/speakers.rs")]
mod speakers;
mod store;
mod svg;
mod sync;
mod taste;
#[cfg(windows)]
mod tray;
mod turns;
mod ui;
mod update;
mod video;
mod waves;
mod welcome;
mod services;
mod artists;
mod presets;
mod proxy;
mod previews;
mod you;
#[cfg_attr(not(windows), path = "linux/win.rs")]
mod win;
mod yt;
mod ytm;

#[cfg(windows)]
#[global_allocator]
static HEAP: heap::Heap = heap::Heap::new();

/// YIELD_QUALITY=high or saver, for the probes.
fn quality() {
    match std::env::var("YIELD_QUALITY").as_deref() {
        Ok("high") => yt::YT.set_quality(yt::Quality::High),
        Ok("saver") => yt::YT.set_quality(yt::Quality::Saver),
        _ => {}
    }
}

/// `Yield.exe --probe "some song"`: finds, streams, decodes and seeks, without a sound or a window.
fn probe(query: &str) {
    use std::time::Instant;
    quality();
    let t0 = Instant::now();
    let songs = ytm::search_songs(query).expect("search");
    let song = songs.first().expect("a song").clone();
    println!("search {:?}: {} songs; first: {} - {} ({}) {}", t0.elapsed(), songs.len(), song.artist, song.title, song.album, song.duration_text());
    let t1 = Instant::now();
    let source = yt::YT.audio(&song).expect("audio");
    println!("playable after {:?}", t1.elapsed());
    let t2 = Instant::now();
    let mut d = decode::Decoder::open(&source, Default::default()).expect("open");
    println!("opened in {:?}: {} Hz, {:.2} s", t2.elapsed(), d.rate, d.seconds);
    let mut buf = vec![0f32; d.rate as usize * 2];
    let mut whole: Vec<f32> = Vec::new();
    let t3 = Instant::now();
    loop {
        let n = d.read(&mut buf).expect("decode");
        whole.extend_from_slice(&buf[..n]);
        if n < buf.len() {
            break;
        }
    }
    let peak = whole.iter().fold(0f32, |m, s| m.max(s.abs()));
    println!("decoded {:.2} s in {:?}, peak {peak:.2}", whole.len() as f64 / 2.0 / d.rate as f64, t3.elapsed());
    // The same song from the cache or a download has to know its length too.
    if let yt::Source::Memory(b) = &source {
        let file = store::LOCAL.join(format!("probe.{}", b.extension));
        let _ = std::fs::create_dir_all(&*store::LOCAL);
        b.wait().expect("all of it");
        b.copy_to(&mut std::fs::File::create(&file).expect("a file")).expect("a copy");
        let f = decode::Decoder::open(&yt::Source::File(file.to_string_lossy().into()), Default::default()).expect("open the file");
        println!("as a .{} file: {:.2} s {}", b.extension, f.seconds, if (f.seconds - d.seconds).abs() < 0.5 { "(the same: good)" } else { "WRONG LENGTH" });
    }
    // A seek has to land on the very samples a straight decode has there.
    for to in [100.0, 30.5, 61.234, 5.0] {
        let t = Instant::now();
        d.seek(to).expect("seek");
        let took = t.elapsed();
        let n = d.read(&mut buf[..8192]).expect("read");
        let want = (to * d.rate as f64).round() as i64 * 2;
        let off = |shift: i64| -> f64 {
            (2048..n).map(|i| (buf[i] - whole.get((want + i as i64 + shift * 2) as usize).copied().unwrap_or(0.0)).abs() as f64).sum::<f64>()
        };
        let best = (-3000..=3000).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap();
        println!("seek to {to}: {took:?}, off by {best} samples (difference {:.5})", off(best) / n as f64);
    }
}

/// `Yield.exe --probe-play "some song"`: plays it for real, at volume 0, and checks the clock.
fn probe_play(query: &str) {
    use std::time::{Duration, Instant};
    quality();
    let song = ytm::search_songs(query).expect("search")[0].clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let player = audio::Player::new(move |e| { let _ = tx.send(e); });
    player.set_volume(0.0);
    let source = yt::YT.audio(&song).expect("audio");
    let number = player.stop();
    let seconds = player.play(number, &source, 0.0, None, false).expect("play");
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    wait(1000);
    let check = |what: &str, speed: f64| {
        let (a, t) = (player.position(), Instant::now());
        let (mut last, mut back, mut jump) = (a, 0f64, 0f64);
        while t.elapsed() < Duration::from_secs(2) {
            wait(8);
            let p = player.position();
            back = back.max(last - p);
            jump = jump.max(p - last);
            last = p;
        }
        println!("{what}: at {a:.2}, ran {:.3}x real time (wanted {speed}); steps back {:.1} ms, biggest step {:.1} ms", (last - a) / t.elapsed().as_secs_f64(), back * 1000.0, jump * 1000.0);
    };
    check("playing", 1.0);
    player.set_playing(false);
    wait(300);
    let p = player.position();
    wait(500);
    println!("paused: moved {:.4} s", player.position() - p);
    player.set_playing(true);
    wait(400);
    check("resumed", 1.0);
    player.seek(100.0);
    println!("seek: says {:.2}", player.position());
    wait(400);
    check("after the seek", 1.0);
    player.set_fx(dsp::Fx { speed: 1.5, ..Default::default() });
    wait(600);
    check("at 1.5x", 1.5);
    println!("heard something: {:?}", player.heard().map(|h| h.0.iter().fold(0f32, |m, s| m.max(s.abs()))));
    player.set_fx(Default::default());
    player.seek(seconds - 1.5);
    let t = Instant::now();
    println!("end: {:?} after {:?}", rx.recv_timeout(Duration::from_secs(6)), t.elapsed());
    println!("outputs: {}", audio::outputs().len());
}

fn main() {
    place::finish();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Started by an update, by the copy that's still saving and quitting.
    if args.first().is_some_and(|a| a == "--updated") {
        if let Some(n) = args.get(1) {
            update::wait_for(n);
        }
        args.drain(..2.min(args.len()));
    } else if args.first().is_none_or(|a| a == "--tray") && !win::is_running() {
        // An update that's ready but didn't go in when Yield last closed goes in now.
        match update::put_in() {
            Ok(Some(exe)) => return update::start(&exe, &args.iter().map(String::as_str).collect::<Vec<_>>()),
            Ok(None) => {}
            Err(e) => store::log(&format!("update: couldn't put it in: {e}")),
        }
    }
    let song = || args.get(1).map_or("daft punk one more time", |s| s);
    match args.first().map(String::as_str) {
        Some("--probe") => probe(song()),
        Some("--probe-play") => probe_play(song()),
        #[cfg(windows)]
        Some("--covered") => win::say_covered(),
        // --video "Artist - Title" [folder]: the video that belongs to it, and pictures of it.
        Some("--video") => video::probe(song(), args.get(2).map(String::as_str)),
        // --shot picture.png 1440x900 1 home library ...: a screen as a picture, without a window.
        Some("--shot") => {
            let (w, h) = args.get(2).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1440, 900));
            let scale = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.0);
            shots::shot(&args[1], w, h, scale, &args[4.min(args.len())..]);
        }
        Some("--shot-mini") => {
            let (w, h) = args.get(2).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((320, 320));
            shots::shot_mini(&args[1], w, h, &args[3.min(args.len())..]);
        }
        Some("--tray") => win::run(true),
        _ => win::run(false),
    }
}
