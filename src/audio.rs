// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Plays songs. One thread decodes a little ahead; another hands the sound to the system (speakers.rs) and knows exactly
//! which moment of the song is coming out of the speakers.

use crate::decode::Decoder;
use crate::dsp::{Chain, Fx, Stretch};
use crate::speakers::{self as system, Output};
pub use crate::speakers::outputs;
use crate::yt::Source;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum Event {
    /// The song with this number played to its end.
    Ended(u64),
    Failed(u64, String),
    /// The song with this number has come to the moment that was asked for (`Player::set_near`).
    Near(u64),
    /// What it plays on now.
    Output(String),
    /// The speakers or headphones are gone, and the song waits.
    Unplugged,
    Back,
    NoOutput,
}

/// A song's number: no two songs have the same one, no matter which player plays them.
static NUMBER: AtomicU64 = AtomicU64::new(1);

/// The song gets louder or quieter, bit by bit: one song goes over into the next that way.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fade {
    up: bool,
    secs: f64,
    /// How much of it is done, in samples.
    done: u64,
}

impl Fade {
    /// Both together stay as loud as one song: what one loses in strength is what the other one gains.
    fn run(&mut self, block: &mut [f32], rate: u32) {
        let long = (self.secs * rate as f64).max(1.0);
        for f in block.chunks_exact_mut(2) {
            let t = (self.done as f64 / long).min(1.0) * std::f64::consts::FRAC_PI_2;
            let v = if self.up { t.sin() } else { t.cos() } as f32;
            f[0] *= v;
            f[1] *= v;
            self.done += 1;
        }
    }

    fn over(&self, rate: u32) -> bool {
        self.done as f64 >= self.secs * rate as f64
    }
}

#[derive(Default)]
struct Deck {
    /// Goes up with every song, so a thread of an old one knows to stop.
    number: u64,
    ring: VecDeque<f32>,
    rate: u32,
    seconds: f64,
    /// Where in the song the front of the ring is.
    front: f64,
    seek: Option<f64>,
    eof: bool,
    playing: bool,
    loaded: bool,
    /// What's queued at the system is from the old spot.
    flush: bool,
    closed: Arc<AtomicBool>,
    lufs: Option<f64>,
    fx: Fx,
    volume: f32,
    device: Option<String>,
    reopen: bool,
    pause_on_unplug: bool,
    play_on_replug: bool,
    /// Nobody sees anything of it: the sound is handed over in larger pieces, so the processor can sleep in between.
    calm: bool,
    /// Paused because this output went away.
    gone: Option<String>,
    fade: Option<Fade>,
    /// When this moment of the song is heard it's said, once.
    near: Option<f64>,
    said: bool,
    // What's heard: this moment of the song, at this time.
    heard: f64,
    heard_at: Option<Instant>,
    limit: f64,
    /// The last moments, for the visualizer: as many as may wait at the system, and what's looked at. (A power of two.)
    tap: Vec<f32>,
    written: u64,
    audible: u64,
}

/// How many samples the visualizer looks at.
const LOOK: usize = 2048;

pub struct Player {
    deck: Arc<(Mutex<Deck>, Condvar)>,
    tell: Arc<dyn Fn(Event) + Send + Sync>,
}

/// For nerds.
pub struct Numbers {
    pub rate: u32,
    pub lufs: Option<f64>,
    /// Seconds already decoded.
    pub ahead: f64,
}

impl Player {
    pub fn new(tell: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let deck = Deck { volume: 0.8, pause_on_unplug: true, ..Default::default() };
        let me = Player { deck: Arc::new((Mutex::new(deck), Condvar::new())), tell: Arc::new(tell) };
        let (deck, tell) = (me.deck.clone(), me.tell.clone());
        let _ = std::thread::Builder::new().name("speakers".into()).spawn(move || speakers(&deck, &*tell));
        me
    }

    fn with<T>(&self, f: impl FnOnce(&mut Deck) -> T) -> T {
        let t = f(&mut self.deck.0.lock().unwrap());
        self.deck.1.notify_all();
        t
    }

