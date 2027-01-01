// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The windows on Linux, and the keyboard. (The media controls, the tray icon and the rest of the desktop are in
//! desktop.rs, drawing onto windows is in card.rs.)
//!
//! Yield asks for X11 where there is one, also on Wayland (there it's Xwayland): only there can a window say where it is,
//! stay on top and have keys that work everywhere, which the miniplayer is about.

#[path = "card.rs"]
mod card;
#[path = "desktop.rs"]
mod desktop;
#[path = "x.rs"]
mod x;

use crate::app::{self, App, WindowAction};
use crate::gfx::{self, Color, Font, Gfx, Surface, rect};
use crate::keys::{self, Chord, key_of, shortcut};
use crate::lang::t;
use crate::mini::{self, Mini};
use crate::screens::{self, Stage};
use crate::ui::{Cursor, Key, Press, Ui, id};
use crate::{images, links};
use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as K, KeyLocation, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::platform::x11::{ActiveEventLoopExtX11, EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Window, WindowAttributes, WindowId, WindowLevel};

/// What other threads have to say to the windows' one.
#[derive(Debug)]
enum Say {
    Tasks,
    Show,
    Shortcut(usize),
    Quit,
}

static TO: Mutex<Option<EventLoopProxy<Say>>> = Mutex::new(None);
/// The cover out of a music file, as a file of its own, and which song's it is.
static COVER: Mutex<Option<(u64, String)>> = Mutex::new(None);

fn tell(s: Say) {
    if let Some(p) = &*TO.lock().unwrap() {
        let _ = p.send_event(s);
    }
}

fn test() -> bool {
    std::env::var_os("YIELD_OFFSCREEN").is_some()
}

// ---------------------------------------------------------------- small things from the system

/// Whether the desktop is light.
pub fn windows_is_light() -> bool {
    desktop::is_light()
}

/// "de_DE.UTF-8", as (language, country).
fn locale() -> (String, String) {
    let said = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|n| std::env::var(n).ok()).find(|v| !v.is_empty()).unwrap_or_default();
    let plain = said.split(['.', '@']).next().unwrap_or("");
    let (a, b) = plain.split_once('_').unwrap_or((plain, ""));
    (a.to_lowercase(), b.to_lowercase())
}

/// What the desktop speaks: "de", "fr"...
pub fn language() -> String {
    Some(locale().0).filter(|l| l.len() == 2).unwrap_or_else(|| "en".into())
}

/// The PC's country: "us", "fr"...
pub fn region() -> String {
    Some(locale().1).filter(|r| r.len() == 2).unwrap_or_else(|| "us".into())
}

pub fn open(what: &str) {
    // (A test doesn't open anything; it reads what would have been.)
    if test() {
        let _ = std::fs::write(crate::store::DATA.join("opened.txt"), what);
        return;
    }
    let what = what.to_string();
    std::thread::spawn(move || {
        use std::process::{Command, Stdio};
        if let Err(e) = Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
            crate::store::log(&format!("xdg-open: {e}"));
        }
    });
}

/// What was copied belongs to the program it came from: it has to stay around to hand it out.
fn with_clipboard<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    static NOW: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut now = NOW.lock().unwrap();
    if now.is_none() {
        *now = arboard::Clipboard::new().ok();
    }
    now.as_mut().and_then(f)
}

/// A picture to paste somewhere else.
pub fn copy_picture(p: &gfx::Pixels) -> bool {
    let rgba: Vec<u8> = p.data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    with_clipboard(|c| c.set_image(arboard::ImageData { width: p.w as usize, height: p.h as usize, bytes: rgba.into() }).ok()).is_some()
}

pub fn copy(text: &str) {
    with_clipboard(|c| c.set_text(text).ok());
}

fn pasted() -> Option<String> {
    with_clipboard(|c| c.get_text().ok())
}

// ---------------------------------------------------------------- one Yield at a time

/// Its address: one for every account, and gone by itself with the program.
fn door() -> Option<SocketAddr> {
    let me = unsafe { libc::getuid() };
    SocketAddr::from_abstract_name(format!("yield-by-yesd3v{}-{me}", if test() { "-test" } else { "" })).ok()
}

/// Whether another Yield is running.
pub fn is_running() -> bool {
    door().is_some_and(|a| UnixStream::connect_addr(&a).is_ok())
}

/// False if there's a Yield already; then it's told to show itself.
fn only_one(again: bool) -> bool {
    let Some(a) = door() else { return true };
    let since = Instant::now();
    let l = loop {
        match UnixListener::bind_addr(&a) {
            Ok(l) => break l,
            // (Started by itself, after moving the storage or for an update: the old one is on its way out.)
            Err(_) if again && since.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                if let Ok(mut s) = UnixStream::connect_addr(&a) {
                    let _ = s.write_all(b"show");
                }
                return false;
            }
        }
    };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            // (Someone who only looks whether it's there says nothing.)
            let mut said = String::new();
            let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            let _ = s.take(16).read_to_string(&mut said);
            if said == "show" {
                tell(Say::Show);
            }
        }
    });
    true
}

/// Logging out, or being asked to stop: everything is saved first.
fn listen_for_the_end() {
    unsafe {
        let mut all: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut all);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut all, s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &all, std::ptr::null_mut());
        std::thread::spawn(move || {
            let mut which = 0;
            libc::sigwait(&all, &mut which);
            tell(Say::Quit);
        });
    }
}

// ---------------------------------------------------------------- everything together

struct Main {
    surface: Option<Surface>,
    window: Rc<Window>,
    full: bool,
    writing: bool,
    /// (left, top, wide, high) when it isn't maximized, in points of the screen.
    normal: [f64; 4],
    cut: Option<x::Cut>,
    edge: Option<ResizeDirection>,
    cursor: Cursor,
}

struct MiniWindow {
    surface: Option<Surface>,
    window: Rc<Window>,
    ui: Ui,
    state: Mini,
    dirty: bool,
    /// The pointer is on it, as far as it was told.
    inside: bool,
    passing: bool,
    held: bool,
    /// It's being dragged or made larger, and when that last did something.
    busy: Option<Instant>,
    moved: bool,
    edge: Option<ResizeDirection>,
    size: Option<(f64, f64)>,
    /// Where it should be: (left, top, wide, high) in dots.
    place: [i32; 4],
    placed: Instant,
    wake: Option<Instant>,
    look_at: Instant,
    in_taskbar: bool,
    cursor: Cursor,
}

