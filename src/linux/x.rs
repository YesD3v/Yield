// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What has to be asked of X11 itself: keys that work everywhere, where the pointer is, and what's in front. On Wayland
//! this talks to Xwayland, which only knows about windows of its own kind.

use crate::keys::Chord;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{AtomEnum, ClipOrdering, InputFocus, ConnectionExt, GrabMode, KeyButMask, ModMask, Rectangle, Window};
use x11rb::rust_connection::RustConnection;

pub struct X {
    /// Its own, for drawing without a graphics card.
    pub plain: Rc<RustConnection>,
    keys: Arc<RustConnection>,
    root: Window,
    atoms: [u32; 5],
    /// Who puts the windows together on the screen says so with this.
    together: u32,
    /// Nobody does: nothing can be seen through, and windows with a shape have to be cut to it.
    pub bare: Rc<Cell<bool>>,
    /// The keys that are taken now: (key, with what, which shortcut).
    taken: Vec<(u8, u16, usize)>,
    shared: Arc<std::sync::Mutex<Vec<(u8, u16, usize)>>>,
}

pub struct Pointer {
    pub at: (i32, i32),
    pub ctrl: bool,
    pub left: bool,
    pub any: bool,
}

const LOCKS: [u16; 4] = [0, 2, 16, 18]; // Caps Lock and Num Lock, on or off

/// The number X11 has for a key (keys are counted as on Windows everywhere else).
fn symbol(vk: u16) -> Option<u32> {
    Some(match vk {
        0x41..=0x5A => vk as u32 + 32,
        0x30..=0x39 | 0x20 => vk as u32,
        0x60..=0x69 => 0xFFB0 + vk as u32 - 0x60,
        0x70..=0x87 => 0xFFBE + vk as u32 - 0x70,
        0x25 => 0xFF51,
        0x26 => 0xFF52,
        0x27 => 0xFF53,
        0x28 => 0xFF54,
        0x21 => 0xFF55,
        0x22 => 0xFF56,
        0x23 => 0xFF57,
        0x24 => 0xFF50,
        0x2D => 0xFF63,
        0x2E => 0xFFFF,
        0x0D => 0xFF0D,
        0x08 => 0xFF08,
        0x09 => 0xFF09,
        0x13 => 0xFF13,
        0x91 => 0xFF14,
        0xBC => 0x2C,
        0xBE => 0x2E,
        0xBD => 0x2D,
        0xBB => 0x3D,
        0xBF => 0x2F,
        0xBA => 0x3B,
        0xDE => 0x27,
        0xDB => 0x5B,
        0xDD => 0x5D,
        0xDC => 0x5C,
        0xC0 => 0x60,
        0x6B => 0xFFAB,
        0x6D => 0xFFAD,
        0x6A => 0xFFAA,
        0x6F => 0xFFAF,
        0x6E => 0xFFAE,
        0xB3 => 0x1008_FF14,
        0xB0 => 0x1008_FF17,
        0xB1 => 0x1008_FF16,
        _ => return None,
    })
}

impl X {
    /// `pressed` is told which shortcut it was.
    pub fn open(pressed: impl Fn(usize) + Send + 'static) -> Option<X> {
        std::env::var_os("DISPLAY").filter(|d| !d.is_empty())?;
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots[screen].root;
        let names = ["_NET_WORKAREA", "_NET_ACTIVE_WINDOW", "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN", "_NET_WM_PID"];
        let atoms = names.map(|n| c.intern_atom(false, n.as_bytes()).ok().and_then(|a| a.reply().ok()).map_or(0, |a| a.atom));
        let together = c.intern_atom(false, format!("_NET_WM_CM_S{screen}").as_bytes()).ok()?.reply().ok()?.atom;
        let keys = Arc::new(c);
        let shared = Arc::new(std::sync::Mutex::new(Vec::<(u8, u16, usize)>::new()));
        let (listen, list) = (keys.clone(), shared.clone());
        std::thread::spawn(move || {
            while let Ok(e) = listen.wait_for_event() {
                if let Event::KeyPress(k) = e {
                    let with = u16::from(k.state) & 0x6D; // Shift, Ctrl, Alt, Super
                    let found = list.lock().unwrap().iter().find(|t| t.0 == k.detail && t.1 == with).map(|t| t.2);
                    if let Some(n) = found {
                        pressed(n);
                    }
                }
            }
        });
        let plain = Rc::new(x11rb::connect(None).ok()?.0);
        let me = X { plain, keys, root, atoms, together, bare: Default::default(), taken: vec![], shared };
        me.look();
        Some(me)
    }