    /// Silence, and the song is let go of. Returns the next song's number.
    pub fn stop(&self) -> u64 {
        self.with(|d| {
            d.closed.store(true, Ordering::Relaxed);
            d.closed = Arc::default();
            d.number = NUMBER.fetch_add(1, Ordering::Relaxed);
            d.ring.clear();
            (d.fade, d.near, d.said) = (None, None, false);
            (d.seek, d.eof, d.playing, d.loaded, d.flush) = (None, false, false, false, true);
            (d.heard, d.heard_at, d.front, d.limit, d.seconds) = (0.0, None, 0.0, 0.0, 0.0);
            d.number
        })
    }

    /// Opens a song (blocks for as long as its start takes to arrive) and plays it, unless another one was asked
    /// for in the meantime. Returns its length.
    pub fn play(&self, number: u64, source: &Source, from: f64, lufs: Option<f64>, paused: bool) -> Result<f64, String> {
        let closed = self.with(|d| d.closed.clone());
        let mut decoder = Decoder::open(source, closed)?;
        if from > 0.5 {
            decoder.seek(from)?;
        }
        let seconds = decoder.seconds;
        let fresh = self.with(|d| {
            if d.number != number {
                return false;
            }
            (d.rate, d.seconds, d.lufs) = (decoder.rate, seconds, lufs);
            (d.front, d.heard, d.heard_at, d.limit) = (decoder.at, decoder.at, None, decoder.at);
            (d.loaded, d.playing) = (true, !paused);
            // (As much as `ahead` puts in there, and no more: it would double each time otherwise.)
            let most = decoder.rate as usize + BLOCK;
            if d.ring.capacity() < most {
                d.ring = VecDeque::with_capacity(most);
            }
            true
        });
        if fresh {
            let (deck, tell) = (self.deck.clone(), self.tell.clone());
            let _ = std::thread::Builder::new().name("decoder".into()).spawn(move || ahead(&deck, &*tell, decoder, number));
        }
        Ok(seconds)
    }

    pub fn loaded(&self) -> bool {
        self.with(|d| d.loaded)
    }

    pub fn playing(&self) -> bool {
        self.with(|d| d.playing)
    }

    pub fn set_playing(&self, on: bool) {
        self.with(|d| {
            d.gone = None;
            if d.loaded && d.playing != on {
                d.heard = now_heard(d);
                d.heard_at = None;
                d.playing = on;
            }
        });
    }

    /// The next song starts out silent and is all there after this many seconds. (None: it's there at once.)
    pub fn fade_in(&self, secs: Option<f64>) {
        self.with(|d| d.fade = secs.map(|secs| Fade { up: true, secs, done: 0 }));
    }

    /// From now on it gets quieter, and then it's over, without a word.
    pub fn fade_out(&self, secs: f64) {
        self.with(|d| {
            if d.playing && d.loaded {
                (d.fade, d.near) = (Some(Fade { up: false, secs, done: 0 }), None);
            }
        });
    }

    /// `Event::Near` comes when this moment of the song is heard.
    pub fn set_near(&self, at: Option<f64>) {
        self.with(|d| {
            if d.near != at {
                (d.near, d.said) = (at, false);
            }
        });
    }

    pub fn seek(&self, to: f64) {
        self.with(|d| {
            if d.loaded {
                let to = to.clamp(0.0, (d.seconds - 0.05).max(0.0));
                d.seek = Some(to);
                (d.heard, d.heard_at, d.limit) = (to, None, to);
            }
        });
    }

    /// The moment of the song that's heard right now; moves on smoothly between measurements.
    pub fn position(&self) -> f64 {
        self.with(|d| now_heard(d))
    }

    pub fn set_volume(&self, v: f64) {
        self.with(|d| d.volume = (v * v).clamp(0.0, 1.0) as f32);
    }

    pub fn set_fx(&self, fx: Fx) {
        self.with(|d| d.fx = fx);
    }

    pub fn numbers(&self) -> Numbers {
        let d = self.deck.0.lock().unwrap();
        Numbers { rate: d.rate, lufs: d.lufs, ahead: d.ring.len() as f64 / 2.0 / d.rate.max(1) as f64 }
    }

    pub fn set_play_on_replug(&self, on: bool) {
        self.with(|d| d.play_on_replug = on);
    }