/// The menu of the miniplayer.
struct PopUp {
    surface: Option<Surface>,
    cut: Option<x::Cut>,
    window: Rc<Window>,
    ui: Ui,
    items: Vec<(u32, &'static str)>,
    pick: Option<usize>,
    dirty: bool,
    since: Instant,
    done: Option<u32>,
}

struct Yield {
    app: App,
    ui: Ui,
    stage: Stage,
    main: Option<Main>,
    mini: Option<MiniWindow>,
    menu: Option<PopUp>,
    card: Option<Rc<card::Card>>,
    x: Option<x::X>,
    /// Windows can be told where to go, and kept on top.
    on_x: bool,
    desktop: std::sync::mpsc::Sender<desktop::Now>,
    now: desktop::Now,
    keys: ModifiersState,
    last_click: Option<(Instant, (f32, f32))>,
    dirty: bool,
    soon: Option<Instant>,
    tick_at: Instant,
    care: crate::care::Care,
    /// There's something to let go of, as soon as nothing moves.
    trim: bool,
    /// Drawing took so long that nobody can be looking: it waits until then.
    unseen: Option<Instant>,
    dropped: Vec<String>,
    started: bool,
    hidden: bool,
    /// It's minimized.
    small: bool,
}

pub fn run(tray: bool) {
    // (Before there are other threads: they take over what this one lets through.)
    listen_for_the_end();
    let has = |a: &str| std::env::args().any(|b| b == a);
    if !only_one(has("--again") || has("--updated")) {
        return;
    }
    crate::fell::watch();
    crate::fell::borrow_libraries();
    crate::memory::start();
    // (Out of an AppImage it would be called "AppRun" in lists of what's running.)
    unsafe { libc::prctl(libc::PR_SET_NAME, c"yield".as_ptr()) };
    // What's kept there is nobody else's business.
    let _ = std::fs::create_dir_all(&*crate::store::DATA);
    let _ = std::fs::set_permissions(&*crate::store::DATA, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let make = |x: bool| {
        let mut b = EventLoop::<Say>::with_user_event();
        if x {
            b.with_x11();
        }
        b.build()
    };
    crate::fell::at("the window system");
    let some = |n: &str| std::env::var_os(n).is_some_and(|v| !v.is_empty());
    let opened = if some("DISPLAY") { make(true).or_else(|_| make(false)) } else { make(false) };
    let events = match opened {
        Ok(e) => e,
        Err(e) => {
            crate::store::log(&format!("no window can be opened: {e}"));
            eprintln!("Yield can't open a window: {e}");
            std::process::exit(1);
        }
    };
    *TO.lock().unwrap() = Some(events.create_proxy());
    crate::fell::at("the library and the sound");
    let mut app = App::new();
    app::set_wake(|| tell(Say::Tasks));
    app.actions.push(WindowAction::Song);
    app.start_updates();
    if has("--play-on") {
        app.toggle_play(); // it was playing when the update went in
    }
    crate::fell::at("the graphics card");
    let card = if crate::fell::safe() { Err("it's left out".to_string()) } else { card::Card::new(&events).map_err(|e| e.to_string()) };
    let card = card.inspect_err(|e| crate::store::log(&format!("graphics: no OpenGL ({e}), the processor draws"))).ok();
    if let Some(c) = &card {
        c.use_it();
    }
    crate::fell::at("drawing");
    let mut ui = Ui::new(Gfx::new().expect("graphics"));
    if tray {
        ui.g.put_away();
    }
    let mut me = Yield {
        app,
        ui,
        stage: Stage::default(),
        main: None,
        mini: None,
        menu: None,
        card,
        x: x::X::open(|n| tell(Say::Shortcut(n))),
        on_x: false,
        desktop: desktop::start(!test()),
        now: Default::default(),
        keys: ModifiersState::empty(),
        last_click: None,
        dirty: true,
        soon: None,
        tick_at: Instant::now(),
        care: Default::default(),
        trim: false,
        unseen: None,
        dropped: vec![],
        started: false,
        hidden: tray,
        small: false,
    };
    me.listen();
    let _ = events.run_app(&mut me);
    me.leave();
}

fn icon() -> Option<Icon> {
    let p = gfx::decode(include_bytes!("../../assets/yield.png"), 128)?;
    let rgba = p.data.chunks_exact(4).flat_map(|p| {
        let plain = |v: u8| if p[3] == 0 { 0 } else { (v as u32 * 255 / p[3] as u32).min(255) as u8 };
        [plain(p[2]), plain(p[1]), plain(p[0]), p[3]]
    }).collect();
    Icon::from_rgba(rgba, p.w, p.h).ok()
}

/// The number X11 has for a window.
fn number(w: &Window) -> Option<u32> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(w) => Some(w.window as u32),
        RawWindowHandle::Xcb(w) => Some(w.window.get()),
        _ => None,
    }
}

fn shape(c: Cursor) -> CursorIcon {
    match c {
        Cursor::Hand => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Sideways => CursorIcon::EwResize,
        Cursor::Arrow | Cursor::Hidden => CursorIcon::Default,
    }
}

fn show_cursor(w: &Window, c: Cursor, was: &mut Cursor) {
    if c != *was {
        w.set_cursor_visible(c != Cursor::Hidden);
        w.set_cursor(shape(c));
        *was = c;
    }
}

/// Which edge or corner of a window the pointer is at.
fn edge(at: (f32, f32), w: f32, h: f32, e: f32) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    Some(match (at.0 < e, at.1 < e, at.0 >= w - e, at.1 >= h - e) {
        (true, true, ..) => NorthWest,
        (_, true, true, _) => NorthEast,
        (true, _, _, true) => SouthWest,
        (_, _, true, true) => SouthEast,
        (true, ..) => West,
        (_, true, ..) => North,
        (_, _, true, _) => East,
        (.., true) => South,
        _ => return None,
    })
}

/// Keys as Windows counts them, which is how shortcuts are saved.
fn vk(e: &KeyEvent) -> u16 {
    use NamedKey::*;
    match e.key_without_modifiers() {
        K::Named(n) => match n {
            Space => 0x20,
            ArrowLeft => 0x25,
            ArrowUp => 0x26,
            ArrowRight => 0x27,
            ArrowDown => 0x28,
            Enter => 0x0D,
            Backspace => 0x08,
            Delete => 0x2E,
            Insert => 0x2D,
            Home => 0x24,
            End => 0x23,
            PageUp => 0x21,
            PageDown => 0x22,
            Tab => 0x09,
            Escape => 0x1B,
            Pause => 0x13,
            ScrollLock => 0x91,
            CapsLock => 0x14,
            Shift => 0x10,
            Control => 0x11,
            Alt | AltGraph => 0x12,
            Super | Meta => 0x5B,
            MediaPlayPause => 0xB3,
            MediaTrackNext => 0xB0,
            MediaTrackPrevious => 0xB1,
            _ => [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24].iter().position(|f| *f == n).map_or(0, |i| 0x70 + i as u16),
        },
        K::Character(s) => {
            let pad = e.location == KeyLocation::Numpad;
            match s.chars().next().unwrap_or('\0').to_ascii_uppercase() {
                c @ 'A'..='Z' => c as u16,
                c @ '0'..='9' if pad => 0x60 + c as u16 - 0x30,
                c @ '0'..='9' => c as u16,
                '+' if pad => 0x6B,
                '-' if pad => 0x6D,
                '*' if pad => 0x6A,
                '/' if pad => 0x6F,
                '.' | ',' if pad => 0x6E,
                ',' => 0xBC,
                '.' => 0xBE,
                '-' => 0xBD,
                '=' | '+' => 0xBB,
                '/' => 0xBF,
                ';' => 0xBA,
                '\'' => 0xDE,
                '[' => 0xDB,
                ']' => 0xDD,
                '\\' => 0xDC,
                '`' => 0xC0,
                _ => 0,
            }
        }
        _ => 0,
    }
}

impl Yield {
    /// `shaped`: its shape is whatever is drawn.
    fn screen(&self, w: &Window, paced: bool, shaped: bool) -> Option<Box<dyn gfx::Screen>> {
        let cut = if shaped { self.cut(w) } else { None };
        match (&self.card, &self.x) {
            // (On Wayland a window nobody sees would never be done drawing.)
            (Some(c), _) => c.screen(w, paced && self.on_x, cut),
            (None, Some(x)) => card::Plain::new(x.plain.clone(), w, cut),
            _ => None,
        }
    }

    fn cut(&self, w: &Window) -> Option<x::Cut> {
        Some(x::Cut::new(self.x.as_ref().filter(|_| self.on_x)?, number(w)?))
    }

    fn usual(&self) -> WindowAttributes {
        let mut a = Window::default_attributes().with_decorations(false).with_transparent(true).with_window_icon(icon());
        a = WindowAttributesExtX11::with_name(a, "Yield", "yield");
        if let Some(v) = self.card.as_ref().and_then(|c| c.visual()).filter(|_| self.on_x) {
            a = a.with_x11_visual(v);
        }
        a
    }

    /// The screens there are: (left, top, right, bottom).
    fn screens(events: &ActiveEventLoop) -> Vec<[i32; 4]> {
        events.available_monitors().map(|m| {
            let (p, s) = (m.position(), m.size());
            [p.x, p.y, p.x + s.width as i32, p.y + s.height as i32]
        }).collect()
    }

