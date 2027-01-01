// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The speakers on Linux, through PulseAudio's own library. PipeWire speaks the same language, so this is for both. The
//! library is looked for when it's needed: without it Yield still opens, only without a sound.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Ptr = *mut c_void;

#[repr(C)]
struct Spec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct Room {
    most: u32,
    target: u32,
    before: u32,
    ask: u32,
    fragment: u32,
}

/// The start of what's told about an output; the rest isn't needed.
#[repr(C)]
struct SinkInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
}

#[repr(C)]
struct ServerInfo {
    user: *const c_char,
    host: *const c_char,
    version: *const c_char,
    name: *const c_char,
    spec: Spec,
    default_sink: *const c_char,
}

type Said = extern "C" fn(Ptr, Ptr);
type SaidSize = extern "C" fn(Ptr, usize, Ptr);

macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $back:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Lib {
            _keep: libloading::Library,
            $($name: unsafe extern "C" fn($($arg),*) $(-> $back)?,)*
        }

        impl Lib {
            fn open() -> Result<Lib, String> {
                unsafe {
                    let l = libloading::Library::new("libpulse.so.0").map_err(|e| format!("PulseAudio's library isn't there: {e}"))?;
                    Ok(Lib { $($name: *l.get(concat!("pa_", stringify!($name), "\0").as_bytes()).map_err(|e| e.to_string())?,)* _keep: l })
                }
            }
        }
    };
}

library! {
    threaded_mainloop_new: fn() -> Ptr;
    threaded_mainloop_start: fn(Ptr) -> c_int;
    threaded_mainloop_stop: fn(Ptr);
    threaded_mainloop_free: fn(Ptr);
    threaded_mainloop_lock: fn(Ptr);
    threaded_mainloop_unlock: fn(Ptr);
    threaded_mainloop_get_api: fn(Ptr) -> Ptr;
    proplist_new: fn() -> Ptr;
    proplist_sets: fn(Ptr, *const c_char, *const c_char) -> c_int;
    proplist_free: fn(Ptr);
    context_new_with_proplist: fn(Ptr, *const c_char, Ptr) -> Ptr;
    context_connect: fn(Ptr, *const c_char, c_int, *const c_void) -> c_int;
    context_get_state: fn(Ptr) -> c_int;
    context_errno: fn(Ptr) -> c_int;
    context_disconnect: fn(Ptr);
    context_unref: fn(Ptr);
    context_get_server_info: fn(Ptr, extern "C" fn(Ptr, *const ServerInfo, Ptr), Ptr) -> Ptr;
    context_get_sink_info_list: fn(Ptr, extern "C" fn(Ptr, *const SinkInfo, c_int, Ptr), Ptr) -> Ptr;
    operation_get_state: fn(Ptr) -> c_int;
    operation_cancel: fn(Ptr);
    operation_unref: fn(Ptr);
    strerror: fn(c_int) -> *const c_char;
    stream_new_with_proplist: fn(Ptr, *const c_char, *const Spec, *const c_void, Ptr) -> Ptr;
    stream_connect_playback: fn(Ptr, *const c_char, *const Room, c_int, *const c_void, Ptr) -> c_int;
    stream_get_state: fn(Ptr) -> c_int;
    stream_set_write_callback: fn(Ptr, Option<SaidSize>, Ptr);
    stream_set_underflow_callback: fn(Ptr, Option<Said>, Ptr);
    stream_writable_size: fn(Ptr) -> usize;
    stream_write: fn(Ptr, *const c_void, usize, *const c_void, i64, c_int) -> c_int;
    stream_cork: fn(Ptr, c_int, *const c_void, Ptr) -> Ptr;
    stream_flush: fn(Ptr, *const c_void, Ptr) -> Ptr;
    stream_get_latency: fn(Ptr, *mut u64, *mut c_int) -> c_int;
    stream_disconnect: fn(Ptr) -> c_int;
    stream_unref: fn(Ptr);
}

const READY: c_int = 4;
const STREAM_READY: c_int = 2;

/// A connection to the sound server.
struct Pulse {
    lib: Lib,
    run: Ptr,
    context: Ptr,
}

unsafe impl Send for Pulse {}
unsafe impl Sync for Pulse {}

/// Everything asked of it, one thread at a time.
struct Turn<'a>(&'a Pulse);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.lib.threaded_mainloop_unlock)(self.0.run) };
    }
}

fn list(pairs: &[(&CStr, &CStr)], l: &Lib) -> Ptr {
    unsafe {
        let p = (l.proplist_new)();
        for (k, v) in pairs {
            (l.proplist_sets)(p, k.as_ptr(), v.as_ptr());
        }
        p
    }
}