    pub fn set_calm(&self, on: bool) {
        self.with(|d| d.calm = on);
    }

    pub fn set_pause_on_unplug(&self, on: bool) {
        self.with(|d| d.pause_on_unplug = on);
    }

    /// Which speakers to play on; None follows the system.
    pub fn set_device(&self, id: Option<String>) {
        self.with(|d| {
            if d.device != id {
                d.device = id;
                d.reopen = true;
            }
        });
    }

    /// The last 2048 samples heard, and their rate. None while nothing plays.
    pub fn heard(&self) -> Option<(Vec<f32>, f64)> {
        self.with(|d| {
            let end = d.audible.min(d.written);
            if !d.playing || end < LOOK as u64 || d.written - end + LOOK as u64 > d.tap.len() as u64 {
                return None;
            }
            Some(((end - LOOK as u64..end).map(|i| d.tap[i as usize & (d.tap.len() - 1)]).collect(), d.rate as f64))
        })
    }
}

fn now_heard(d: &Deck) -> f64 {
    match d.heard_at {
        Some(at) if d.playing => (d.heard + at.elapsed().as_secs_f64() * d.fx.speed).min(d.limit.max(d.heard)),
        _ => d.heard,
    }
}

type Shared = (Mutex<Deck>, Condvar);

/// How much is decoded at once.
const BLOCK: usize = 4096;

/// Keeps about half a second of the song ready.
fn ahead(deck: &Shared, tell: &(dyn Fn(Event) + Send + Sync), mut decoder: Decoder, number: u64) {
    let mut block = vec![0f32; BLOCK];
    loop {
        let seek = {
            let mut d = deck.0.lock().unwrap();
            loop {
                if d.number != number {
                    return;
                }
                if let Some(to) = d.seek.take() {
                    d.ring.clear();
                    d.eof = false;
                    break Some(to);
                }
                if !d.eof && d.ring.len() < d.rate as usize {
                    break None;
                }
                d = deck.1.wait_timeout(d, Duration::from_millis(250)).unwrap().0;
            }
        };
        if let Some(to) = seek {
            let result = decoder.seek(to);
            let mut d = deck.0.lock().unwrap();
            if d.number != number {
                return;
            }
            if let Err(e) = result {
                drop(d);
                return tell(Event::Failed(number, e));
            }
            d.ring.clear();
            (d.front, d.flush) = (decoder.at, true);
            continue;
        }
        let result = decoder.read(&mut block);
        let mut d = deck.0.lock().unwrap();
        if d.number != number {
            return;
        }
        match result {
            Ok(n) if d.seek.is_none() => {
                d.ring.extend(&block[..n]);
                d.eof = n < block.len();
            }
            Ok(_) => {}
            Err(e) => {
                drop(d);
                return tell(Event::Failed(number, e));
            }
        }
    }
}