    // ------------------------------------------------------------ the main window

    fn open_main(&mut self, events: &ActiveEventLoop) {
        let scale = events.primary_monitor().or_else(|| events.available_monitors().next()).map_or(1.0, |m| m.scale_factor());
        let mut a = self.usual().with_title(self.title()).with_min_inner_size(LogicalSize::new(980.0, 560.0)).with_maximized(self.app.set.window_maximized);
        let mut normal = [0.0, 0.0, 1280.0, 800.0];
        if let Some(p) = self.app.set.window_place.as_deref().and_then(|p| <[f64; 4]>::try_from(p).ok()).filter(|p| p[2] > 400.0 && p[3] > 300.0) {
            // Only where there still is a screen.
            let r = p.map(|v| (v * scale) as i32);
            (normal[2], normal[3]) = (p[2], p[3]);
            if Self::screens(events).iter().any(|s| r[0] < s[2] - 60 && r[0] + r[2] > s[0] + 60 && r[1] >= s[1] - 10 && r[1] < s[3] - 60) {
                normal = p;
                a = a.with_position(PhysicalPosition::new(r[0], r[1]));
            }
        }
        match events.create_window(a.with_inner_size(LogicalSize::new(normal[2], normal[3]))) {
            Ok(w) => self.main = Some(Main { surface: None, cut: self.cut(&w), window: Rc::new(w), full: false, writing: false, normal, edge: None, cursor: Cursor::Arrow }),
            Err(e) => crate::store::log(&format!("the window: {e}")),
        }
        (self.dirty, self.unseen) = (true, None);
    }

    fn title(&self) -> String {
        self.app.now_song().as_ref().map_or("Yield".into(), |s| format!("{} · {}", s.title, s.artist))
    }

    /// Draws a frame if one is needed. True if another one is wanted right after.
    fn frame(&mut self) -> bool {
        if self.unseen.take_if(|t| *t <= Instant::now()).is_none() && self.unseen.is_some() {
            return false;
        }
        if !self.dirty || self.main.as_ref().is_none_or(|m| m.window.is_minimized() == Some(true)) {
            return false;
        }
        if !self.ui.g.wake() {
            self.soon = Some(Instant::now() + Duration::from_millis(500));
            return false;
        }
        (self.dirty, self.soon) = (false, None);
        let window = self.main.as_ref().unwrap().window.clone();
        if self.ui.frame() < 3 {
            crate::fell::at("the first picture");
        }
        if self.main.as_ref().unwrap().surface.is_none() {
            let s = self.screen(&window, true, false).map(|s| self.ui.g.surface(s));
            self.main.as_mut().unwrap().surface = s;
        }
        let main = self.main.as_mut().unwrap();
        let Some(surface) = main.surface.as_mut() else { return false };
        let (size, scale) = (window.inner_size(), window.scale_factor() as f32);
        let (w, h) = (size.width.max(1), size.height.max(1));
        let ok = self.ui.g.begin(surface, w, h, scale).is_ok();
        if ok {
            let round = if main.full || window.is_maximized() { 0.0 } else { 10.0 };
            self.ui.begin(w as f32 / scale, h as f32 / scale);
            screens::draw(&mut self.app, &mut self.ui, &mut self.stage);
            self.ui.end();
            if let Some(c) = &mut main.cut {
                if round > 0.0 && c.needed() { c.round([0, 0, w as i32, h as i32], round * scale) } else { c.whole() }
            }
            if round > 0.0 {
                let all = rect(0.0, 0.0, w as f32 / scale, h as f32 / scale);
                self.ui.g.edge(all, round, 1.0, Color::rgb(0.5, 0.5, 0.5).alpha(0.35));
                self.ui.g.round_off(all, round);
            }
        }
        window.pre_present_notify();
        if self.app.started.elapsed() > Duration::from_secs(8) && self.ui.frame() > 5 {
            crate::fell::stands();
        } else {
            crate::fell::at("showing pictures");
        }
        let began = Instant::now();
        if !(ok && self.ui.g.end(surface)) {
            // The graphics card was reset: everything is made again.
            crate::store::log("graphics: lost, starting over");
            main.surface = None;
            self.stage = Stage::default();
            self.ui.glass.forget(); // (its pictures belong to the card that's gone)
            self.app.images.clear();
            if let Ok(g) = Gfx::new() {
                self.ui.g = g.into();
            }
            if let Some(m) = &mut self.mini {
                (m.surface, m.state.back, m.dirty) = (None, None, true);
                m.ui.g = self.ui.g.twin().into();
            }
            self.dirty = true;
            self.soon = Some(Instant::now() + Duration::from_millis(500));
            return false;
        }
        if began.elapsed() > Duration::from_millis(250) {
            // Nobody can see it (it's on another desktop, say): the screen only shows it now and then.
            self.unseen = Some(Instant::now() + Duration::from_millis(900));
        }
        if main.edge.is_none() {
            show_cursor(&window, self.ui.cursor, &mut main.cursor);
        }
        if main.writing != self.ui.focus.is_some() {
            main.writing = self.ui.focus.is_some();
            window.set_ime_allowed(main.writing);
        }
        if let Some(text) = self.ui.clipboard.take() {
            copy(&text);
        }
        self.dirty = self.ui.busy;
        if let (Some(s), false) = (self.ui.soon, self.dirty) {
            self.soon = Some(Instant::now() + Duration::from_secs_f64(s.clamp(0.001, 3600.0)));
        }
        self.dirty
    }