    /// Takes these keys from every other app. Returns the ones that couldn't be had.
    pub fn listen(&mut self, all: &[(usize, Chord)]) -> Vec<usize> {
        let c = &self.keys;
        for (key, with, _) in self.taken.drain(..) {
            for lock in LOCKS {
                let _ = c.ungrab_key(key, self.root, ModMask::from(with | lock));
            }
        }
        let mut no = vec![];
        let (first, last) = (c.setup().min_keycode, c.setup().max_keycode);
        let map = c.get_keyboard_mapping(first, last - first + 1).ok().and_then(|m| m.reply().ok());
        for (n, chord) in all {
            let with = chord.shift as u16 | (chord.ctrl as u16) << 2 | (chord.alt as u16) << 3 | (chord.win as u16) << 6;
            let key = map.as_ref().zip(symbol(chord.vk)).and_then(|(m, s)| {
                let wide = (m.keysyms_per_keycode as usize).max(1);
                m.keysyms.chunks(wide).position(|k| k.iter().take(2).any(|k| *k == s)).map(|i| first + i as u8)
            });
            let ok = key.is_some_and(|key| LOCKS.iter().all(|lock| c.grab_key(false, self.root, ModMask::from(with | lock), key, GrabMode::ASYNC, GrabMode::ASYNC).is_ok_and(|a| a.check().is_ok())));
            match key {
                Some(key) if ok => self.taken.push((key, with, *n)),
                _ => no.push(*n),
            }
        }
        let _ = c.flush();
        *self.shared.lock().unwrap() = self.taken.clone();
        no
    }

    /// Whether windows can be seen through now. (It can be turned on and off.) True if that's different.
    pub fn look(&self) -> bool {
        let Some(owner) = self.keys.get_selection_owner(self.together).ok().and_then(|o| o.reply().ok()) else { return false };
        self.bare.replace(owner.owner == 0) != (owner.owner == 0)
    }

    /// Typing goes to this window from now on. (For the menu: who arranges the windows leaves it alone.)
    pub fn focus(&self, w: Window) {
        let _ = self.keys.set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME).map(|_| self.keys.flush());
    }

    pub fn pointer(&self) -> Option<Pointer> {
        let p = self.keys.query_pointer(self.root).ok()?.reply().ok()?;
        let has = |b: KeyButMask| u16::from(p.mask) & u16::from(b) != 0;
        Some(Pointer { at: (p.root_x as i32, p.root_y as i32), ctrl: has(KeyButMask::CONTROL), left: has(KeyButMask::BUTTON1), any: has(KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3) })
    }

    fn numbers(&self, w: Window, what: u32) -> Vec<u32> {
        self.keys.get_property(false, w, what, AtomEnum::ANY, 0, 64).ok().and_then(|p| p.reply().ok()).and_then(|p| p.value32().map(Iterator::collect)).unwrap_or_default()
    }

    /// The part of a screen (left, top, right, bottom) that panels and docks leave free.
    pub fn free(&self, screen: [i32; 4]) -> [i32; 4] {
        match self.numbers(self.root, self.atoms[0])[..] {
            [x, y, w, h, ..] if w > 0 && h > 0 => {
                let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
                let r = [screen[0].max(x), screen[1].max(y), screen[2].min(x + w), screen[3].min(y + h)];
                if r[2] - r[0] > 200 && r[3] - r[1] > 200 { r } else { screen }
            }
            _ => screen,
        }
    }

    /// A game or a video fills the screen (not Yield).
    pub fn full_screen_in_front(&self) -> bool {
        let front = self.numbers(self.root, self.atoms[1]).first().copied().unwrap_or(0);
        front != 0 && self.numbers(front, self.atoms[4]).first() != Some(&std::process::id()) && self.numbers(front, self.atoms[2]).contains(&self.atoms[3])
    }
}