/// Hands the sound to the system.
fn speakers(deck: &Shared, tell: &(dyn Fn(Event) + Send + Sync)) {
    system::ready_thread();
    let mut out: Option<Output> = None;
    let (mut stretch, mut chain) = (Stretch::new(44100), Chain::new(44100));
    let mut song = 0;
    let mut checked = Instant::now();
    let mut told = String::new();
    let (mut fails, mut failed) = (0u32, Instant::now());
    loop {
        // Asleep while there's nothing to play.
        {
            let mut d = deck.0.lock().unwrap();
            while !(d.playing && d.loaded) {
                if let Some(o) = &mut out {
                    if o.running {
                        o.stop();
                        o.running = false;
                    }
                    if d.flush {
                        o.reset();
                        stretch.reset();
                        d.flush = false;
                    }
                }
                // Paused because the headphones went: looks now and then whether they're back.
                let wait = if d.play_on_replug && d.gone.is_some() { 2 } else { 20 };
                let (next, waited) = deck.1.wait_timeout(d, Duration::from_secs(wait)).unwrap();
                d = next;
                if waited.timed_out() && d.play_on_replug && !d.playing && d.gone.is_some() {
                    let want = d.gone.clone();
                    drop(d);
                    let back = outputs().into_iter().any(|o| Some(&o.0) == want.as_ref());
                    d = deck.0.lock().unwrap();
                    if back && d.gone == want && !d.playing && d.loaded {
                        (d.gone, d.playing, d.reopen) = (None, true, true);
                        tell(Event::Back);
                    }
                }
                if waited.timed_out() && !d.playing {
                    out = None; // paused for a while: the speakers may rest
                }
            }
            let gone = out.as_ref().is_none_or(|o| o.rate != d.rate) || d.reopen;
            if song != d.number || gone {
                song = d.number;
                stretch = Stretch::new(d.rate);
                chain = Chain::new(d.rate);
                d.written = 0;
            }
            if gone {
                d.reopen = false;
                let (device, rate) = (d.device.clone(), d.rate);
                drop(d);
                out = None;
                match Output::open(device.as_deref(), rate) {
                    Ok(o) => {
                        let mut d = deck.0.lock().unwrap();
                        d.tap = vec![0.0; (o.room(0) + 2 * LOOK).next_power_of_two()];
                        d.written = 0;
                        drop(d);
                        if o.id != told {
                            told = o.id.clone();
                            tell(Event::Output(told.clone()));
                        }
                        out = Some(o);
                    }
                    Err(e) => {
                        crate::store::log(&format!("audio: no output: {e}"));
                        let mut d = deck.0.lock().unwrap();
                        (d.playing, d.heard_at) = (false, None);
                        drop(d);
                        tell(Event::NoOutput);
                        continue;
                    }
                }
            }
        }
        let o = out.as_mut().unwrap();
        if let Err(e) = feed(deck, o, &mut stretch, &mut chain, tell) {
            // (Speakers that open and fail right away are tried a few times, slower and slower, and then it's said.)
            fails = if failed.elapsed() < Duration::from_secs(5) { fails + 1 } else { 1 };
            failed = Instant::now();
            if fails == 1 {
                crate::store::log(&format!("audio: the output went away: {e}"));
            }
            let went = o.id.clone();
            out = None;
            if fails > 6 {
                crate::store::log(&format!("audio: gave up on this output after {fails} tries: {e}"));
                fails = 0;
                let mut d = deck.0.lock().unwrap();
                let at = now_heard(&d);
                if d.seek.is_none() && !d.eof {
                    d.seek = Some(at);
                }
                (d.heard, d.heard_at, d.playing) = (at, None, false);
                drop(d);
                deck.1.notify_all();
                tell(Event::NoOutput);
                continue;
            }
            if fails > 1 {
                std::thread::sleep(Duration::from_millis(100 << fails));
            }
            let mut d = deck.0.lock().unwrap();
            // What was queued there was never heard.
            let at = now_heard(&d);
            if d.seek.is_none() && !d.eof {
                d.seek = Some(at);
            }
            if d.pause_on_unplug {
                (d.heard, d.heard_at, d.playing) = (at, None, false);
                d.gone = Some(went);
                drop(d);
                deck.1.notify_all();
                tell(Event::Unplugged);
            }
            continue;
        }
        // The system's own choice of speakers may have changed.
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let mut d = deck.0.lock().unwrap();
            if d.device.is_none() && system::default_id().is_some_and(|id| id != o.id) {
                d.reopen = true;
            }
        }
    }
}