    fn on_main(&mut self, events: &ActiveEventLoop, e: WindowEvent) {
        let Some(m) = self.main.as_mut() else { return };
        let window = m.window.clone();
        let scale = window.scale_factor();
        let (w, h) = { let s = window.inner_size().to_logical::<f32>(scale); (s.width, s.height) };
        match e {
            WindowEvent::CloseRequested => return self.close(events, false),
            WindowEvent::Moved(p) if !m.full && !window.is_maximized() => {
                // (On Wayland it isn't known.)
                (m.normal[0], m.normal[1]) = (p.x as f64 / scale, p.y as f64 / scale);
                return;
            }
            WindowEvent::Moved(_) => return,
            WindowEvent::Resized(s) => {
                let large = window.is_maximized();
                if !large && !m.full && s.width > 0 {
                    (m.normal[2], m.normal[3]) = (s.width as f64 / scale, s.height as f64 / scale);
                }
                if !m.full {
                    self.app.set.window_maximized = large;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = ((position.x / scale) as f32, (position.y / scale) as f32);
                let free = !m.full && !window.is_maximized() && !self.ui.is_down;
                let now = if free { edge(at, w, h, 6.0) } else { None };
                if now != m.edge {
                    m.edge = now;
                    match now {
                        Some(d) => {
                            window.set_cursor(CursorIcon::from(d));
                            m.cursor = Cursor::Hidden; // (whatever comes next is set again)
                        }
                        None => window.set_cursor(CursorIcon::Default),
                    }
                }
                self.ui.mouse_move(at.0, at.1);
            }
            WindowEvent::CursorLeft { .. } => {
                if !self.ui.is_down {
                    self.ui.mouse_move(-1.0, -1.0);
                }
                m.edge = None;
            }
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => {
                    if let Some(d) = m.edge {
                        let _ = window.drag_resize_window(d);
                        return;
                    }
                    let at = self.ui.mouse;
                    let near = self.last_click.is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(450) && (p.0 - at.0).abs() + (p.1 - at.1).abs() < 8.0);
                    self.last_click = if near { None } else { Some((Instant::now(), at)) };
                    if at.1 < screens::TITLE && !self.ui.on_control() && !m.full {
                        if near {
                            window.set_maximized(!window.is_maximized());
                        } else {
                            let _ = window.drag_window();
                        }
                    } else {
                        self.ui.mouse_down(near);
                    }
                }
                (MouseButton::Left, ElementState::Released) => self.ui.mouse_up(),
                (MouseButton::Right, ElementState::Released) => self.ui.right_click(),
                (MouseButton::Back, ElementState::Released) => self.app.step_view(-1),
                (MouseButton::Forward, ElementState::Released) => self.app.step_view(1),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * 110.0, y * 110.0),
                    MouseScrollDelta::PixelDelta(p) => ((p.x / scale) as f32, (p.y / scale) as f32),
                };
                if self.keys.shift_key() && x == 0.0 { self.ui.turn_wheel(-y, 0.0) } else { self.ui.turn_wheel(-x, -y) }
            }
            WindowEvent::ModifiersChanged(k) => self.keys = k.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.key(event),
            WindowEvent::Ime(Ime::Commit(text)) => self.typed(&text),
            WindowEvent::DroppedFile(f) => {
                self.dropped.push(f.to_string_lossy().into_owned());
                return;
            }
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) | WindowEvent::Occluded(_) => {}
            _ => return,
        }
        (self.dirty, self.unseen) = (true, None);
    }

    fn typed(&mut self, text: &str) {
        if self.ui.focus.is_some() {
            self.ui.keys.extend(text.chars().filter(|c| !c.is_control()).map(|c| Press { key: Key::Char(c), ctrl: false, alt: false, shift: false }));
        }
    }

    fn key(&mut self, e: KeyEvent) {
        let k = self.keys;
        let c = Chord { ctrl: k.control_key(), alt: k.alt_key(), shift: k.shift_key(), win: k.super_key(), vk: vk(&e) };
        if c.vk != 0 && shortcut(&mut self.app, &mut self.ui, c) {
            return;
        }
        if c == (Chord { ctrl: true, vk: 0x51, ..Default::default() }) {
            return self.app.actions.push(WindowAction::Quit); // as everywhere on Linux
        }
        match key_of(c.vk).filter(|k| c.ctrl || c.alt || !matches!(k, Key::Char(_))) {
            // As if it had been typed.
            Some(Key::Char('v')) if c.ctrl && self.ui.focus.is_some() => {
                if let Some(text) = pasted() {
                    self.typed(text.trim());
                }
            }
            Some(key) => self.ui.keys.push(Press { key, ctrl: c.ctrl, alt: c.alt, shift: c.shift }),
            None if !c.ctrl && !c.alt => {
                if let Some(text) = &e.text {
                    self.typed(text);
                }
            }
            None => {}
        }
    }

    // ------------------------------------------------------------ what drawing asked of the window

    fn act(&mut self, events: &ActiveEventLoop) {
        if let Some((title, text)) = self.app.balloon.take() {
            if self.main.as_ref().is_none_or(|m| !m.window.has_focus()) {
                desktop::notify(&title, &text, false);
            }
        }
        if self.app.full_screen && !self.app.cinema {
            self.full_screen(); // only cinema fills the screen, however it was left
        }
        let owner = self.main.as_ref().and_then(|m| number(&m.window));
        for a in std::mem::take(&mut self.app.actions) {
            self.dirty = true;
            match a {
                WindowAction::Minimize => {
                    if let Some(m) = &self.main {
                        m.window.set_minimized(true);
                    }
                }
                WindowAction::Maximize => {
                    if let Some(m) = &self.main {
                        m.window.set_maximized(!m.window.is_maximized());
                    }
                }
                WindowAction::Close => self.close(events, false),
                WindowAction::Quit => return events.exit(),
                WindowAction::Drag => {}
                WindowAction::FullScreen => self.full_screen(),
                WindowAction::PickCover => desktop::pick(desktop::Pick::Picture, owner, |app, mut f| {
                    if let Some(f) = f.pop() {
                        app.editor.pages.picked(f);
                    }
                }),
                WindowAction::PickIcon => desktop::pick(desktop::Pick::Icon, owner, |app, mut f| {
                    if let Some(f) = f.pop() {
                        app.take_icon(f);
                    }
                }),
                WindowAction::PickFont => desktop::pick(desktop::Pick::Font, owner, |app, f| app.take_fonts(f)),
                WindowAction::PickConfig => desktop::pick(desktop::Pick::Config, owner, |app, mut f| {
                    if let Some(f) = f.pop() {
                        app.import_config(f);
                    }
                }),
                WindowAction::SaveConfig => {
                    let name = self.app.config_out.as_ref().map(|c| c.0.clone()).unwrap_or_default();
                    desktop::save(name, owner, |app, f| app.write_config(&f));
                }
                WindowAction::PickData => desktop::pick(desktop::Pick::Data, owner, |app, mut f| {
                    if let Some(f) = f.pop() {
                        app.open_data(f);
                    }
                }),
                WindowAction::SaveData => {
                    let name = self.app.config_out.as_ref().map(|c| c.0.clone()).unwrap_or_default();
                    desktop::save(name, owner, |app, f| app.write_data(&f));
                }
                WindowAction::SavePicture => desktop::save(self.app.month_name(), owner, |app, f| {
                    app.picture_to = Some(f);
                    app.actions.push(WindowAction::WritePicture);
                }),
                WindowAction::WritePicture => {
                    if let Some(f) = self.app.picture_to.take() {
                        self.app.save_month(&mut self.ui, &f);
                    }
                }
                WindowAction::CopyPicture => self.app.copy_month(&mut self.ui),
                WindowAction::PickMix => desktop::pick(desktop::Pick::Picture, owner, |app, mut f| {
                    (app.set.mix_image, app.set.mix_own) = (f.pop(), true);
                    app.save_settings();
                }),
                WindowAction::PickStorage => desktop::pick(desktop::Pick::Folder, owner, |app, mut f| {
                    if let Some(d) = f.pop() {
                        app.move_storage(Some(std::path::Path::new(&d).join("Yield")));
                    }
                }),
                WindowAction::PickMusic(folder) => desktop::pick(if folder { desktop::Pick::Folder } else { desktop::Pick::Music }, owner, |app, f| app.take_files(f)),
                WindowAction::Restart => {
                    self.app.shut_down();
                    if let Some(me) = crate::update::program() {
                        let _ = std::process::Command::new(me).arg("--again").spawn();
                    }
                    end();
                }
                WindowAction::Update => match crate::update::put_in() {
                    Ok(exe) => {
                        let on = self.app.playing();
                        self.place();
                        self.app.shut_down();
                        let mut args = vec![];
                        if self.hidden { args.push("--tray") }
                        if on { args.push("--play-on") }
                        if let Some(exe) = exe.or_else(crate::update::program) {
                            crate::update::start(&exe, &args);
                        }
                        end();
                    }
                    Err(e) => self.app.fail(t("Couldn't put the update in"), &e),
                },
                WindowAction::Keys => self.listen(),
                WindowAction::Show => self.show(events),
                WindowAction::ShowHide => {
                    if self.main.as_ref().is_none_or(|m| m.window.is_minimized() == Some(true) || !m.window.has_focus()) { self.show(events) } else { self.close(events, true) }
                }
                WindowAction::OpenUrl(u) => open(u),
                WindowAction::Song | WindowAction::State => {
                    self.show_media(a == WindowAction::Song);
                    self.app.show_discord();
                    if let Some(m) = &mut self.mini {
                        m.dirty = true;
                    }
                }
            }
        }
        if (self.now.mini, self.now.volume, self.now.shuffle, self.now.repeat) != (self.app.mini, self.app.now_volume(), self.app.now_shuffle(), self.app.now_repeat()) {
            self.show_media(false);
        }
    }

    fn show(&mut self, events: &ActiveEventLoop) {
        self.ui.g.wake();
        (self.hidden, self.dirty) = (false, true);
        self.back();
        match &self.main {
            Some(m) => {
                m.window.set_minimized(false);
                m.window.focus_window();
            }
            None => {
                self.open_main(events);
                if let Some(m) = &self.main {
                    m.window.focus_window();
                }
            }
        }
    }

    /// The window went away: the miniplayer takes over, if that's set.
    fn away(&mut self) {
        if self.app.set.mini_auto && !self.app.mini {
            (self.app.mini, self.app.mini_by_itself) = (true, true);
        }
    }

    /// The window is back: a miniplayer that opened by itself goes by itself.
    fn back(&mut self) {
        if std::mem::take(&mut self.app.mini_by_itself) {
            self.app.mini = false;
        }
    }

    /// Its window goes, the music stays. `hide`: whatever closing is set to do.
    fn close(&mut self, events: &ActiveEventLoop, hide: bool) {
        self.place();
        if !hide && !self.app.set.close_to_tray {
            return events.exit();
        }
        self.hidden = true;
        if !std::mem::replace(&mut self.app.set.told_running, true) {
            let text = if desktop::has_tray() { t("It's in the system tray, by the clock. To close it, right-click its icon there and choose Quit.") } else { t("Open Yield again to get its window back. To close it for good, press Ctrl+Q there.") };
            desktop::notify(t("Yield is still running"), text, true);
            self.app.save_settings();
        }
        if self.main.as_ref().is_some_and(|m| m.full) {
            self.app.full_screen = false;
        }
        self.away();
        // Out of sight: what's only for drawing is let go of.
        self.main = None;
        self.stage = Stage::default();
        self.ui.glass.forget();
        self.ui.mouse_move(-1.0, -1.0);
        self.ui.let_go();
        self.rest();
    }

    fn rest(&mut self) {
        self.app.images.clear();
        self.app.moods.clear();
        self.app.mood_url = None;
        if let Some(m) = &mut self.mini {
            // Pictures belong to the graphics they were made with, and those are new ones now.
            (m.surface, m.state.back) = (None, None);
        }
        self.menu = None;
        self.ui.g.put_away();
        if let Some(m) = &mut self.mini {
            if self.ui.g.wake() {
                m.ui.g = self.ui.g.twin().into();
                m.dirty = true;
            }
        }
        crate::memory::give_back(!self.app.playing());
        crate::memory::tidy();
        self.care.again();
    }

    /// Where the window is, for the next time.
    fn place(&mut self) {
        if let Some(m) = &self.main {
            self.app.set.window_place = Some(m.normal.to_vec());
            self.app.save_settings();
        }
    }

    /// Cinema over the whole screen, and back.
    fn full_screen(&mut self) {
        let Some(m) = &mut self.main else {
            self.app.full_screen = false;
            return;
        };
        m.full = !m.full;
        m.window.set_fullscreen(m.full.then_some(Fullscreen::Borderless(None)));
        self.app.full_screen = m.full;
        self.dirty = true;
    }

    fn listen(&mut self) {
        let all = keys::everywhere(&self.app.set);
        let no = match &mut self.x {
            Some(x) => x.listen(&all),
            None => all.iter().map(|k| k.0).collect(),
        };
        if let Some(n) = no.first() {
            let why = if self.x.is_some() { t("Another app already has these keys") } else { t("This desktop doesn't let Yield listen for keys everywhere") };
            self.app.key_problem = Some((*n, why.into()));
        }
    }

    /// Tells the desktop what's playing.
    fn show_media(&mut self, song: bool) {
        let app = &self.app;
        let mut now = desktop::Now {
            position: app.position(),
            at: Some(Instant::now()),
            speed: app.set.speed,
            playing: app.playing() || app.now_loading(),
            shuffle: app.now_shuffle(),
            repeat: app.now_repeat(),
            volume: app.now_volume(),
            mini: app.mini,
            length: app.now_length(),
            ..Default::default()
        };
        if let Some(s) = &app.now_song() {
            let key = id(s.key());
            (now.key, now.title, now.artist, now.album) = (Some(key), s.title.clone(), s.artist.clone(), s.album.clone());
            let cover = links::cover(s);
            now.cover = cover.clone().filter(|c| c.starts_with("http"));
            if self.now.key == Some(key) && now.cover.is_none() {
                now.cover = self.now.cover.clone();
            }
            if let Some(file) = cover.filter(|c| song && !c.starts_with("http")) {
                // The cover inside a music file: read on the side, and shown if it's still that song by then.
                app::spawn(move || {
                    let bytes = images::bytes(&file).filter(|b| !b.is_empty())?;
                    let dir = crate::store::LOCAL.join("playing");
                    let _ = std::fs::remove_dir_all(&dir);
                    std::fs::create_dir_all(&dir).ok()?;
                    let to = dir.join(format!("{key:016x}"));
                    std::fs::write(&to, bytes).ok()?;
                    Some(to.to_string_lossy().into_owned())
                }, move |app, at| {
                    *COVER.lock().unwrap() = at.map(|at| (key, at));
                    app.actions.push(WindowAction::State);
                });
            }
            if let Some((k, at)) = &*COVER.lock().unwrap() {
                if *k == key {
                    now.cover = Some(at.clone());
                }
            }
        }
        if song {
            if let Some(m) = &self.main {
                m.window.set_title(&self.title());
            }
        }
        self.now = now.clone();
        let _ = self.desktop.send(now);
    }

    // ------------------------------------------------------------ the miniplayer

    fn open_mini(&mut self, events: &ActiveEventLoop) {
        let set = &self.app.set;
        let monitor = events.primary_monitor().or_else(|| events.available_monitors().next());
        let k = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
        let least = mini::least(set.mini_style == "small");
        let (w, h) = ((set.mini_width.clamp(least.0, mini::MOST.0) * k) as i32, (set.mini_height.clamp(least.1, mini::MOST.1) * k) as i32);
        let all = Self::screens(events);
        let area = monitor.map_or([0, 0, 1280, 720], |m| [m.position().x, m.position().y, m.position().x + m.size().width as i32, m.position().y + m.size().height as i32]);
        let area = self.x.as_ref().map_or(area, |x| x.free(area));
        let gap = (14.0 * k) as i32;
        let mut at = (area[2] - w - gap, area[3] - h - gap);
        if let (Some(x), Some(y)) = (set.mini_left, set.mini_top) {
            let (x, y) = ((x * k) as i32, (y * k) as i32);
            if all.iter().any(|s| x < s[2] && x + w > s[0] && y < s[3] && y + h > s[1]) {
                at = (x, y);
            }
        }
        // Its shape is its own: what isn't drawn on can be seen through.
        let bar = set.mini_taskbar;
        let a = self.usual()
            .with_title(format!("Yield · {}", t("Miniplayer")))
            .with_position(PhysicalPosition::new(at.0, at.1))
            .with_inner_size(PhysicalSize::new(w as u32, h as u32))
            .with_active(false)
            .with_window_level(if set.mini_on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal })
            .with_x11_window_type(vec![if bar { WindowType::Normal } else { WindowType::Utility }]);
        match events.create_window(a) {
            Ok(w0) => {
                self.mini = Some(MiniWindow {
                    surface: None,
                    window: Rc::new(w0),
                    ui: Ui::new(self.ui.g.twin()),
                    state: Mini::default(),
                    dirty: true,
                    inside: false,
                    passing: false,
                    held: false,
                    busy: None,
                    moved: false,
                    edge: None,
                    size: None,
                    place: [at.0, at.1, w, h],
                    placed: Instant::now(),
                    wake: None,
                    look_at: Instant::now(),
                    in_taskbar: bar,
                    cursor: Cursor::Arrow,
                });
            }
            Err(e) => {
                crate::store::log(&format!("the miniplayer: {e}"));
                self.app.mini = false;
            }
        }
    }

    /// The screen the miniplayer is on, without what panels take.
    fn mini_area(&self, events: &ActiveEventLoop) -> [i32; 4] {
        let p = self.mini.as_ref().map_or([0; 4], |m| m.place);
        let mid = (p[0] + p[2] / 2, p[1] + p[3] / 2);
        let away = |s: &[i32; 4]| (s[0] - mid.0).max(mid.0 - s[2]).max(0) + (s[1] - mid.1).max(mid.1 - s[3]).max(0);
        let s = Self::screens(events).into_iter().min_by_key(away).unwrap_or([0, 0, 1280, 720]);
        self.x.as_ref().map_or(s, |x| x.free(s))
    }

    /// Opens or closes it as the app says, and draws it when it has to be. True if another frame is wanted.
    fn frame_mini(&mut self, events: &ActiveEventLoop) -> bool {
        if !self.app.mini {
            self.app.mini_by_itself = false;
            (self.mini, self.menu) = (None, None);
        }
        if std::mem::take(&mut self.app.mini_changed) {
            if let Some(m) = &mut self.mini {
                m.dirty = true;
                m.window.set_window_level(if self.app.set.mini_on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
                if m.in_taskbar != self.app.set.mini_taskbar {
                    self.mini = None; // that's decided when it opens
                }
            }
        }
        if self.app.mini && self.mini.is_none() && self.ui.g.wake() {
            self.open_mini(events);
        }
        if self.mini.as_ref().is_none_or(|m| !m.dirty) {
            return false;
        }
        let area = self.mini_area(events);
        let window = self.mini.as_ref().unwrap().window.clone();
        if self.mini.as_ref().unwrap().surface.is_none() {
            let s = self.screen(&window, false, true).map(|s| self.ui.g.surface(s));
            self.mini.as_mut().unwrap().surface = s;
        }
        let (app, m) = (&mut self.app, self.mini.as_mut().unwrap());
        m.dirty = false;
        let scale = window.scale_factor() as f32;
        m.fit(app, scale as f64, area);
        let Some(surface) = m.surface.as_mut() else { return false };
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let ok = m.ui.g.begin(surface, w, h, scale).is_ok();
        if ok {
            m.ui.g.clear(Color::default());
            m.ui.begin(w as f32 / scale, h as f32 / scale);
            mini::draw(app, &mut m.ui, &mut m.state);
            m.ui.end();
        }
        if !(ok && m.ui.g.end(surface)) {
            m.surface = None; // made again the next time round
            (m.dirty, m.wake) = (false, Some(Instant::now() + Duration::from_millis(500)));
            return false;
        }
        if m.edge.is_none() {
            show_cursor(&window, if m.ui.cursor == Cursor::Hand { Cursor::Hand } else { Cursor::Arrow }, &mut m.cursor);
        }
        m.dirty |= m.ui.busy;
        m.wake = m.ui.soon.map(|s| Instant::now() + Duration::from_secs_f64(s.clamp(0.0, 60.0)));
        m.dirty
    }

    /// A few times a second: whether the pointer is on it, whether clicks go through it, and whether it was let go.
    fn look_at_mini(&mut self, events: &ActiveEventLoop) {
        let area = self.mini_area(events);
        let Some(m) = &mut self.mini else { return };
        let app = &mut self.app;
        m.look_at = Instant::now() + Duration::from_millis(120);
        let p = self.x.as_ref().filter(|_| self.on_x).and_then(|x| x.pointer());
        let pass = match app.set.mini_clicks.as_str() {
            "always" => true,
            "games" => self.x.as_ref().is_some_and(|x| x.full_screen_in_front()),
            _ => false,
        };
        // (While clicks go through, nobody tells it about the pointer.)
        let r = m.place;
        let over = if m.passing || pass { p.as_ref().is_some_and(|p| p.at.0 >= r[0] && p.at.0 < r[0] + r[2] && p.at.1 >= r[1] && p.at.1 < r[1] + r[3]) } else { m.inside };
        if !over {
            m.held = false;
        } else if pass && p.as_ref().is_some_and(|p| p.ctrl) {
            m.held = true;
        }
        let passing = pass && !m.held;
        if passing != m.passing {
            m.passing = passing;
            let _ = m.window.set_cursor_hittest(!passing);
        }
        let (ghost, here) = (passing && over, over && !passing);
        if ghost != m.state.ghost {
            (m.state.ghost, m.dirty) = (ghost, true);
        }
        if here != m.state.over {
            (m.state.over, m.dirty) = (here, true);
            if !here {
                m.ui.mouse_move(-1.0, -1.0);
            }
        }
        if m.busy.is_some_and(|t| t.elapsed() > Duration::from_millis(220)) && p.is_none_or(|p| !p.left) {
            m.busy = None;
            m.settle(app, area);
        }
        m.dirty |= app.playing() || app.now_loading() || m.wake.take_if(|w| *w <= Instant::now()).is_some();
    }

    fn on_mini(&mut self, events: &ActiveEventLoop, e: WindowEvent) {
        let Some(m) = &mut self.mini else { return };
        let app = &mut self.app;
        let scale = m.window.scale_factor();
        match e {
            WindowEvent::CloseRequested => {
                app.mini = false;
                return;
            }
            WindowEvent::Moved(p) => {
                // What comes back right after it was told where to go is only the answer.
                if (p.x, p.y) != (m.place[0], m.place[1]) && (m.busy.is_some() || m.placed.elapsed() > Duration::from_millis(500)) {
                    (m.place[0], m.place[1]) = (p.x, p.y);
                    (m.busy, m.moved) = (Some(Instant::now()), true);
                }
                return;
            }
            WindowEvent::Resized(s) => {
                if m.busy.is_some() {
                    (m.place[2], m.place[3]) = (s.width as i32, s.height as i32);
                    m.busy = Some(Instant::now());
                }
            }
            WindowEvent::CursorEntered { .. } => m.inside = true,
            WindowEvent::CursorLeft { .. } => {
                (m.inside, m.edge) = (false, None);
                if !m.ui.is_down {
                    m.ui.mouse_move(-1.0, -1.0);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = ((position.x / scale) as f32, (position.y / scale) as f32);
                let s = m.window.inner_size().to_logical::<f32>(scale);
                let now = if m.ui.is_down { None } else { edge(at, s.width, s.height, 8.0) };
                if now != m.edge {
                    m.edge = now;
                    m.window.set_cursor(now.map_or(CursorIcon::Default, CursorIcon::from));
                    m.cursor = Cursor::Hidden;
                }
                m.inside = true;
                m.ui.mouse_move(at.0, at.1);
            }
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => {
                    let at = m.ui.mouse;
                    let near = self.last_click.is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(450) && (p.0 - at.0).abs() + (p.1 - at.1).abs() < 8.0);
                    self.last_click = if near { None } else { Some((Instant::now(), at)) };
                    if let Some(d) = m.edge {
                        m.busy = m.window.drag_resize_window(d).is_ok().then(Instant::now);
                    } else if m.ui.on_control() {
                        m.ui.mouse_down(near);
                    } else if near && m.state.cover.has(at.0, at.1) {
                        app.toggle_play();
                    } else {
                        // Dragged by anything that isn't a button.
                        let _ = m.window.drag_window();
                    }
                }
                (MouseButton::Left, ElementState::Released) => m.ui.mouse_up(),
                (MouseButton::Right, ElementState::Released) => return self.open_menu(events),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / scale / 40.0) as f32,
                };
                if y != 0.0 {
                    app.set_volume(((app.now_volume() + (y.signum() * y.abs().min(1.0)) as f64 * 0.05) * 100.0).round() / 100.0);
                    m.state.note = Some((crate::lang::tf("Volume {0}%", &[&((app.now_volume() * 100.0).round() as i32)]), m.ui.now + 1.1));
                }
            }
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } => {}
            _ => return,
        }
        m.dirty = true;
    }

    // ------------------------------------------------------------ its menu

    fn open_menu(&mut self, events: &ActiveEventLoop) {
        let Some(m) = &self.mini else { return };
        let scale = m.window.scale_factor();
        let at = self.x.as_ref().filter(|_| self.on_x).and_then(|x| x.pointer()).map_or((m.place[0], m.place[1]), |p| p.at);
        let area = self.mini_area(events);
        let mut ui = Ui::new(self.ui.g.twin());
        let items = mini::menu(&self.app);
        let wide = items.iter().map(|i| ui.g.measure(i.1, &Font::new(13.0, 500), 0.0).0).fold(160.0, f32::max) + 2.0 * (MENU_PAD + 14.0) + 2.0 * MENU_EDGE;
        let high = items.iter().map(|i| if i.0 == 0 { 9.0 } else { MENU_ROW }).sum::<f32>() + 2.0 * (MENU_PAD + MENU_EDGE);
        let (w, h) = ((wide as f64 * scale).ceil() as i32, (high as f64 * scale).ceil() as i32);
        let out = (MENU_EDGE as f64 * scale) as i32;
        let x = (at.0 - out).min(area[2] - w + out).max(area[0] - out);
        let y = if at.1 + h - 2 * out > area[3] { at.1 - h + out } else { at.1 - out };
        let a = self.usual()
            .with_title("Yield")
            .with_position(PhysicalPosition::new(x, y))
            .with_inner_size(PhysicalSize::new(w as u32, h as u32))
            .with_window_level(WindowLevel::AlwaysOnTop)
            // Nobody else arranges it: it's over everything, also over a miniplayer that stays on top.
            .with_override_redirect(self.on_x)
            .with_x11_window_type(vec![WindowType::PopupMenu]);
        if let Ok(window) = events.create_window(a) {
            match (&self.x, number(&window)) {
                (Some(x), Some(n)) if self.on_x => x.focus(n),
                _ => window.focus_window(),
            }
            self.menu = Some(PopUp { surface: None, cut: self.cut(&window), window: Rc::new(window), ui, items, pick: None, dirty: true, since: Instant::now(), done: None });
        }
    }

    fn frame_menu(&mut self) -> bool {
        if let Some(n) = self.menu.as_ref().and_then(|m| m.done) {
            self.menu = None;
            mini::picked(&mut self.app, n);
            if let Some(m) = &mut self.mini {
                m.dirty = true;
            }
            self.dirty = true;
        }
        let Some(m) = &self.menu else { return false };
        if !m.dirty {
            return false;
        }
        let window = m.window.clone();
        if m.surface.is_none() {
            let s = self.screen(&window, false, false).map(|s| self.ui.g.surface(s));
            self.menu.as_mut().unwrap().surface = s;
        }
        let (app, m) = (&mut self.app, self.menu.as_mut().unwrap());
        m.dirty = false;
        let Some(surface) = m.surface.as_mut() else { return false };
        let (size, scale) = (window.inner_size(), window.scale_factor() as f32);
        let (w, h) = (size.width.max(1), size.height.max(1));
        if m.ui.g.begin(surface, w, h, scale).is_err() {
            self.menu = None;
            return false;
        }
        m.ui.g.clear(Color::default());
        m.ui.begin(w as f32 / scale, h as f32 / scale);
        m.done = draw_menu(app, &mut m.ui, &m.items, &mut m.pick);
        m.ui.end();
        m.ui.g.end(surface);
        if let Some(c) = &mut m.cut {
            let out = (MENU_EDGE * scale).round() as i32;
            if c.needed() { c.round([out, out, w as i32 - 2 * out, h as i32 - 2 * out], 12.0 * scale) } else { c.whole() }
        }
        m.dirty = m.ui.busy || m.done.is_some();
        m.dirty
    }

    fn on_menu(&mut self, e: WindowEvent) {
        let Some(m) = &mut self.menu else { return };
        let scale = m.window.scale_factor();
        match e {
            WindowEvent::CloseRequested => m.done = Some(0),
            WindowEvent::Focused(false) if m.since.elapsed() > Duration::from_millis(250) => m.done = Some(0),
            WindowEvent::CursorMoved { position, .. } => m.ui.mouse_move((position.x / scale) as f32, (position.y / scale) as f32),
            WindowEvent::CursorLeft { .. } => m.ui.mouse_move(-1.0, -1.0),
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => m.ui.mouse_down(false),
            WindowEvent::MouseInput { state: ElementState::Released, .. } => m.ui.mouse_up(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => match key_of(vk(&event)) {
                Some(Key::Escape) => m.done = Some(0),
                Some(key) => m.ui.keys.push(Press { key, ctrl: false, alt: false, shift: false }),
                None => {}
            },
            _ => {}
        }
        m.dirty = true;
    }

    /// Everything is over: what's worth keeping is saved, and an update that's ready goes in.
    fn leave(&mut self) {
        self.place();
        self.app.shut_down();
        desktop::take_back();
        if let Err(e) = crate::update::put_in() {
            crate::store::log(&format!("update: couldn't put it in: {e}"));
        }
        end();
    }
}

