// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! If Yield falls over while it starts, it's nearly always inside of a graphics driver, and nobody would know: a program
//! that crashes only leaves "Segmentation fault". So for its first moments Yield keeps in mind what it's doing. When it
//! falls it says so, and starts again by itself without the graphics card: then the processor draws, which every system
//! can. It stays like that until there's another version of Yield, or somebody asks for the card (`YIELD_GRAPHICS=1`).

use crate::store;
use std::ffi::{CStr, CString, c_char, c_int};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

const FILE: &str = "fell.json";
const MARK: &str = "YIELD_FELL";
const SIGNALS: [c_int; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];

static STAGE: (AtomicPtr<u8>, AtomicUsize) = (AtomicPtr::new(std::ptr::null_mut()), AtomicUsize::new(0));
static SAFE: AtomicBool = AtomicBool::new(false);
static WATCHES: AtomicBool = AtomicBool::new(false);
/// What the next one is started with. All of it is made beforehand: while a program falls hardly anything is allowed.
static NEXT: [AtomicPtr<*const c_char>; 2] = [const { AtomicPtr::new(std::ptr::null_mut()) }; 2];
static NOTE: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
const ROOM: usize = 48;

/// What's being done now.
pub fn at(what: &'static str) {
    STAGE.0.store(what.as_ptr().cast_mut(), Ordering::SeqCst);
    STAGE.1.store(what.len(), Ordering::SeqCst);
    // (For tests: it falls here, unless it's being careful already.)
    if !safe() && std::env::var("YIELD_TRIP").is_ok_and(|t| t == what) {
        unsafe { std::ptr::null_mut::<u8>().write_volatile(1) };
    }
}

/// Without the graphics card.
pub fn safe() -> bool {
    SAFE.load(Ordering::Relaxed)
}

/// To be called before anything else that could go wrong.
pub fn watch() {
    let before = std::env::var(MARK).ok();
    // (Nobody that's started from here has to know.)
    unsafe { std::env::remove_var(MARK) };
    let asked = std::env::var("YIELD_GRAPHICS").ok();
    if let Some(b) = &before {
        store::log(&format!("graphics: fell over while starting ({}). Starting again without the graphics card", b.trim()));
        eprintln!("Yield crashed while starting ({}), so it starts again without the graphics card. Please tell us: https://yesdev.net/yield/feedback", b.trim());
        store::save(FILE, &(crate::update::VERSION, b.trim()));
    }
    let kept: (String, String) = store::load(FILE);
    let same = kept.0 == crate::update::VERSION;
    SAFE.store(before.is_some() || asked.as_deref() == Some("0") || same && asked.is_none(), Ordering::Relaxed);
    if safe() && before.is_none() {
        store::log("graphics: without the graphics card, as the last time (YIELD_GRAPHICS=1 tries it again)");
    }
    if safe() {
        return; // it can't get any safer
    }
    let keep = |all: Vec<CString>| -> *mut *const c_char {
        let mut list: Vec<*const c_char> = all.into_iter().map(|s| s.into_raw() as *const c_char).collect();
        list.push(std::ptr::null());
        Box::leak(list.into_boxed_slice()).as_mut_ptr()
    };
    use std::os::unix::ffi::OsStrExt;
    let args = std::env::args_os().filter_map(|a| CString::new(a.as_bytes()).ok()).collect();
    let note = CString::new(format!("{MARK}={}", " ".repeat(ROOM))).expect("a note").into_raw();
    let mut all: Vec<CString> = std::env::vars_os().filter_map(|(k, v)| CString::new([k.as_bytes(), b"=", v.as_bytes()].concat()).ok()).collect();
    all.push(unsafe { CString::from_raw(note) });
    let env = keep(all);
    NOTE.store(unsafe { note.add(MARK.len() + 1) }.cast(), Ordering::SeqCst);
    NEXT[0].store(keep(args), Ordering::SeqCst);
    NEXT[1].store(env, Ordering::SeqCst);
    unsafe {
        let mut a: libc::sigaction = std::mem::zeroed();
        a.sa_sigaction = fell as *const () as usize;
        a.sa_flags = libc::SA_ONSTACK | libc::SA_RESETHAND; // (a stack that ran over is no place to stand on)
        for s in SIGNALS {
            libc::sigaction(s, &a, std::ptr::null_mut());
        }
    }
    WATCHES.store(true, Ordering::SeqCst);
}

/// It's up and running: from now on a crash is a crash.
pub fn stands() {
    if WATCHES.swap(false, Ordering::SeqCst) {
        SIGNALS.iter().for_each(|s| unsafe { libc::signal(*s, libc::SIG_DFL); });
    }
}

/// (Only what may be done in the middle of a crash: no memory, no locks.)
extern "C" fn fell(signal: c_int) {
    unsafe {
        let note = NOTE.load(Ordering::SeqCst);
        if !note.is_null() {
            let text = std::slice::from_raw_parts_mut(note, ROOM);
            text[0] = b'0' + (signal / 10) as u8;
            text[1] = b'0' + (signal % 10) as u8;
            let (from, n) = (STAGE.0.load(Ordering::SeqCst), STAGE.1.load(Ordering::SeqCst).min(ROOM - 3));
            for i in 0..n {
                text[3 + i] = *from.add(i);
            }
        }
        // (What's blocked now would stay blocked in the next one.)
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
        libc::execve(c"/proc/self/exe".as_ptr(), NEXT[0].load(Ordering::SeqCst), NEXT[1].load(Ordering::SeqCst));
        libc::raise(signal);
    }
}

/// The keyboard's libraries. The two of them know each other from the inside: only a pair of the same version works, and one
/// from here with one from the system fell over at the first window (on Arch, whose are newer).
const KEYBOARD: [&CStr; 2] = [c"libxkbcommon.so.0", c"libxkbcommon-x11.so.0"];

/// An AppImage brings a few libraries that some systems don't have. The system's own go first: newer ones than these fit
/// what else is there. If one of the pair is missing there, both are from here. Returns whether they are.
pub fn borrow_libraries() -> bool {
    let Some(ours) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("lib/yield"))).filter(|d| d.is_dir()) else { return false };
    let load = |name: &CStr, flags| unsafe { !libc::dlopen(name.as_ptr(), flags).is_null() };
    // (Whoever asks for it by its name from now on gets this one.)
    let bring = |name: &CStr| CString::new(ours.join(name.to_string_lossy().as_ref()).to_string_lossy().as_bytes()).is_ok_and(|p| load(&p, libc::RTLD_NOW | libc::RTLD_GLOBAL));
    // (Looked at in a process of its own: what's loaded once stays, and half a pair would be in the way of ours.)
    let whole = unsafe {
        match libc::fork() {
            0 => libc::_exit(i32::from(!KEYBOARD.iter().all(|l| load(l, libc::RTLD_NOW)))),
            child if child > 0 => {
                let mut how = 0;
                libc::waitpid(child, &mut how, 0) == child && libc::WIFEXITED(how) && libc::WEXITSTATUS(how) == 0
            }
            _ => KEYBOARD.iter().all(|l| load(l, libc::RTLD_NOW)),
        }
    };
    if whole {
        return false;
    }
    if !load(c"libxcb-xkb.so.1", libc::RTLD_NOW) {
        bring(c"libxcb-xkb.so.1");
    }
    KEYBOARD.iter().for_each(|l| { bring(l); });
    store::log("keyboard: this system has no libxkbcommon-x11, so Yield uses its own");
    true
}