/// Cuts windows to a shape, on desktops that show nothing through them.
pub struct Cut {
    x: Rc<RustConnection>,
    bare: Rc<Cell<bool>>,
    /// The window has no see-through colors in any case.
    solid: bool,
    window: Window,
    now: Vec<Rectangle>,
}

impl Cut {
    pub fn new(x: &X, window: Window) -> Cut {
        let depth = x.plain.get_geometry(window).ok().and_then(|g| g.reply().ok()).map(|g| g.depth);
        Cut { x: x.plain.clone(), bare: x.bare.clone(), solid: depth.is_some_and(|d| d != 32), window, now: vec![] }
    }

    pub fn needed(&self) -> bool {
        self.solid || self.bare.get()
    }

    /// To these pieces; none: whole again.
    fn to(&mut self, new: Vec<Rectangle>) {
        let same = |a: &Rectangle, b: &Rectangle| (a.x, a.y, a.width, a.height) == (b.x, b.y, b.width, b.height);
        if new.len() == self.now.len() && new.iter().zip(&self.now).all(|(a, b)| same(a, b)) {
            return;
        }
        let _ = if new.is_empty() { self.x.shape_mask(SO::SET, SK::BOUNDING, self.window, 0, 0, x11rb::NONE).map(|_| ()) } else { self.x.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::YX_BANDED, self.window, 0, 0, &new).map(|_| ()) };
        let _ = self.x.flush();
        self.now = new;
    }

    pub fn whole(&mut self) {
        self.to(vec![]);
    }

    /// To a rectangle (left, top, wide, high) with round corners.
    pub fn round(&mut self, r: [i32; 4], radius: f32) {
        let [x, y, w, h] = r;
        self.rows(h as usize, |n| {
            let from_edge = (n as f32 + 0.5).min(h as f32 - n as f32 - 0.5);
            let d = (radius - from_edge).max(0.0);
            let cut = (radius - (radius * radius - d * d).max(0.0).sqrt()).round() as i32;
            vec![((x + cut) as i16, (w - 2 * cut).max(1) as u16)]
        }, y);
    }

    /// To what's drawn: how much can be seen of each dot.
    pub fn drawn(&mut self, dots: &[u8], w: usize) {
        self.rows(dots.len() / w.max(1), |n| {
            let row = &dots[n * w..(n + 1) * w];
            let (mut out, mut x) = (vec![], 0);
            while let Some(a) = row[x..].iter().position(|d| *d > 40).map(|a| x + a) {
                let long = row[a..].iter().position(|d| *d <= 40).unwrap_or(w - a);
                out.push((a as i16, long as u16));
                x = a + long;
            }
            out
        }, 0);
    }

    /// Rows that are the same become one piece.
    fn rows(&mut self, high: usize, row: impl Fn(usize) -> Vec<(i16, u16)>, top: i32) {
        let mut out: Vec<Rectangle> = vec![];
        let (mut last, mut from): (Vec<(i16, u16)>, usize) = (vec![], 0);
        for n in 0..=high {
            let now = if n < high { row(n) } else { vec![] };
            if n == high || now != last {
                out.extend(last.iter().map(|(x, w)| Rectangle { x: *x, y: (top + from as i32) as i16, width: *w, height: (n - from) as u16 }));
                (last, from) = (now, n);
            }
        }
        // (Nothing at all would mean the whole window again.)
        if out.is_empty() {
            out.push(Rectangle { x: -1, y: -1, width: 1, height: 1 });
        }
        self.to(out);
    }
}