/// Everything is saved by now; what other threads are in the middle of doesn't matter.
fn end() -> ! {
    unsafe { libc::_exit(0) }
}

const MENU_EDGE: f32 = 18.0;
const MENU_PAD: f32 = 6.0;
const MENU_ROW: f32 = 31.0;

/// Returns the number picked, if one was.
fn draw_menu(app: &mut App, ui: &mut Ui, items: &[(u32, &'static str)], pick: &mut Option<usize>) -> Option<u32> {
    let light = app.is_light();
    let accent = app.accent(light);
    ui.p = crate::look::palette(app.set.halftone(), light, accent);
    ui.dark = crate::look::palette(app.set.halftone(), false, accent);
    let p = ui.p;
    let all = rect(MENU_EDGE, MENU_EDGE, ui.w - 2.0 * MENU_EDGE, ui.h - 2.0 * MENU_EDGE);
    if ui.is_new(id("menu in")) {
        ui.launch(id("menu in"), 0.0, 1.0, 130.0);
    }
    let v = ui.glide(id("menu in"), 1.0, 130.0);
    ui.g.shadow(all.inset(2.0), 12.0, 16.0, 4.0, 0.45 * v);
    ui.g.push_round(all, 12.0, v);
    ui.g.fill(all, 0.0, Color::hex(if light { 0xFFF6F6F7 } else { 0xFF1B1B1E }));
    let real: Vec<usize> = (0..items.len()).filter(|i| items[*i].0 != 0).collect();
    let mut got = None;
    for k in std::mem::take(&mut ui.keys) {
        let at = pick.and_then(|p| real.iter().position(|r| *r == p));
        match k.key {
            Key::Down => *pick = Some(real[at.map_or(0, |n| (n + 1) % real.len())]),
            Key::Up => *pick = Some(real[at.map_or(real.len() - 1, |n| (n + real.len() - 1) % real.len())]),
            Key::Enter => got = pick.map(|p| items[p].0),
            _ => {}
        }
    }
    let mut y = all.y + MENU_PAD;
    for (i, (n, words)) in items.iter().enumerate() {
        if *n == 0 {
            ui.g.fill(rect(all.x + 14.0, y + 4.0, all.w - 28.0, 1.0), 0.0, p.divider);
            y += 9.0;
            continue;
        }
        let b = rect(all.x + MENU_PAD, y, all.w - 2.0 * MENU_PAD, MENU_ROW);
        let k = id(("mini menu", i));
        let on = ui.press(k, b);
        if on.hover {
            *pick = Some(i);
        }
        let h = ui.glide(k, if *pick == Some(i) { 1.0 } else { 0.0 }, 110.0);
        ui.g.fill(b, 8.0, p.hover.fade(h));
        ui.g.text_mid(words, rect(b.x + 14.0, b.y, b.w - 20.0, b.h), &Font::new(13.0, 500), p.subtle.mix(p.text, 0.55 + 0.45 * h));
        if on.clicked {
            got = Some(*n);
        }
        y += MENU_ROW;
    }
    ui.g.edge(all, 12.0, 1.0, p.divider);
    ui.g.pop_layer();
    got
}

impl MiniWindow {
    /// Makes the window as large as what's in it, a little more each frame. It grows away from the edges of the screen
    /// it's near.
    fn fit(&mut self, app: &App, k: f64, area: [i32; 4]) {
        let least = mini::least(app.set.mini_style == "small");
        let want = (app.set.mini_width.clamp(least.0, mini::MOST.0), app.set.mini_height.clamp(least.1, mini::MOST.1));
        if self.busy.is_some() {
            return;
        }
        let (w, h) = self.size.unwrap_or(want);
        let by = 1.0 - (-(self.ui.dt as f64).clamp(0.004, 0.05) * 13.0).exp();
        let near = |a: f64, b: f64| if (b - a).abs() < 0.6 { b } else { a + (b - a) * by };
        let size = (near(w, want.0), near(h, want.1));
        self.dirty |= size != want;
        self.size = Some(size);
        self.state.room = self.state.want;
        let (w, h) = ((size.0 * k).round() as i32, ((size.1 + self.state.room as f64) * k).round() as i32);
        let [l, t, ww, hh] = self.place;
        if (ww, hh) != (w, h) {
            let place = |from: i32, to: i32, long: i32, start: i32, end: i32| {
                let at = if from + to > start + end { to - long } else { from };
                // On the screen, if it fits there.
                if end - start > long { at.clamp(start, end - long) } else { at }
            };
            self.go([place(l, l + ww, w, area[0], area[2]), place(t, t + hh, h, area[1], area[3]), w, h]);
            let room = self.state.room as f64;
            self.window.set_min_inner_size(Some(PhysicalSize::new((least.0 * k) as u32, ((least.1 + room) * k) as u32)));
            self.window.set_max_inner_size(Some(PhysicalSize::new((mini::MOST.0 * k) as u32, ((mini::MOST.1 + 600.0) * k) as u32)));
        }
        let now = self.window.inner_size();
        if (now.width as i32, now.height as i32) != (w, h) {
            // (The window's own answer comes a moment later.)
            self.dirty = true;
            let _ = self.window.request_inner_size(PhysicalSize::new(w as u32, h as u32));
        }
    }

    fn go(&mut self, to: [i32; 4]) {
        if (to[0], to[1]) != (self.place[0], self.place[1]) {
            self.window.set_outer_position(PhysicalPosition::new(to[0], to[1]));
        }
        if (to[2], to[3]) != (self.place[2], self.place[3]) {
            let _ = self.window.request_inner_size(PhysicalSize::new(to[2] as u32, to[3] as u32));
        }
        (self.place, self.placed) = (to, Instant::now());
    }

    /// Let go near an edge of the screen, it goes up to it.
    fn settle(&mut self, app: &mut App, a: [i32; 4]) {
        let k = self.window.scale_factor();
        let [l, t, w, h] = self.place;
        if app.set.mini_snap && self.moved {
            let (near, gap) = ((38.0 * k) as i32, (14.0 * k) as i32);
            let place = |from: i32, to: i32, start: i32, end: i32| if (from - start).abs() < near || from < start { start + gap } else if (end - to).abs() < near || to > end { end - gap - (to - from) } else { from };
            self.go([place(l, l + w, a[0], a[2]), place(t, t + h, a[1], a[3]), w, h]);
        }
        self.moved = false;
        let [l, t, w, h] = self.place.map(|v| v as f64 / k);
        (app.set.mini_left, app.set.mini_top) = (Some(l), Some(t));
        (app.set.mini_width, app.set.mini_height) = (w, h - self.state.room as f64);
        self.size = Some((app.set.mini_width, app.set.mini_height));
        self.dirty = true;
        app.save_settings();
    }
}

impl ApplicationHandler<Say> for Yield {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if !std::mem::replace(&mut self.started, true) {
            self.on_x = events.is_x11();
            if !self.hidden {
                self.open_main(events);
            }
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, _: StartCause) {
        let now = Instant::now();
        if self.tick_at <= now {
            self.tick_at = now + Duration::from_millis(250);
            self.app.tick();
            self.trim |= self.care.look(self.app.playing(), (self.app.goes_on(), self.hidden, self.mini.is_some()));
            if self.trim && !self.dirty && !self.ui.busy && self.mini.as_ref().is_none_or(|m| !m.dirty) {
                self.trim = false;
                self.ui.g.calm();
            }
            // The line under the song moves on.
            self.dirty |= self.main.is_some() && (self.app.playing() || self.app.notice.is_some());
            let small = self.main.as_ref().is_some_and(|m| m.window.is_minimized() == Some(true));
            if small != std::mem::replace(&mut self.small, small) {
                if small { self.away() } else { self.back() }
            }
            // Windows can be seen through now, or can't any more.
            if self.x.as_ref().is_some_and(|x| x.look()) {
                self.dirty = true;
                if let Some(m) = &mut self.mini {
                    m.dirty = true;
                }
            }
        }
        // Clicked somewhere else: the menu goes. (Nobody says so: it has to look, while it's open.)
        let outside = self.menu.as_ref().is_some_and(|m| m.since.elapsed() > Duration::from_millis(150) && m.ui.mouse.0 < 0.0);
        if outside && self.x.as_ref().and_then(|x| x.pointer()).is_some_and(|p| p.any) {
            self.menu = None;
        }
        if self.soon.take_if(|t| *t <= now).is_some() {
            self.dirty = true;
        }
        if self.mini.as_ref().is_some_and(|m| m.look_at <= now) {
            self.look_at_mini(events);
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, s: Say) {
        match s {
            Say::Tasks => if self.app.run_tasks() {
                // (A cover may have come: the miniplayer shows it too, and nothing else tells it while the music is paused.)
                self.dirty = true;
                self.mini.iter_mut().for_each(|m| m.dirty = true);
            },
            Say::Show => self.show(events),
            Say::Shortcut(n) => {
                if let Some(a) = keys::ALL.get(n) {
                    self.app.run_action(a.id);
                    self.dirty = true;
                }
            }
            Say::Quit => events.exit(),
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, w: WindowId, e: WindowEvent) {
        if self.main.as_ref().is_some_and(|m| m.window.id() == w) {
            self.on_main(events, e);
        } else if self.mini.as_ref().is_some_and(|m| m.window.id() == w) {
            self.on_mini(events, e);
        } else if self.menu.as_ref().is_some_and(|m| m.window.id() == w) {
            self.on_menu(e);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if !self.dropped.is_empty() {
            let files = std::mem::take(&mut self.dropped);
            self.app.take_files(files);
            self.dirty = true;
        }
        let more = self.frame();
        self.act(events);
        let more = more | self.frame_mini(events) | self.frame_menu();
        // While something moves, frames follow each other (the screen sets the pace); otherwise it sleeps.
        let now = Instant::now();
        let mini = self.mini.as_ref().map(|m| m.look_at.min(m.wake.unwrap_or(m.look_at)));
        let paced = self.on_x && self.card.is_some() && self.unseen.is_none() && self.main.is_some() && self.dirty;
        let next = if more { Some(now + Duration::from_millis(if paced { 0 } else { 8 })) } else { None };
        let menu = self.menu.as_ref().map(|_| now + Duration::from_millis(30));
        let first = [Some(self.tick_at), self.soon, mini, menu, self.unseen, next].into_iter().flatten().min().unwrap_or(self.tick_at);
        events.set_control_flow(if first <= now { ControlFlow::Poll } else { ControlFlow::WaitUntil(first) });
    }
}