impl Pulse {
    fn turn(&self) -> Turn<'_> {
        unsafe { (self.lib.threaded_mainloop_lock)(self.run) };
        Turn(self)
    }

    fn connect() -> Result<Pulse, String> {
        let lib = Lib::open()?;
        unsafe {
            let run = (lib.threaded_mainloop_new)();
            if run.is_null() {
                return Err("no PulseAudio".into());
            }
            let who = list(&[(c"application.name", c"Yield"), (c"application.id", c"io.github.yesd3v.Yield"), (c"application.icon_name", c"yield")], &lib);
            let context = (lib.context_new_with_proplist)((lib.threaded_mainloop_get_api)(run), c"Yield".as_ptr(), who);
            (lib.proplist_free)(who);
            let me = Pulse { lib, run, context };
            if context.is_null() || (me.lib.context_connect)(context, null(), 0, null()) < 0 || (me.lib.threaded_mainloop_start)(run) < 0 {
                return Err(me.why());
            }
            me.until(Duration::from_secs(5), || match (me.lib.context_get_state)(context) {
                READY => Some(Ok(())),
                n if n > READY => Some(Err(me.why())),
                _ => None,
            })?;
            Ok(me)
        }
    }

    fn why(&self) -> String {
        unsafe {
            let n = if self.context.is_null() { 0 } else { (self.lib.context_errno)(self.context) };
            CStr::from_ptr((self.lib.strerror)(n)).to_string_lossy().into_owned()
        }
    }

    fn alive(&self) -> bool {
        let _turn = self.turn();
        unsafe { (self.lib.context_get_state)(self.context) == READY }
    }

    /// Looks again and again until there's an answer.
    fn until<T>(&self, most: Duration, look: impl Fn() -> Option<Result<T, String>>) -> Result<T, String> {
        let since = Instant::now();
        loop {
            if let Some(found) = { let _turn = self.turn(); look() } {
                return found;
            }
            if since.elapsed() > most {
                return Err("the sound server doesn't answer".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits for something that was asked for.
    fn finish(&self, op: Ptr) -> bool {
        if op.is_null() {
            return false;
        }
        let done = self.until(Duration::from_secs(3), || unsafe { ((self.lib.operation_get_state)(op) != 0).then_some(Ok(())) }).is_ok();
        let _turn = self.turn();
        unsafe {
            if !done {
                (self.lib.operation_cancel)(op); // (or it would answer into something that's gone)
            }
            (self.lib.operation_unref)(op);
        }
        done
    }

    fn sinks(&self) -> Vec<(String, String)> {
        extern "C" fn one(_: Ptr, i: *const SinkInfo, end: c_int, to: Ptr) {
            if end == 0 && !i.is_null() {
                let (to, i) = unsafe { (&mut *(to as *mut Vec<(String, String)>), &*i) };
                to.push((text(i.name), text(i.description)));
            }
        }
        let mut all: Vec<(String, String)> = vec![];
        let op = { let _turn = self.turn(); unsafe { (self.lib.context_get_sink_info_list)(self.context, one, &mut all as *mut _ as Ptr) } };
        self.finish(op);
        all
    }

    fn default(&self) -> Option<String> {
        extern "C" fn one(_: Ptr, i: *const ServerInfo, to: Ptr) {
            if !i.is_null() {
                unsafe { *(to as *mut String) = text((*i).default_sink) };
            }
        }
        let mut name = String::new();
        let op = { let _turn = self.turn(); unsafe { (self.lib.context_get_server_info)(self.context, one, &mut name as *mut _ as Ptr) } };
        self.finish(op);
        Some(name).filter(|n| !n.is_empty())
    }
}

impl Drop for Pulse {
    fn drop(&mut self) {
        unsafe {
            (self.lib.threaded_mainloop_stop)(self.run);
            if !self.context.is_null() {
                (self.lib.context_disconnect)(self.context);
                (self.lib.context_unref)(self.context);
            }
            (self.lib.threaded_mainloop_free)(self.run);
        }
    }
}

fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

/// The connection, made when it's first needed and again when the server was restarted.
fn pulse() -> Result<Arc<Pulse>, String> {
    static NOW: Mutex<Option<Arc<Pulse>>> = Mutex::new(None);
    let mut now = NOW.lock().unwrap();
    if let Some(p) = now.as_ref().filter(|p| p.alive()) {
        return Ok(p.clone());
    }
    *now = None;
    let p = Arc::new(Pulse::connect()?);
    *now = Some(p.clone());
    Ok(p)
}

/// The speakers and headphones there are: (id, name).
pub fn outputs() -> Vec<(String, String)> {
    pulse().map(|p| p.sinks()).unwrap_or_default()
}

pub fn default_id() -> Option<String> {
    pulse().ok()?.default()
}

pub fn ready_thread() {}

/// What the server's own thread tells.
#[derive(Default)]
struct Heard {
    asks: Mutex<bool>,
    news: Condvar,
    /// Everything handed over has been played.
    empty: AtomicBool,
}

extern "C" fn asks(_: Ptr, _: usize, to: Ptr) {
    let h = unsafe { &*(to as *const Heard) };
    *h.asks.lock().unwrap() = true;
    h.news.notify_all();
}

extern "C" fn ran_out(_: Ptr, to: Ptr) {
    unsafe { &*(to as *const Heard) }.empty.store(true, Ordering::SeqCst);
    asks(null_mut(), 0, to);
}

pub struct Output {
    pulse: Arc<Pulse>,
    stream: Ptr,
    heard: Box<Heard>,
    pub rate: u32,
    pub id: String,
    /// Seconds from here to the ear, on top of what waits. (Here that's counted in.)
    pub delay: f64,
    pub running: bool,
    pub set_volume: f32,
    /// What waits and is louder than full scale: until which sample, and how loud.
    pub peaks: std::collections::VecDeque<(u64, f32)>,
    /// How loud the last sample was made, and how loud the next ones should be.
    gain: (f32, f32),
    /// Samples handed over since it was last emptied.
    given: u64,
    /// The way from the server to the ear, as last measured, and when everything had been played.
    tail: (f64, Option<Instant>),
    /// What waited when it was last known, for the moments when it isn't.
    known: (f64, Instant),
}

// (Every call takes its turn with the server's thread.)
unsafe impl Send for Output {}

impl Output {
    pub fn open(device: Option<&str>, rate: u32) -> Result<Output, String> {
        let p = pulse()?;
        let default = p.default().unwrap_or_default();
        // One that's gone by now: whatever the others use.
        let picked = device.filter(|d| p.sinks().iter().any(|s| s.0 == *d));
        let name = picked.and_then(|d| CString::new(d).ok());
        let heard = Box::new(Heard::default());
        let to = &*heard as *const Heard as Ptr;
        let bytes = |ms: u32| rate * ms / 1000 * 8;
        let stream = unsafe {
            let _turn = p.turn();
            let what = list(&[(c"media.role", c"music")], &p.lib);
            let s = (p.lib.stream_new_with_proplist)(p.context, c"Music".as_ptr(), &Spec { format: 5, rate, channels: 2 }, null(), what);
            (p.lib.proplist_free)(what);
            if s.is_null() {
                return Err(p.why());
            }
            (p.lib.stream_set_write_callback)(s, Some(asks), to);
            (p.lib.stream_set_underflow_callback)(s, Some(ran_out), to);
            let room = Room { most: u32::MAX, target: bytes(150), before: 8, ask: bytes(20), fragment: u32::MAX };
            // Quiet until it's started; when what's playing now is asked for, it's worked out in between; as little waits as said.
            let how = 0x1 | 0x2 | 0x8 | 0x2000;
            if (p.lib.stream_connect_playback)(s, name.as_ref().map_or(null(), |n| n.as_ptr()), &room, how, null(), null_mut()) < 0 {
                let why = p.why();
                (p.lib.stream_unref)(s);
                return Err(why);
            }
            s
        };
        // (From here on, dropping it closes it.)
        let o = Output {
            id: picked.map_or(default, str::to_string),
            pulse: p,
            stream,
            heard,
            rate,
            delay: 0.0,
            running: false,
            set_volume: -1.0,
            peaks: Default::default(),
            gain: (0.0, 0.0),
            given: 0,
            tail: (0.0, None),
            known: (0.0, Instant::now()),
        };
        o.pulse.until(Duration::from_secs(5), || match unsafe { (o.pulse.lib.stream_get_state)(o.stream) } {
            STREAM_READY => Some(Ok(())),
            n if n > STREAM_READY => Some(Err(o.pulse.why())),
            _ => None,
        })?;
        Ok(o)
    }

    fn there(&self) -> Result<(), String> {
        let l = &self.pulse.lib;
        if unsafe { (l.context_get_state)(self.pulse.context) != READY || (l.stream_get_state)(self.stream) != STREAM_READY } { Err(self.pulse.why()) } else { Ok(()) }
    }

    fn cork(&self, on: bool) {
        let _turn = self.pulse.turn();
        unsafe {
            let op = (self.pulse.lib.stream_cork)(self.stream, on as c_int, null(), null_mut());
            if !op.is_null() {
                (self.pulse.lib.operation_unref)(op);
            }
        }
    }

    pub fn stop(&mut self) {
        self.known = (self.known.0, Instant::now());
        self.cork(true);
    }

    /// Forgets what waits.
    pub fn reset(&mut self) {
        let _turn = self.pulse.turn();
        unsafe {
            let op = (self.pulse.lib.stream_flush)(self.stream, null(), null_mut());
            if !op.is_null() {
                (self.pulse.lib.operation_unref)(op);
            }
        }
        self.heard.empty.store(false, Ordering::SeqCst);
        (self.given, self.tail.1, self.known) = (0, None, (0.0, Instant::now()));
    }

    pub fn start(&mut self) -> Result<(), String> {
        {
            let _turn = self.pulse.turn();
            self.there()?;
        }
        self.known.1 = Instant::now();
        self.cork(false);
        Ok(())
    }

    /// Heard as soon as what waits has been played: a tenth of a second or so.
    pub fn volume(&mut self, v: f32) -> Result<(), String> {
        self.gain.1 = v;
        if self.given == 0 {
            self.gain.0 = v;
        }
        Ok(())
    }

    /// How many samples (of each side) were handed over and not heard yet.
    pub fn waiting(&mut self) -> Result<u32, String> {
        let _turn = self.pulse.turn();
        self.there()?;
        if self.given == 0 {
            return Ok(0);
        }
        let rate = self.rate as f64;
        if self.heard.empty.load(Ordering::SeqCst) {
            // The server has none of it left; the last bit is still on its way to the ear.
            let since = self.tail.1.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
            return Ok(((self.tail.0 - since).max(0.0) * rate) as u32);
        }
        let (mut us, mut minus) = (0u64, 0);
        let left = if unsafe { (self.pulse.lib.stream_get_latency)(self.stream, &mut us, &mut minus) } == 0 {
            let queued = 0.15 - unsafe { (self.pulse.lib.stream_writable_size)(self.stream) }.min(1 << 24) as f64 / 8.0 / rate;
            let all = if minus != 0 { 0.0 } else { us as f64 / 1e6 };
            self.tail.0 = (all - queued.max(0.0)).clamp(0.0, 0.5);
            all
        } else if self.running {
            self.known.0 - self.known.1.elapsed().as_secs_f64()
        } else {
            self.known.0
        };
        let left = left.clamp(0.0, self.given as f64 / rate);
        self.known = (left, Instant::now());
        // (Zero is for when it's over.)
        Ok(((left * rate) as u32).max(1))
    }

    /// How many more there's room for.
    pub fn room(&self, _waiting: u32) -> usize {
        let _turn = self.pulse.turn();
        let n = unsafe { (self.pulse.lib.stream_writable_size)(self.stream) };
        if n == usize::MAX { 0 } else { (n / 8).min(self.rate as usize / 4) }
    }

    pub fn write(&mut self, stereo: &[f32]) -> Result<(), String> {
        let mut block = stereo.to_vec();
        let step = 1.0 / (self.rate as f32 * 0.02);
        for f in block.chunks_exact_mut(2) {
            // (Turned smoothly: a jump would crackle.)
            self.gain.0 += (self.gain.1 - self.gain.0).clamp(-step, step);
            f[0] *= self.gain.0;
            f[1] *= self.gain.0;
        }
        let _turn = self.pulse.turn();
        self.there()?;
        self.heard.empty.store(false, Ordering::SeqCst);
        self.tail.1 = None;
        if unsafe { (self.pulse.lib.stream_write)(self.stream, block.as_ptr() as _, block.len() * 4, null(), 0, 0) } < 0 {
            return Err(self.pulse.why());
        }
        let n = stereo.len() as u64 / 2;
        self.given += n;
        self.known.0 += n as f64 / self.rate as f64;
        Ok(())
    }

    /// Until there's room again.
    pub fn wait(&self) {
        let asked = self.heard.asks.lock().unwrap();
        let (mut asked, _) = self.heard.news.wait_timeout_while(asked, Duration::from_millis(30), |a| !*a).unwrap();
        *asked = false;
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _turn = self.pulse.turn();
        unsafe {
            (self.pulse.lib.stream_set_write_callback)(self.stream, None, null_mut());
            (self.pulse.lib.stream_set_underflow_callback)(self.stream, None, null_mut());
            (self.pulse.lib.stream_disconnect)(self.stream);
            (self.pulse.lib.stream_unref)(self.stream);
        }
    }
}
