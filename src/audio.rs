// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Plays songs through WASAPI. One thread decodes a little ahead; another hands the sound to Windows and knows
//! exactly which moment of the song is coming out of the speakers.

use crate::decode::Decoder;
use crate::dsp::{Chain, Fx, Stretch};
use crate::yt::Source;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, Result as WinResult, w};

#[derive(Debug, Clone)]
pub enum Event {
    /// The song with this number played to its end.
    Ended(u64),
    Failed(u64, String),
    /// The speakers or headphones are gone, and the song waits.
    Unplugged,
    Back,
    NoOutput,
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
    /// What's queued at Windows is from the old spot.
    flush: bool,
    closed: Arc<AtomicBool>,
    lufs: Option<f64>,
    fx: Fx,
    volume: f32,
    device: Option<String>,
    reopen: bool,
    pause_on_unplug: bool,
    play_on_replug: bool,
    /// Paused because this output went away.
    gone: Option<String>,
    // What's heard: this moment of the song, at this time.
    heard: f64,
    heard_at: Option<Instant>,
    limit: f64,
    // The last moments, for the visualizer.
    tap: Vec<f32>,
    written: u64,
    audible: u64,
}

const TAP: usize = 1 << 15;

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
        let deck = Deck { volume: 0.8, tap: vec![0.0; TAP], pause_on_unplug: true, ..Default::default() };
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
            d.number += 1;
            d.ring.clear();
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

    pub fn set_pause_on_unplug(&self, on: bool) {
        self.with(|d| d.pause_on_unplug = on);
    }

    /// Which speakers to play on; None follows Windows.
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
            if !d.playing || end < 2048 || d.written - end > (TAP - 2048) as u64 {
                return None;
            }
            Some(((end - 2048..end).map(|i| d.tap[i as usize & (TAP - 1)]).collect(), d.rate as f64))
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

/// Keeps about half a second of the song ready.
fn ahead(deck: &Shared, tell: &(dyn Fn(Event) + Send + Sync), mut decoder: Decoder, number: u64) {
    let mut block = vec![0f32; 4096];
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

struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    volume: IAudioStreamVolume,
    event: HANDLE,
    frames: u32,
    rate: u32,
    id: String,
    delay: f64,
    running: bool,
    set_volume: f32,
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = windows::Win32::Foundation::CloseHandle(self.event);
        }
    }
}

fn devices() -> WinResult<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(d: &IMMDevice) -> String {
    unsafe {
        d.GetId().map_or(String::new(), |p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        })
    }
}

/// The speakers and headphones there are: (id, name).
pub fn outputs() -> Vec<(String, String)> {
    let list = || -> WinResult<Vec<(String, String)>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for i in 0..all.GetCount()? {
                let d = all.Item(i)?;
                let name = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
                out.push((id_of(&d), name));
            }
            Ok(out)
        }
    };
    list().unwrap_or_default()
}

fn open(device: Option<&str>, rate: u32) -> WinResult<Output> {
    unsafe {
        let all = devices()?;
        let picked = device.and_then(|id| all.GetDevice(&HSTRING::from(id)).ok()).filter(|d| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
        let device = match picked {
            Some(d) => d,
            None => all.GetDefaultAudioEndpoint(eRender, eMultimedia)?,
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
                nChannels: 2,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 22,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
            dwChannelMask: 3,
            SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        };
        // Windows converts to what the speakers want, in good quality.
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format.Format, None)?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        Ok(Output {
            frames: client.GetBufferSize()?,
            render: client.GetService()?,
            volume: client.GetService()?,
            delay: client.GetStreamLatency().unwrap_or(0) as f64 / 1e7,
            id: id_of(&device),
            client,
            event,
            rate,
            running: false,
            set_volume: -1.0,
        })
    }
}

fn default_id() -> Option<String> {
    unsafe { devices().ok()?.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().map(|d| id_of(&d)) }
}

/// Hands the sound to Windows.
fn speakers(deck: &Shared, tell: &(dyn Fn(Event) + Send + Sync)) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut task = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task);
    }
    let mut out: Option<Output> = None;
    let (mut stretch, mut chain) = (Stretch::new(44100), Chain::new(44100));
    let mut song = 0;
    let mut checked = Instant::now();
    loop {
        // Asleep while there's nothing to play.
        {
            let mut d = deck.0.lock().unwrap();
            while !(d.playing && d.loaded) {
                if let Some(o) = &mut out {
                    if o.running {
                        unsafe { let _ = o.client.Stop(); }
                        o.running = false;
                    }
                    if d.flush {
                        unsafe { let _ = o.client.Reset(); }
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
                match open(device.as_deref(), rate) {
                    Ok(o) => out = Some(o),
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
            crate::store::log(&format!("audio: the output went away: {e}"));
            let went = o.id.clone();
            out = None;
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
        // Windows' own choice of speakers may have changed.
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let mut d = deck.0.lock().unwrap();
            if d.device.is_none() && default_id().is_some_and(|id| id != o.id) {
                d.reopen = true;
            }
        }
    }
}

fn feed(deck: &Shared, o: &mut Output, stretch: &mut Stretch, chain: &mut Chain, tell: &(dyn Fn(Event) + Send + Sync)) -> WinResult<()> {
    unsafe {
        let mut d = deck.0.lock().unwrap();
        if d.flush {
            let _ = o.client.Stop();
            let _ = o.client.Reset();
            o.running = false;
            stretch.reset();
            d.flush = false;
            d.heard_at = None;
        }
        if d.volume != o.set_volume {
            o.volume.SetAllVolumes(&[d.volume, d.volume])?;
            o.set_volume = d.volume;
        }
        let waiting = o.client.GetCurrentPadding()?;
        let room = (o.frames - waiting) as usize;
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
                chain.run(&mut block[..n], &fx, d.lufs);
                for f in block[..n].chunks_exact(2) {
                    let at = d.written as usize & (TAP - 1);
                    d.tap[at] = (f[0] + f[1]) * 0.5;
                    d.written += 1;
                }
                let to = o.render.GetBuffer(made as u32)?;
                std::ptr::copy_nonoverlapping(block.as_ptr(), to as *mut f32, n);
                o.render.ReleaseBuffer(made as u32, 0)?;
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
        let number = d.number;
        if d.eof && d.ring.is_empty() && made == 0 && waiting == 0 {
            (d.heard, d.heard_at, d.playing, d.loaded) = (d.seconds, None, false, false);
            drop(d);
            tell(Event::Ended(number));
            return Ok(());
        }
        drop(d);
        if !o.running {
            o.client.Start()?;
            o.running = true;
        }
        WaitForSingleObject(o.event, 60);
        Ok(())
    }
}