fn feed(deck: &Shared, o: &mut Output, stretch: &mut Stretch, chain: &mut Chain, tell: &(dyn Fn(Event) + Send + Sync)) -> Result<(), String> {
    let mut d = deck.0.lock().unwrap();
    if d.flush {
        o.stop();
        o.reset();
        o.peaks.clear();
        o.running = false;
        stretch.reset();
        d.flush = false;
        d.heard_at = None;
    }
    let waiting = o.waiting()?;
    // What waits was made for the volume from back then: with a boost it may be louder than full scale, and the system turns it
    // down. Turned up quickly, it's let up only as far as that allows, for the fraction of a second until it's played.
    let heard = d.written.saturating_sub(waiting as u64);
    while o.peaks.front().is_some_and(|p| p.0 <= heard) {
        o.peaks.pop_front();
    }
    let volume = d.volume.min(o.peaks.iter().map(|p| 1.0 / p.1).fold(1.0, f32::min).max(o.set_volume.min(d.volume)));
    if volume != o.set_volume {
        o.volume(volume)?;
        o.set_volume = volume;
    }
    let room = o.room(waiting);
    let mut made = 0;
    if room > 0 && d.seek.is_none() {
        let mut block = vec![0f32; room * 2];
        let fx = d.fx.clone();
        let deck_ref = &mut *d;
        let mut taken = 0;
        let n = stretch.read(&mut block, &fx, &mut |to| {
            let n = to.len().min(deck_ref.ring.len()) & !1;
            for (t, s) in to.iter_mut().zip(deck_ref.ring.drain(..n)) {
                *t = s;
            }
            taken += n / 2;
            n
        });
        made = n / 2;
        d.front += taken as f64 / o.rate as f64;
        if made > 0 {
            chain.run(&mut block[..n], &fx, d.lufs, d.volume);
            if let Some(f) = &mut d.fade {
                f.run(&mut block[..n], o.rate);
            }
            for f in block[..n].chunks_exact(2) {
                let at = d.written as usize & (d.tap.len() - 1);
                d.tap[at] = (f[0] + f[1]) * 0.5;
                d.written += 1;
            }
            let peak = block[..n].iter().fold(0f32, |m, x| m.max(x.abs()));
            if peak > 1.0 {
                o.peaks.push_back((d.written, peak));
            }
            o.write(&block[..n])?;
        }
        deck.1.notify_all(); // there's room to decode more
    }
    // Which moment is heard: what was handed over, less what's still waiting.
    let queued = waiting + made as u32;
    d.audible = d.written.saturating_sub(queued as u64);
    if d.seek.is_none() && queued > 0 {
        d.limit = d.front - stretch.held(&d.fx) / o.rate as f64;
        let raw = (d.limit - (queued as f64 / o.rate as f64 + o.delay) * d.fx.speed).max(0.0);
        let guess = now_heard(&d);
        // Follow the measurement closely, smoothing out its small steps.
        d.heard = if d.heard_at.is_none() || (raw - guess).abs() > 0.25 { raw.max(if d.heard_at.is_none() { d.heard.min(d.limit) } else { 0.0 }) } else { guess + (raw - guess) * 0.08 };
        d.heard_at = Some(Instant::now());
    }
    let (number, calm) = (d.number, d.calm);
    // All the way up it's a song like any other. All the way down it's over, as soon as the last of it was heard.
    if d.fade.is_some_and(|f| f.up && f.over(o.rate)) {
        d.fade = None;
    }
    if d.fade.is_some_and(|f| !f.up && f.done as f64 >= (f.secs + 0.3) * o.rate as f64) {
        d.closed.store(true, Ordering::Relaxed);
        d.closed = Arc::default();
        d.number = NUMBER.fetch_add(1, Ordering::Relaxed);
        d.ring = VecDeque::new();
        (d.fade, d.playing, d.loaded, d.flush, d.heard_at) = (None, false, false, true, None);
        return Ok(());
    }
    let here = d.near.is_some_and(|n| d.heard >= n);
    if here != d.said {
        d.said = here;
        if here {
            drop(d);
            tell(Event::Near(number));
            d = deck.0.lock().unwrap();
        }
    }
    if d.eof && d.ring.is_empty() && made == 0 && waiting == 0 {
        (d.heard, d.heard_at, d.playing, d.loaded) = (d.seconds, None, false, false);
        drop(d);
        tell(Event::Ended(number));
        return Ok(());
    }
    drop(d);
    if !o.running {
        o.start()?;
        o.running = true;
    }
    // Half of what fits is plenty to fill it up again in time. (Whatever is changed meanwhile wakes it.)
    let long = queued as f64 / o.rate as f64;
    if calm && long > 0.15 {
        let d = deck.0.lock().unwrap();
        if d.calm && !d.flush && d.playing {
            drop(deck.1.wait_timeout(d, Duration::from_secs_f64(long - 0.10)).unwrap());
        }
        return Ok(());
    }
    o.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// A tone as a file.
    fn tone(name: &str, hz: f32, secs: u32) -> Source {
        let rate = 44100u32;
        let sound: Vec<u8> = (0..rate * secs).flat_map(|n| {
            let v = ((n as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 12000.0) as i16;
            [v.to_le_bytes(), v.to_le_bytes()].concat()
        }).collect();
        let mut f = b"RIFF".to_vec();
        f.extend((36 + sound.len() as u32).to_le_bytes());
        f.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        f.extend(rate.to_le_bytes());
        f.extend((rate * 4).to_le_bytes());
        f.extend(b"\x04\0\x10\0data");
        f.extend((sound.len() as u32).to_le_bytes());
        f.extend(sound);
        let path = std::env::temp_dir().join(format!("yield-test-{}-{name}.wav", std::process::id()));
        std::fs::write(&path, f).unwrap();
        Source::File(path.to_string_lossy().into_owned())
    }

    fn strong(p: &Player) -> f32 {
        p.heard().map_or(0.0, |(s, _)| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt())
    }

    #[test]
    fn two_songs_together_are_as_loud_as_one() {
        let (mut up, mut down) = (Fade { up: true, secs: 1.0, done: 0 }, Fade { up: false, secs: 1.0, done: 0 });
        let (mut a, mut b) = (vec![1f32; 2400], vec![1f32; 2400]);
        up.run(&mut a, 1000);
        down.run(&mut b, 1000);
        assert!(a.iter().zip(&b).all(|(a, b)| (a * a + b * b - 1.0).abs() < 0.001));
        assert!(a[0] == 0.0 && b[0] == 1.0 && a[2399] > 0.9999 && b[2399] < 0.0001);
        assert!((a[1000] - a[1001]).abs() < 1e-6 && up.over(1000) && down.over(1000));
        assert!(!Fade { done: 999, ..up }.over(1000));
    }

    /// On the real speakers of this PC, without a sound. (Where there are none, there's nothing to test.)
    #[test]
    fn one_song_goes_over_into_the_next() {
        system::ready_thread();
        if system::default_id().is_none() {
            return;
        }
        let (say, hear) = channel();
        let player = |say: std::sync::mpsc::Sender<Event>| {
            let p = Player::new(move |e| drop(say.send(e)));
            p.set_volume(0.0);
            p
        };
        let (a, b) = (player(say.clone()), player(say));
        let (one, two) = (tone("one", 440.0, 5), tone("two", 660.0, 5));
        let first = a.stop();
        assert!((a.play(first, &one, 0.0, None, false).unwrap() - 5.0).abs() < 0.1);
        a.set_near(Some(1.0));
        let wait = |want: &dyn Fn(&Event) -> bool| {
            let since = Instant::now();
            while since.elapsed() < Duration::from_secs(5) {
                if hear.recv_timeout(Duration::from_millis(100)).is_ok_and(|e| want(&e)) {
                    return true;
                }
            }
            false
        };
        if !wait(&|e| matches!(e, Event::Output(_))) {
            return; // (speakers that don't open)
        }
        assert!(wait(&|e| matches!(e, Event::Near(n) if *n == first)));
        assert!((a.position() - 1.0).abs() < 0.3, "{}", a.position());
        let whole = strong(&a);
        let second = b.stop();
        assert_ne!(first, second);
        b.fade_in(Some(1.5));
        b.play(second, &two, 0.0, None, false).unwrap();
        a.fade_out(1.5);
        std::thread::sleep(Duration::from_millis(950));
        let (x, y) = (strong(&a), strong(&b));
        assert!(whole > 0.2 && x < whole * 0.95 && x > whole * 0.2 && y < whole * 0.95 && y > whole * 0.2, "{whole} {x} {y}");
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!a.loaded() && b.playing() && (strong(&b) - whole).abs() < whole * 0.05, "{} {whole}", strong(&b));
        // (The old one leaves without a word: nobody takes it for the end of the song that's on.)
        assert!(!hear.try_iter().any(|e| matches!(e, Event::Ended(_) | Event::Failed(..))));
        b.stop();
        for s in [one, two] {
            if let Source::File(f) = s { let _ = std::fs::remove_file(f); }
        }
    }
}
