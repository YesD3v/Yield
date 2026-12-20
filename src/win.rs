// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The window, the tray icon, the keyboard, Windows' media controls, and pictures of the screens for tests.

use crate::app::{self, App, Overlay, Repeat, View, WindowAction};
use crate::gfx::{self, Gfx, Surface};
use crate::lang::t;
use crate::images;
use crate::keys::{self, Chord};
use crate::links;
use crate::mini::{self, Mini};
use crate::screens::{self, Stage};
use crate::tray::{self, Tray};
use crate::ui::{Cursor, Key, Press, Ui};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::{AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode as RepeatMode, MediaPlaybackStatus, ShuffleEnabledChangeRequestedEventArgs, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const WM_TASKS: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_SHOW: u32 = WM_APP + 3;
const TICK: usize = 1;
const SOON: usize = 2;

static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);

struct Window {
    app: App,
    ui: Ui,
    stage: Stage,
    surface: Option<Surface>,
    media: Option<SystemMediaTransportControls>,
    hidden: bool,
    last_click: Option<(Instant, (f32, f32))>,
    dirty: bool,
    before_full: Option<(WINDOWPLACEMENT, i32)>,
    taskbar: Taskbar,
    mini: Option<MiniWindow>,
    tray: Option<TrayWindow>,
}

/// The tray icon's menu, while it's open.
struct TrayWindow {
    hwnd: HWND,
    ui: Ui,
    surface: Option<Surface>,
    state: Tray,
    dirty: bool,
    /// How solid it is, 0..1, and since when it's been open.
    solid: f32,
    since: Instant,
}

struct MiniWindow {
    hwnd: HWND,
    ui: Ui,
    surface: Option<Surface>,
    state: Mini,
    dirty: bool,
    /// How solid it is now, of 255.
    solid: f32,
    layered: bool,
    passing: bool,
    held: bool,
    ghost: bool,
    moved: bool,
    /// When it wants to be drawn again by itself.
    wake: Option<Instant>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
    static TOLD: RefCell<Option<windows::UI::Notifications::ToastNotification>> = const { RefCell::new(None) };
}

fn main_window() -> HWND {
    HWND(HWND_MAIN.load(Ordering::Relaxed) as _)
}

// ---------------------------------------------------------------- small things from Windows

pub fn windows_is_light() -> bool {
    use windows::Win32::System::Registry::*;
    let (mut v, mut n) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut n)) == ERROR_SUCCESS && v == 1 }
}

/// What Windows speaks: "de", "fr"...
pub fn language() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).split('-').next().unwrap_or("en").to_string()
}

/// The PC's country: "us", "fr"...
pub fn region() -> String {
    let mut buf = [0u16; 16];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut buf) };
    let s = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).to_lowercase();
    if s.len() == 2 { s } else { "us".into() }
}

pub fn open(what: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
}

pub fn copy(text: &str) {
    unsafe {
        if OpenClipboard(Some(main_window())).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let chars: Vec<u16> = text.encode_utf16().chain([0]).collect();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, chars.len() * 2) {
            let p = GlobalLock(m) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(chars.as_ptr(), p, chars.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(13, Some(HANDLE(m.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

fn pasted() -> Option<String> {
    unsafe {
        OpenClipboard(Some(main_window())).ok()?;
        let text = GetClipboardData(13).ok().and_then(|h| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if p.is_null() {
                return None;
            }
            let s = PCWSTR(p).to_string().ok();
            let _ = GlobalUnlock(HGLOBAL(h.0));
            s
        });
        let _ = CloseClipboard();
        text
    }
}

/// Music to add: files, or a whole folder.
fn pick_music(owner: HWND, folder: bool) -> Vec<String> {
    let ask = || -> windows::core::Result<Vec<String>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | if folder { FOS_PICKFOLDERS } else { FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST })?;
            if !folder {
                let kinds = [windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC { pszName: w!("Music"), pszSpec: w!("*.mp3;*.m4a;*.aac;*.flac;*.wav;*.ogg") }];
                d.SetFileTypes(&kinds)?;
            }
            d.Show(Some(owner))?;
            let all = d.GetResults()?;
            (0..all.GetCount()?).map(|i| {
                let p = all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                Ok(s)
            }).collect()
        }
    };
    ask().unwrap_or_default()
}

fn pick_picture(owner: HWND) -> Option<String> {
    let mut file = [0u16; 1024];
    let filter: Vec<u16> = "Pictures\0*.jpg;*.jpeg;*.png;*.webp;*.bmp\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: 1024,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe { GetOpenFileNameW(&mut o).as_bool().then(|| PCWSTR(file.as_ptr()).to_string().ok()).flatten() }
}

// ---------------------------------------------------------------- pictures for tests

/// Draws a screen without a window and saves it. `steps` is what to do first, one after the other.
pub fn shot(path: &str, w: u32, h: u32, scale: f32, steps: &[String]) {
    let mut app = App::new();
    let mut ui = Ui::new(Gfx::new().expect("graphics"));
    let mut stage = Stage::default();
    let mut frames = |app: &mut App, ui: &mut Ui, stage: &mut Stage, most: Duration| {
        let since = Instant::now();
        let mut quiet = 0;
        let mut last = None;
        while since.elapsed() < most && quiet < 45 {
            app.run_tasks();
            app.tick();
            ui.begin(w as f32 / scale, h as f32 / scale);
            last = Some(render(app, ui, stage, w, h, scale));
            let waits = app::RUNNING.load(Ordering::SeqCst) > 0 || app.images.pending > 0;
            quiet = if waits { 0 } else { quiet + 1 };
            std::thread::sleep(Duration::from_millis(12));
        }
        last
    };
    let mut last = frames(&mut app, &mut ui, &mut stage, Duration::from_secs(25));
    for s in steps {
        let (what, with) = s.split_once('=').unwrap_or((s, ""));
        match what {
            // In the middle of a movement, this many milliseconds after the step before.
            "soon" => {
                last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(with.parse().unwrap_or(60))).or(last);
                break;
            }
            "library" => app.go(View::Library),
            "explore" => app.go(View::Explore),
            "liked" => app.go(View::Liked),
            "artist" => app.go(View::NamedArtist(with.into())),
            "album" => {
                let (a, b) = with.split_once('|').unwrap_or((with, ""));
                app.go(View::Named(a.into(), b.into()));
            }
            "link" => {
                app.import.set(with);
                app.import();
            }
            "playlist" => {
                if let Some(p) = app.playlists.iter().find(|p| p.name.contains(with)).map(|p| p.id.clone()) {
                    app.go(View::Mine(p));
                }
            }
            "search" => {
                app.open_search();
                app.search.edit.set(with);
                app.search_changed();
            }
            "settings" => {
                app.overlay = Overlay::Settings;
                app.settings_page = if with.is_empty() { "playback".into() } else { with.into() };
            }
            "cinema" => app.cinema = true,
            "queue" => (app.set.show_queue, app.set.show_lyrics) = (true, false),
            "lyrics" => (app.set.show_queue, app.set.show_lyrics) = (false, true),
            "at" => app.seek(with.parse().unwrap_or(0.0)),
            "look" => {
                app.set.look = with.into();
                app.reload_look();
            }
            "light" => app.set.light_mode = "light".into(),
            "releases" => app.go(View::Releases),
            "scroll" => {
                // How far down the topmost thing under the mouse goes, at once.
                ui.turn_wheel(0.0, with.parse().unwrap_or(0.0));
            }
            "not" => {
                if let Some(i) = app.home.sections.iter().flat_map(|s| &s.items).find(|i| i.title == with).cloned() {
                    if let Some(app::Item::More(_, _, f)) = app.not_tile(&i) {
                        if let Some(app::Item::Do(_, _, act)) = f(&mut app).into_iter().next() {
                            act(&mut app);
                        }
                    }
                }
            }
            "review" => {
                let name = with.to_string();
                let songs = app.every_song().into_iter().filter(|s| s.spotify_id.is_some()).take(6).collect();
                app.check_songs(name, songs, false);
            }
            "overlay" => app.overlay = if with == "review" { Overlay::Review } else { Overlay::Wrong },
            "move" => app.move_storage((with != "back").then(|| with.into())),
            "theme" => app.theme_edit = Some(app::ThemeEdit { main: [210.0, 0.7, 0.9], second: [280.0, 0.5, 0.3], ..Default::default() }),
            "sort" => app.library_filter = with.parse().unwrap_or(0),
            "pretend" => app.pretend = true,
            "busy" => { app.working(with); }
            "done" => app.done(with),
            "bad" => app.fail(with, "a test"),
            "update" => app.pretend_update(with),
            "panel" => (app.cinema_look, app.cinema_sound) = (true, with == "sound"),
            "sound" => app.sound_open = with != "off",
            "style" => {
                crate::sound::set_style(&mut app.set, with);
                app.apply_sound();
            }
            "orbit" => app.set.orbit = true,
            "closed" => (app.set.show_queue, app.set.show_lyrics) = (false, false),
            "words" => (app.lyrics, app.lyrics_busy) = (vec![], with == "late"),
            "mix" => app.go(View::Mix(with.into())),
            "stats" => app.set.show_stats = true,
            "menu" => {
                if let Some(s) = app.current.clone() {
                    let items = app.song_menu(&s, None);
                    app.show_menu((300.0, 300.0), items);
                }
            }
            "wide" => app.set.sidebar_collapsed = false,
            "mouse" => {
                let (x, y) = with.split_once(',').unwrap_or(("0", "0"));
                ui.mouse_move(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
            }
            "click" => {
                ui.mouse_down(false);
                ui.mouse_up();
            }
            "right" => ui.right_click(),
            "wheel" => ui.turn_wheel(0.0, with.parse().unwrap_or(0.0)),
            _ => eprintln!("what's {what}?"),
        }
        if steps.last().is_some_and(|l| l.starts_with("soon=")) && std::ptr::eq(s, &steps[steps.len() - 2]) {
            continue;
        }
        last = frames(&mut app, &mut ui, &mut stage, Duration::from_secs(25)).or(last);
    }
    if let Some(p) = last {
        gfx::save_png(&p, path).expect("a picture");
    }
}

/// The miniplayer, as a picture.
pub fn shot_mini(path: &str, w: u32, h: u32, steps: &[String]) {
    let mut app = App::new();
    app.mini = true;
    app.set.mini_lyrics = steps.iter().any(|s| s == "lyrics");
    if let Some(b) = steps.iter().find_map(|s| s.strip_prefix("back=")) {
        app.set.mini_back = b.into();
    }
    let mut ui = Ui::new(Gfx::new().expect("graphics"));
    let mut m = Mini { over: steps.iter().any(|s| s == "over"), ..Default::default() };
    let since = Instant::now();
    let mut quiet = 0;
    let mut last = None;
    while since.elapsed() < Duration::from_secs(20) && quiet < 45 {
        app.run_tasks();
        ui.begin(w as f32, h as f32);
        let target = ui.g.shot_begin(w, h, 1.0);
        mini::draw(&mut app, &mut ui, &mut m);
        ui.end();
        last = Some(ui.g.shot_end(target, w, h));
        quiet = if app::RUNNING.load(Ordering::SeqCst) > 0 || app.images.pending > 0 { 0 } else { quiet + 1 };
        std::thread::sleep(Duration::from_millis(12));
    }
    if let Some(p) = last {
        gfx::save_png(&p, path).expect("a picture");
    }
}

fn render(app: &mut App, ui: &mut Ui, stage: &mut Stage, w: u32, h: u32, scale: f32) -> gfx::Pixels {
    let target = ui.g.shot_begin(w, h, scale);
    screens::draw(app, ui, stage);
    ui.end();
    ui.g.shot_end(target, w, h)
}

// ---------------------------------------------------------------- the window

/// Whether another Yield is running.
pub fn is_running() -> bool {
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, if test { w!("Yield test") } else { w!("Yield by YesD3v") }) }.is_ok_and(|h| {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(h) };
        true
    })
}

pub fn run(tray: bool) {
    unsafe {
        // One Yield at a time: a second one shows the first.
        // (A test run opens far off the screen, never in front, and beside a real one.)
        let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
        // (Nor does it stand in the way of a real one starting.)
        let window_name = if test { w!("YieldTest") } else { w!("YieldWindow") };
        let _one = CreateMutexW(None, true, if test { w!("Yield test") } else { w!("Yield by YesD3v") });
        // (Started by itself, after moving the storage: the old one is on its way out.)
        let again = std::env::args().any(|a| a == "--again");
        if !test && !again && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(w!("YieldWindow"), None) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(h), WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let me = GetModuleHandleW(None).unwrap_or_default();
        let icon = LoadIconW(Some(me.into()), PCWSTR(1 as _)).unwrap_or_default();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(on_message),
            hInstance: me.into(),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: window_name,
            ..Default::default()
        };
        RegisterClassExW(&class);
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(on_mini), lpszClassName: w!("YieldMini"), ..class });
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(on_tray), lpszClassName: w!("YieldTray"), ..class });

        let mut app = App::new();
        let dpi = GetDpiForSystem() as f32 / 96.0;
        let (mut x, mut y, mut w, mut h) = (CW_USEDEFAULT, CW_USEDEFAULT, (1280.0 * dpi) as i32, (800.0 * dpi) as i32);
        if let Some([a, b, c, d]) = app.set.window_place.as_deref().and_then(|p| <[f64; 4]>::try_from(p).ok()) {
            let place = RECT { left: (a * dpi as f64) as i32, top: (b * dpi as f64) as i32, right: ((a + c) * dpi as f64) as i32, bottom: ((b + d) * dpi as f64) as i32 };
            // Only where there still is a screen.
            if c > 400.0 && d > 300.0 && !MonitorFromRect(&place, MONITOR_DEFAULTTONULL).is_invalid() {
                (x, y, w, h) = (place.left, place.top, place.right - place.left, place.bottom - place.top);
            }
        }
        if test {
            (x, y, w, h) = (-30000, -30000, 1440, 900);
        }
        let hwnd = CreateWindowExW(if test { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW } else { WS_EX_ACCEPTFILES }, window_name, w!("Yield"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(me.into()), None).expect("a window");
        HWND_MAIN.store(hwnd.0 as isize, Ordering::Relaxed);
        app::set_wake(|| {
            let _ = unsafe { PostMessageW(Some(main_window()), WM_TASKS, WPARAM(0), LPARAM(0)) };
        });
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        let media = media_controls(hwnd);
        let maximized = app.set.window_maximized;
        app.actions.push(WindowAction::Song);
        app.start_updates();
        if std::env::args().any(|a| a == "--play-on") {
            app.toggle_play(); // it was playing when the update went in
        }
        let win = Window { app, ui: Ui::new(Gfx::new().expect("graphics")), stage: Stage::default(), surface: None, media, hidden: tray, last_click: None, dirty: true, before_full: None, taskbar: Taskbar::default(), mini: None, tray: None };
        WINDOW.with(|s| *s.borrow_mut() = Some(win));
        listen_for_keys(hwnd);
        if !test {
            tray_icon(hwnd, icon, true);
        }
        SetTimer(Some(hwnd), TICK, 250, None);
        if test {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else if !tray {
            let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
        }

        let mut m = MSG::default();
        loop {
            // While something moves, frames follow each other (the screen sets the pace); otherwise it sleeps.
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    tray_icon(hwnd, icon, false);
                    // Last of all: an update that's ready goes in, for the next start.
                    if let Err(e) = crate::update::put_in() {
                        crate::store::log(&format!("update: couldn't put it in: {e}"));
                    }
                    // Everything is saved by now; what other threads are in the middle of doesn't matter.
                    // (Not a plain exit: that has every library clean up after itself, and one of them, with sound or
                    // graphics still open, ends the program with a code of its own.)
                    let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
                    return;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let more = frame(hwnd);
            let (mini, tray) = (frame_mini(), frame_tray());
            if !(more || mini || tray) {
                let _ = WaitMessage();
            }
        }
    }
}

/// The message Explorer sends once the window has its button in the taskbar.
fn taskbar_ready() -> u32 {
    static ID: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
    *ID
}

fn tray_again(hwnd: HWND) {
    if std::env::var_os("YIELD_OFFSCREEN").is_none() {
        let icon = unsafe { LoadIconW(GetModuleHandleW(None).ok().map(Into::into), PCWSTR(1 as _)) }.unwrap_or_default();
        tray_icon(hwnd, icon, true);
    }
}

fn tray_icon(hwnd: HWND, icon: HICON, add: bool) {
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, hIcon: icon, ..Default::default() };
    for (a, b) in d.szTip.iter_mut().zip("Yield".encode_utf16()) {
        *a = b;
    }
    unsafe { let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &d); }
}

/// A notification that stays on the screen until it's closed. A click on it opens Yield.
fn tell_running(hwnd: HWND) {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastFailedEventArgs, ToastNotification, ToastNotificationManager};
    let (title, text) = (t("Yesify is still running"), t("It's in the system tray, by the clock. To close it, right-click its icon there and choose Quit."));
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // (Windows keeps a "reminder" up until it's dealt with, if it has a button. This one's is Windows' own, in its words.)
    let xml = format!(r#"<toast scenario="reminder"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><actions><action activationType="system" arguments="dismiss" content=""/></actions><audio silent="true"/></toast>"#, safe(title), safe(text));
    let make = || -> windows::core::Result<ToastNotification> {
        let d = XmlDocument::new()?;
        d.LoadXml(&HSTRING::from(&xml))?;
        ToastNotification::CreateToastNotification(&d)
    };
    let show = || -> windows::core::Result<()> {
        let n = make()?;
        if std::env::var_os("YIELD_OFFSCREEN").is_some() {
            crate::store::log(&format!("(a test) would notify: {xml}"));
            return Ok(());
        }
        // Who it's from: a program without an installer has to say so itself.
        let icon = crate::store::LOCAL.join("yield.png");
        let _ = std::fs::write(&icon, include_bytes!("../assets/yield.png"));
        unsafe {
            use windows::Win32::System::Registry::*;
            for (name, value) in [(w!("DisplayName"), HSTRING::from("Yield")), (w!("IconUri"), HSTRING::from(icon.as_os_str()))] {
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, w!("Software\\Classes\\AppUserModelId\\YesD3v.Yield"), name, REG_SZ.0, Some(value.as_ptr() as _), (value.len() as u32 + 1) * 2);
            }
        }
        n.Activated(&TypedEventHandler::new(|_, _| {
            app::post(|app| app.actions.push(WindowAction::Show));
            Ok(())
        }))?;
        n.Failed(&TypedEventHandler::new(move |_, e: windows::core::Ref<ToastFailedEventArgs>| {
            crate::store::log(&format!("notification: {:?}", e.ok().and_then(|e| e.ErrorCode())));
            app::post(move |app| app.balloon = Some((title.into(), text.into())));
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(windows::core::h!("YesD3v.Yield"))?.Show(&n)?;
        TOLD.with(|t| *t.borrow_mut() = Some(n)); // (its click comes back here for as long as it's kept)
        Ok(())
    };
    if let Err(e) = show() {
        crate::store::log(&format!("notification: {e}"));
        say(hwnd, title, text);
    }
}

/// Yield is closed: what it said about still running isn't so any more.
fn take_back() {
    if let Some(n) = TOLD.with(|t| t.borrow_mut().take()) {
        let _ = windows::UI::Notifications::ToastNotificationManager::CreateToastNotifierWithId(windows::core::h!("YesD3v.Yield")).and_then(|m| m.Hide(&n));
    }
}

/// A note from the tray icon.
fn say(hwnd: HWND, title: &str, text: &str) {
    if std::env::var_os("YIELD_OFFSCREEN").is_some() {
        return;
    }
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_INFO, dwInfoFlags: NIIF_USER | NIIF_NOSOUND, ..Default::default() };
    d.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()).for_each(|(a, b)| *a = b);
    d.szInfo.iter_mut().take(255).zip(text.encode_utf16()).for_each(|(a, b)| *a = b);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}

/// Draws a frame if one is needed. True if another one is wanted right after.
fn frame(hwnd: HWND) -> bool {
    WINDOW.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return false };
        let Some(win) = s.as_mut() else { return false };
        if !win.dirty || win.hidden || unsafe { IsIconic(hwnd).as_bool() } {
            act(win, hwnd);
            return false;
        }
        win.dirty = false;
        unsafe { let _ = KillTimer(Some(hwnd), SOON); }
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        if win.surface.is_none() {
            win.surface = win.ui.g.surface(hwnd, w, h).ok();
        }
        let Some(surface) = win.surface.as_mut() else { return false };
        let ok = win.ui.g.begin(surface, w, h, scale).is_ok();
        win.ui.begin(w as f32 / scale, h as f32 / scale);
        screens::draw(&mut win.app, &mut win.ui, &mut win.stage);
        win.ui.end();
        if !win.ui.g.end(surface) || !ok {
            // The graphics card was reset: everything is made again.
            crate::store::log("graphics: lost, starting over");
            win.surface = None;
            if let Ok(g) = Gfx::new() {
                win.ui.g = g;
                win.stage = Stage::default();
                win.app.images.clear();
            }
            win.dirty = true;
            return true;
        }
        let shape = match win.ui.cursor {
            Cursor::Arrow => IDC_ARROW,
            Cursor::Hand => IDC_HAND,
            Cursor::Text => IDC_IBEAM,
            Cursor::Sideways => IDC_SIZEWE,
            Cursor::Hidden => PCWSTR::null(),
        };
        let mut at = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut at);
            if WindowFromPoint(at) == hwnd && win.ui.mouse.0 >= 0.0 {
                SetCursor(if shape.is_null() { None } else { LoadCursorW(None, shape).ok() });
            }
        }
        if let Some(text) = win.ui.clipboard.take() {
            copy(&text);
        }
        win.dirty = win.ui.busy;
        if let (Some(s), false) = (win.ui.soon, win.dirty) {
            unsafe { SetTimer(Some(hwnd), SOON, (s * 1000.0).max(1.0) as u32, None) };
        }
        act(win, hwnd);
        win.dirty
    })
}

// ---------------------------------------------------------------- the miniplayer's window

impl MiniWindow {
    fn open(app: &mut App, g: &Gfx) -> Option<MiniWindow> {
        unsafe {
            let set = &app.set;
            let me = GetModuleHandleW(None).ok()?;
            let k = GetDpiForSystem() as f64 / 96.0;
            let (w, h) = (set.mini_width.clamp(220.0, 1000.0) * k, set.mini_height.clamp(96.0, 1000.0) * k);
            let mut area = RECT::default();
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default());
            let mut at = (area.right as f64 - w - 14.0 * k, area.bottom as f64 - h - 14.0 * k);
            if let (Some(x), Some(y)) = (set.mini_left, set.mini_top) {
                let r = RECT { left: (x * k) as i32, top: (y * k) as i32, right: (x * k + w) as i32, bottom: (y * k + h) as i32 };
                if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
                    at = (x * k, y * k);
                }
            }
            let layered = set.mini_opacity < 100.0 || set.mini_clicks != "never";
            let mut ex = if set.mini_taskbar { WS_EX_APPWINDOW } else { WS_EX_TOOLWINDOW };
            if set.mini_on_top {
                ex |= WS_EX_TOPMOST;
            }
            if layered {
                ex |= WS_EX_LAYERED;
            }
            let hwnd = CreateWindowExW(ex, w!("YieldMini"), w!("Yield miniplayer"), WS_POPUP | WS_THICKFRAME, at.0 as i32, at.1 as i32, w as i32, h as i32, None, None, Some(me.into()), None).ok()?;
            if layered {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(hwnd), TICK, 120, None);
            Some(MiniWindow { hwnd, ui: Ui::new(g.twin()), surface: None, state: Mini::default(), dirty: true, solid: 255.0, layered, passing: false, held: false, ghost: false, moved: false, wake: None })
        }
    }

    /// A few times a second: how solid it should be, and whether clicks go through it.
    fn look(&mut self, app: &App) {
        unsafe {
            let (mut p, mut r) = (POINT::default(), RECT::default());
            let _ = GetCursorPos(&mut p);
            let _ = GetWindowRect(self.hwnd, &mut r);
            let over = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
            let pass = match app.set.mini_clicks.as_str() {
                "always" => true,
                "games" => full_screen_in_front(),
                _ => false,
            };
            if !over {
                self.held = false;
            } else if pass && GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 {
                self.held = true;
            }
            let passing = pass && !self.held && self.layered;
            if passing != self.passing {
                self.passing = passing;
                let style = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
                let bit = WS_EX_TRANSPARENT.0 as i32;
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, if passing { style | bit } else { style & !bit });
            }
            let ghost = passing && over;
            if ghost != self.ghost {
                self.ghost = ghost;
                self.state.note = ghost.then(|| (t("Hold Ctrl to use it").to_string(), f64::MAX));
                self.dirty = true;
            }
            let here = over && !passing && WindowFromPoint(p) == self.hwnd;
            if here != self.state.over {
                self.state.over = here;
                if !here {
                    self.ui.mouse_move(-1.0, -1.0);
                }
                self.dirty = true;
            }
        }
    }

    fn solidity(&mut self, app: &App) {
        if !self.layered {
            return;
        }
        let want = 255.0 * if self.ghost { 0.28 } else if self.state.over { 1.0 } else { (app.set.mini_opacity as f32 / 100.0).clamp(0.2, 1.0) };
        if (want - self.solid).abs() > 0.5 {
            self.solid += (want - self.solid) * (1.0 - (-self.ui.dt.max(0.008) * 14.0).exp());
            if (want - self.solid).abs() < 1.5 {
                self.solid = want;
            }
            let _ = unsafe { SetLayeredWindowAttributes(self.hwnd, COLORREF(0), self.solid as u8, LWA_ALPHA) };
            self.dirty = true;
        }
    }

    /// Let go near an edge of the screen, it goes up to it.
    fn settle(&mut self, app: &mut App) {
        unsafe {
            let k = GetDpiForWindow(self.hwnd).max(96) as f64 / 96.0;
            let mut r = RECT::default();
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetWindowRect(self.hwnd, &mut r);
            if app.set.mini_snap && self.moved && GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
                let (near, gap) = ((38.0 * k) as i32, (14.0 * k) as i32);
                let place = |from: i32, to: i32, start: i32, end: i32| {
                    if (from - start).abs() < near || from < start { start + gap } else if (end - to).abs() < near || to > end { end - gap - (to - from) } else { from }
                };
                let a = info.rcWork;
                let (x, y) = (place(r.left, r.right, a.left, a.right), place(r.top, r.bottom, a.top, a.bottom));
                let _ = SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = GetWindowRect(self.hwnd, &mut r);
            }
            self.moved = false;
            (app.set.mini_left, app.set.mini_top) = (Some(r.left as f64 / k), Some(r.top as f64 / k));
            (app.set.mini_width, app.set.mini_height) = ((r.right - r.left) as f64 / k, (r.bottom - r.top) as f64 / k);
            app.save_settings();
        }
    }
}

/// A game or a video fills the screen of the window in front (not Yield, not the desktop).
unsafe fn full_screen_in_front() -> bool {
    unsafe {
        if SHQueryUserNotificationState().is_ok_and(|s| matches!(s, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)) {
            return true;
        }
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, Some(&mut pid));
        if front.is_invalid() || pid == std::process::id() {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(front, &mut name) as usize;
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let (mut r, mut info) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        let _ = GetWindowRect(front, &mut r);
        let m = if GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() { info.rcMonitor } else { return false };
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Opens or closes it as the app says, and draws it when it has to be. True if another frame is wanted.
fn frame_mini() -> bool {
    let mut gone = None;
    let more = WINDOW.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return false };
        let Some(win) = s.as_mut() else { return false };
        if std::mem::take(&mut win.app.mini_changed) && win.mini.is_some() || !win.app.mini {
            gone = win.mini.take().map(|m| m.hwnd);
        }
        if win.app.mini && win.mini.is_none() && gone.is_none() {
            win.mini = MiniWindow::open(&mut win.app, &win.ui.g);
            win.app.mini = win.mini.is_some();
        }
        let Window { app, mini: Some(m), .. } = win else { return false };
        m.solidity(app);
        if !m.dirty {
            return false;
        }
        m.dirty = false;
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(m.hwnd, &mut r) };
        let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        let scale = unsafe { GetDpiForWindow(m.hwnd) }.max(96) as f32 / 96.0;
        if m.surface.is_none() {
            m.surface = m.ui.g.surface(m.hwnd, w, h).ok();
        }
        let Some(surface) = m.surface.as_mut() else { return false };
        let ok = m.ui.g.begin(surface, w, h, scale).is_ok();
        m.ui.begin(w as f32 / scale, h as f32 / scale);
        mini::draw(app, &mut m.ui, &mut m.state);
        m.ui.end();
        if !m.ui.g.end(surface) || !ok {
            gone = win.mini.take().map(|m| m.hwnd); // made again the next time round
            return true;
        }
        let shape = if m.ui.cursor == Cursor::Hand { IDC_HAND } else { IDC_ARROW };
        if m.state.over {
            unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
        }
        m.dirty |= m.ui.busy;
        m.wake = m.ui.soon.map(|s| Instant::now() + Duration::from_secs_f64(s.clamp(0.0, 60.0)));
        win.dirty |= m.ui.busy && !win.hidden && false;
        m.dirty
    });
    if let Some(h) = gone {
        // (Not while the window's things are in use: closing it comes back to on_mini.)
        let _ = unsafe { DestroyWindow(h) };
        return true;
    }
    more
}

extern "system" fn on_mini(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let with = |f: &mut dyn FnMut(&mut App, &mut MiniWindow) -> Option<LRESULT>| {
        WINDOW.with(|s| match s.try_borrow_mut() {
            Ok(mut s) => s.as_mut().and_then(|w| match &mut w.mini {
                Some(m) if m.hwnd == hwnd => f(&mut w.app, m),
                _ => None,
            }),
            Err(_) => None,
        })
    };
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
    let at = (((lp.0 & 0xFFFF) as i16) as f32 / scale, (((lp.0 >> 16) & 0xFFFF) as i16) as f32 / scale);
    let zero = Some(LRESULT(0));
    let done = match msg {
        WM_NCCALCSIZE if wp.0 != 0 => zero,
        WM_NCACTIVATE => Some(LRESULT(1)),
        WM_NCHITTEST => {
            let (mut p, mut r) = (POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 }, RECT::default());
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
                let _ = GetClientRect(hwnd, &mut r);
            }
            let e = (8.0 * scale) as i32;
            let hit = match (p.x < e, p.y < e, p.x >= r.right - e, p.y >= r.bottom - e) {
                (true, true, ..) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, _, true, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTTOP,
                (_, _, true, _) => HTRIGHT,
                (.., true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            Some(LRESULT(hit as isize))
        }
        WM_MOUSEMOVE => with(&mut |_, m| {
            m.ui.mouse_move(at.0, at.1);
            m.dirty = true;
            zero
        }),
        WM_LBUTTONDOWN => with(&mut |_, m| {
            m.ui.mouse_move(at.0, at.1);
            if m.ui.on_control() {
                unsafe { SetCapture(hwnd) };
                m.ui.mouse_down(false);
            } else {
                // Dragged by anything that isn't a button.
                unsafe { let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | 2), LPARAM(0)); }
            }
            m.dirty = true;
            zero
        }),
        WM_LBUTTONUP => with(&mut |_, m| {
            m.ui.mouse_move(at.0, at.1);
            m.ui.mouse_up();
            unsafe { let _ = ReleaseCapture(); }
            m.dirty = true;
            zero
        }),
        WM_LBUTTONDBLCLK => with(&mut |app, m| {
            m.ui.mouse_move(at.0, at.1);
            if m.ui.on_control() {
                m.ui.mouse_down(true);
            } else if m.state.cover.has(at.0, at.1) {
                app.toggle_play();
            }
            m.dirty = true;
            zero
        }),
        WM_RBUTTONUP => with(&mut |app, m| {
            let song = app.current.clone();
            let liked = song.as_ref().is_some_and(|s| app.is_liked(s));
            let picked = pop_up(hwnd, &[
                (1, t("Open full player")),
                (0, ""),
                (2, if app.playing() { t("Pause") } else { t("Play") }),
                (3, t("Next")),
                (4, t("Previous")),
                (5, t(if liked { "Remove from Liked Songs" } else { "Add to Liked Songs" })),
                (0, ""),
                (7, t(if app.set.mini_on_top { "Don't stay on top" } else { "Stay on top" })),
                (8, t(if app.set.mini_lyrics { "Hide lyrics" } else { "Show lyrics" })),
                (9, t(if app.set.mini_clicks == "never" { "Let clicks pass through" } else { "Stop letting clicks through" })),
                (10, t("Miniplayer settings")),
                (0, ""),
                (6, t("Close miniplayer (music keeps playing)")),
            ]);
            match (picked, song) {
                (1, _) => (app.mini, _) = (false, app.actions.push(WindowAction::Show)),
                (2, _) => app.toggle_play(),
                (3, _) => app.skip(true),
                (4, _) => app.previous(),
                (5, Some(s)) => app.toggle_like(&s),
                (6, _) => app.mini = false,
                (7, _) => app.set.mini_on_top = !app.set.mini_on_top,
                (8, _) => app.set.mini_lyrics = !app.set.mini_lyrics,
                (9, _) => app.set.mini_clicks = if app.set.mini_clicks == "never" { "always".into() } else { "never".into() },
                (10, _) => {
                    app.overlay = Overlay::Settings;
                    app.settings_page = "mini".into();
                    app.actions.push(WindowAction::Show);
                }
                _ => {}
            }
            if picked >= 7 {
                app.save_settings();
            }
            m.dirty = true;
            zero
        }),
        WM_MOUSEWHEEL => with(&mut |app, m| {
            let up = ((wp.0 >> 16) & 0xFFFF) as i16 > 0;
            app.set_volume(((app.set.volume + if up { 0.05 } else { -0.05 }) * 100.0).round() / 100.0);
            m.state.note = Some((crate::lang::tf("Volume {0}%", &[&((app.set.volume * 100.0).round() as i32)]), m.ui.now + 1.1));
            m.dirty = true;
            zero
        }),
        WM_TIMER => with(&mut |app, m| {
            m.look(app);
            m.dirty |= app.playing() || app.resolving && !app.hold || m.wake.take_if(|w| *w <= Instant::now()).is_some();
            zero
        }),
        WM_MOVING | WM_SIZING => with(&mut |_, m| {
            m.moved |= msg == WM_MOVING;
            None
        }),
        WM_EXITSIZEMOVE => with(&mut |app, m| {
            m.settle(app);
            zero
        }),
        WM_SIZE => {
            with(&mut |_, m| {
                m.dirty = true;
                zero
            });
            frame_mini();
            zero
        }
        WM_GETMINMAXINFO => {
            let m = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            m.ptMinTrackSize = POINT { x: (220.0 * scale) as i32, y: (96.0 * scale) as i32 };
            m.ptMaxTrackSize = POINT { x: (1000.0 * scale) as i32, y: (1000.0 * scale) as i32 };
            zero
        }
        WM_PAINT => {
            unsafe { let _ = ValidateRect(Some(hwnd), None); }
            with(&mut |_, m| {
                m.dirty = true;
                zero
            })
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_CLOSE => with(&mut |app, _| {
            app.mini = false;
            zero
        }),
        _ => None,
    };
    done.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

// ---------------------------------------------------------------- the tray icon's menu

impl TrayWindow {
    fn open(app: &App, g: &Gfx) -> Option<TrayWindow> {
        unsafe {
            let me = GetModuleHandleW(None).ok()?;
            let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(screen, &mut info);
            let (mut dx, mut dy) = (96, 96);
            let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(screen, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let k = if test { GetDpiForSystem() } else { dx }.max(96) as f32 / 96.0;
            let (w, h, gap) = ((tray::WIDTH * k).round() as i32, (tray::height(app) * k).round() as i32, (12.0 * k) as i32);
            // Over the pointer, next to the taskbar wherever that is.
            let a = info.rcWork;
            let x = (at.x - w / 2).min(a.right - w - gap).max(a.left + gap);
            let y = if at.y - h - gap >= a.top { at.y - h - gap } else { at.y + gap };
            let y = y.min(a.bottom - h - gap).max(a.top + gap);
            let (x, y) = if test { (-30000, -28000) } else { (x, y) };
            // (The window is larger than the menu: its shadow is in there too.)
            let m = (tray::MARGIN * k).round() as i32;
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP, w!("YieldTray"), w!("Yield"), WS_POPUP, x - m, y - m, w + 2 * m, h + 2 * m, None, None, Some(me.into()), None).ok()?;
            let round = DWMWCP_DONOTROUND; // (it has its own corners)
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = ShowWindow(hwnd, if test { SW_SHOWNOACTIVATE } else { SW_SHOW });
            if !test {
                let _ = SetForegroundWindow(hwnd);
            }
            SetTimer(Some(hwnd), TICK, 100, None);
            Some(TrayWindow { hwnd, ui: Ui::new(g.twin()), surface: None, state: Tray::default(), dirty: true, solid: if test { 1.0 } else { 0.0 }, since: Instant::now() })
        }
    }
}

/// Draws the menu while it's open, and takes it away when it's done. True if another frame is wanted.
fn frame_tray() -> bool {
    let mut gone = None;
    let more = WINDOW.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return false };
        let Some(win) = s.as_mut() else { return false };
        let Window { app, tray: Some(m), .. } = win else { return false };
        // It comes in and goes softly.
        let want = if m.state.done { 0.0 } else { 1.0 };
        if m.solid != want {
            let by = m.ui.dt.clamp(0.004, 0.05) / if m.state.done { 0.11 } else { 0.15 };
            m.solid = if m.solid < want { (m.solid + by).min(want) } else { (m.solid - by).max(want) };
            m.dirty = true;
        }
        if m.state.done && m.solid <= 0.0 {
            gone = win.tray.take().map(|m| m.hwnd);
            return false;
        }
        if !std::mem::take(&mut m.dirty) {
            return false;
        }
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(m.hwnd, &mut r) };
        let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        let scale = w as f32 / (tray::WIDTH + 2.0 * tray::MARGIN);
        if m.surface.is_none() {
            m.surface = m.ui.g.clear_surface(m.hwnd, w, h).ok();
        }
        let Some(surface) = m.surface.as_mut() else { return false };
        let ok = m.ui.g.begin(surface, w, h, scale).is_ok();
        m.ui.g.clear(gfx::Color::default());
        m.ui.g.push_move(gfx::moved(tray::MARGIN, tray::MARGIN));
        m.ui.begin(tray::WIDTH, h as f32 / scale - 2.0 * tray::MARGIN);
        tray::draw(app, &mut m.ui, &mut m.state, m.solid);
        m.ui.end();
        m.ui.g.pop_move();
        if !m.ui.g.end(surface) || !ok {
            gone = win.tray.take().map(|m| m.hwnd);
            return false;
        }
        if m.ui.mouse.0 >= 0.0 {
            unsafe { SetCursor(LoadCursorW(None, if m.ui.cursor == Cursor::Hand { IDC_HAND } else { IDC_ARROW }).ok()) };
        }
        m.dirty |= m.ui.busy || m.state.done;
        let more = m.dirty;
        // What was picked in it, or a new song, is for the whole program.
        if !app.actions.is_empty() {
            act(win, main_window());
        }
        more
    });
    if let Some(h) = gone {
        let _ = unsafe { DestroyWindow(h) };
        WINDOW.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                if let Some(w) = s.as_mut().filter(|w| w.hidden && w.mini.is_none()) {
                    rest(w); // its pictures aren't needed any more
                }
            }
        });
        return true;
    }
    more
}

extern "system" fn on_tray(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let with = |f: &mut dyn FnMut(&mut TrayWindow)| {
        WINDOW.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                if let Some(m) = s.as_mut().and_then(|w| w.tray.as_mut()).filter(|m| m.hwnd == hwnd) {
                    f(m);
                    m.dirty = true;
                }
            }
        });
        Some(LRESULT(0))
    };
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
    let at = (((lp.0 & 0xFFFF) as i16) as f32 / scale - tray::MARGIN, (((lp.0 >> 16) & 0xFFFF) as i16) as f32 / scale - tray::MARGIN);
    let test = std::env::var_os("YIELD_OFFSCREEN").is_some();
    let done = match msg {
        // Anything else that's clicked closes it.
        WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE && !test => with(&mut |m| m.state.done = true),
        WM_MOUSEMOVE => {
            if !test {
                let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut e) };
            }
            with(&mut |m| m.ui.mouse_move(at.0, at.1))
        }
        WM_MOUSELEAVE => with(&mut |m| if !m.ui.is_down { m.ui.mouse_move(-1.0, -1.0) }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(hwnd) };
            with(&mut |m| {
                // (Next to the menu, where only its shadow is, is outside of it.)
                m.state.done |= at.0 < 0.0 || at.1 < 0.0 || at.0 > m.ui.w || at.1 > m.ui.h;
                m.ui.mouse_move(at.0, at.1);
                m.ui.mouse_down(false);
            })
        }
        WM_LBUTTONUP => {
            let r = with(&mut |m| {
                m.ui.mouse_move(at.0, at.1);
                m.ui.mouse_up();
            });
            unsafe { let _ = ReleaseCapture(); }
            r
        }
        WM_KEYDOWN => with(&mut |m| match key_of(wp.0 as u16) {
            Some(Key::Escape) => m.state.done = true,
            Some(key) => m.ui.keys.push(Press { key, ctrl: false, alt: false, shift: false }),
            None => {}
        }),
        WM_TIMER => with(&mut |m| {
            // (If Windows didn't tell that another window is in front now.)
            if !test && m.since.elapsed() > Duration::from_millis(400) && unsafe { GetForegroundWindow() } != hwnd {
                m.state.done = true;
            }
        }),
        WM_PAINT => {
            unsafe { let _ = ValidateRect(Some(hwnd), None); }
            with(&mut |_| {})
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_CLOSE => with(&mut |m| m.state.done = true),
        _ => None,
    };
    done.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

/// Windows' own menu at the pointer. Returns the number picked, 0 for none.
fn pop_up(hwnd: HWND, items: &[(usize, &str)]) -> u32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (n, text) in items {
            let _ = if *n == 0 { AppendMenuW(m, MF_SEPARATOR, 0, None) } else { AppendMenuW(m, MF_STRING, *n, &HSTRING::from(*text)) };
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, at.x, at.y, None, hwnd, None).0 as u32;
        let _ = DestroyMenu(m);
        picked
    }
}

/// What drawing asked of the window.
fn act(win: &mut Window, hwnd: HWND) {
    if let Some((title, text)) = win.app.balloon.take() {
        if win.hidden || unsafe { GetForegroundWindow() } != hwnd {
            say(hwnd, &title, &text);
        }
    }
    if win.app.full_screen && !win.app.cinema {
        // Only cinema fills the screen, however it was left.
        full_screen(win, hwnd);
        win.dirty = true;
    }
    for a in std::mem::take(&mut win.app.actions) {
        win.dirty = true;
        unsafe {
            match a {
                WindowAction::Minimize => { let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0)); }
                WindowAction::Maximize => {
                    let to = if IsZoomed(hwnd).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                    let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(to as usize), LPARAM(0));
                }
                WindowAction::Close => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                WindowAction::Quit => { let _ = PostMessageW(Some(hwnd), WM_DESTROY, WPARAM(0), LPARAM(0)); }
                WindowAction::Drag => {}
                WindowAction::FullScreen => full_screen(win, hwnd),
                WindowAction::PickCover => {
                    if let Some(f) = pick_picture(hwnd) {
                        win.app.editor.cover = Some(f);
                    }
                }
                WindowAction::PickMix => {
                    if let Some(f) = pick_picture(hwnd) {
                        (win.app.set.mix_image, win.app.set.mix_own) = (Some(f), true);
                        win.app.save_settings();
                    }
                }
                WindowAction::PickStorage => {
                    if let Some(d) = pick_music(hwnd, true).pop() {
                        win.app.move_storage(Some(std::path::Path::new(&d).join("Yield")));
                    }
                }
                WindowAction::Restart => {
                    win.app.shut_down();
                    if let Ok(me) = std::env::current_exe() {
                        let _ = std::process::Command::new(me).arg("--again").spawn();
                    }
                    tray_icon(hwnd, HICON::default(), false);
                    let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
                }
                WindowAction::Update => match crate::update::put_in() {
                    Ok(exe) => {
                        let on = win.app.playing();
                        if !win.hidden {
                            place(hwnd, win);
                        }
                        win.app.shut_down();
                        let mut args = vec![];
                        if win.hidden { args.push("--tray") }
                        if on { args.push("--play-on") }
                        if let Some(exe) = exe.or_else(|| std::env::current_exe().ok()) {
                            crate::update::start(&exe, &args);
                        }
                        tray_icon(hwnd, HICON::default(), false);
                        let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
                    }
                    Err(e) => win.app.fail(t("Couldn't put the update in"), &e),
                },
                WindowAction::PickMusic(folder) => {
                    let files = pick_music(hwnd, folder);
                    if !files.is_empty() {
                        win.app.take_files(files);
                    }
                }
                WindowAction::Keys => listen(&mut win.app, hwnd),
                WindowAction::Show => show(hwnd, win),
                WindowAction::ShowHide => {
                    if win.hidden || IsIconic(hwnd).as_bool() || GetForegroundWindow() != hwnd {
                        show(hwnd, win);
                    } else {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(1), LPARAM(0));
                    }
                }
                WindowAction::OpenUrl(u) => open(u),
                WindowAction::Song | WindowAction::State => {
                    show_media(win, hwnd, a == WindowAction::Song);
                    win.taskbar.show(hwnd, &win.app, false);
                    win.app.show_discord();
                    if let Some(m) = &mut win.mini {
                        m.dirty = true;
                    }
                }
            }
        }
    }
}

/// Previous, play, next and mute under the window's preview in the taskbar.
#[derive(Default)]
struct Taskbar {
    list: Option<ITaskbarList3>,
    /// (playing, muted) as the buttons show it now.
    shown: Option<(bool, bool)>,
    icons: Vec<HICON>,
}

impl Taskbar {
    fn show(&mut self, hwnd: HWND, app: &App, fresh: bool) {
        use crate::icons;
        unsafe {
            if fresh {
                self.list = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok();
                self.shown = None;
            }
            let Some(list) = &self.list else { return };
            let now = (app.playing() || app.resolving && !app.hold, app.set.volume <= 0.001);
            if self.shown == Some(now) {
                return;
            }
            if self.icons.is_empty() {
                let size = (16.0 * GetDpiForSystem() as f32 / 96.0).round() as u32;
                self.icons = gfx::icons_for_windows(&[&icons::PREVIOUS, &icons::PLAY, &icons::PAUSE, &icons::NEXT, &icons::VOLUME, &icons::MUTED], size);
            }
            let [back, play, pause, on, loud, muted] = self.icons[..] else { return };
            let all = [(back, "Previous"), if now.0 { (pause, "Pause") } else { (play, "Play") }, (on, "Next"), if now.1 { (muted, "Unmute") } else { (loud, "Mute") }];
            let buttons: Vec<THUMBBUTTON> = all.iter().enumerate().map(|(i, (icon, tip))| {
                let mut b = THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: i as u32, hIcon: *icon, dwFlags: THBF_ENABLED, ..Default::default() };
                b.szTip.iter_mut().take(259).zip(t(tip).encode_utf16()).for_each(|(a, c)| *a = c);
                b
            }).collect();
            let _ = if self.shown.is_none() { list.ThumbBarAddButtons(hwnd, &buttons) } else { list.ThumbBarUpdateButtons(hwnd, &buttons) };
            self.shown = Some(now);
        }
    }
}

/// (A test window is never on a real screen: its screen is the same size, far off.)
fn aside(r: RECT) -> RECT {
    if std::env::var_os("YIELD_OFFSCREEN").is_none() {
        return r;
    }
    RECT { left: -30000, top: -30000, right: -30000 + r.right - r.left, bottom: -30000 + r.bottom - r.top }
}

/// Cinema over the whole screen, the taskbar's part too; and back to where the window was.
fn full_screen(win: &mut Window, hwnd: HWND) {
    unsafe {
        let corners = |how: DWM_WINDOW_CORNER_PREFERENCE| { let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &how as *const _ as _, 4); };
        if let Some((place, style)) = win.before_full.take() {
            SetWindowLongW(hwnd, GWL_STYLE, style);
            corners(DWMWCP_ROUND);
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = SetWindowPlacement(hwnd, &place);
        } else {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetWindowPlacement(hwnd, &mut place).is_ok() && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
                let r = aside(info.rcMonitor);
                let style = GetWindowLongW(hwnd, GWL_STYLE);
                // Not maximized any more, or Windows keeps it off the taskbar's part.
                SetWindowLongW(hwnd, GWL_STYLE, style & !((WS_OVERLAPPEDWINDOW.0 | WS_MAXIMIZE.0) as i32));
                corners(DWMWCP_DONOTROUND);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOACTIVATE);
                win.before_full = Some((place, style & !(WS_MAXIMIZE.0 as i32)));
            }
        }
        win.app.full_screen = win.before_full.is_some();
        win.app.set.window_maximized = IsZoomed(hwnd).as_bool();
        win.dirty = true;
    }
}

// ---------------------------------------------------------------- Windows' media controls

fn media_controls(hwnd: HWND) -> Option<SystemMediaTransportControls> {
    let make = || -> windows::core::Result<SystemMediaTransportControls> {
        let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let c: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
        c.SetIsEnabled(true)?;
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.SetIsNextEnabled(true)?;
        c.SetIsPreviousEnabled(true)?;
        c.ButtonPressed(&TypedEventHandler::new(|_, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
            let b = e.ok()?.Button()?;
            app::post(move |app| match b {
                Button::Play if !app.playing() => app.toggle_play(),
                Button::Pause if app.playing() => app.toggle_play(),
                Button::Next => app.skip(true),
                Button::Previous => app.previous(),
                _ => {}
            });
            Ok(())
        }))?;
        c.PlaybackPositionChangeRequested(&TypedEventHandler::new(|_, e: windows::core::Ref<windows::Media::PlaybackPositionChangeRequestedEventArgs>| {
            let to = e.ok()?.RequestedPlaybackPosition()?.duration as f64 / 1e7;
            app::post(move |app| app.seek(to));
            Ok(())
        }))?;
        c.ShuffleEnabledChangeRequested(&TypedEventHandler::new(|_, e: windows::core::Ref<ShuffleEnabledChangeRequestedEventArgs>| {
            let on = e.ok()?.RequestedShuffleEnabled()?;
            app::post(move |app| app.set_shuffle(on));
            Ok(())
        }))?;
        c.AutoRepeatModeChangeRequested(&TypedEventHandler::new(|_, e: windows::core::Ref<AutoRepeatModeChangeRequestedEventArgs>| {
            let to = match e.ok()?.RequestedAutoRepeatMode()? {
                RepeatMode::Track => Repeat::One,
                RepeatMode::List => Repeat::All,
                _ => Repeat::Off,
            };
            app::post(move |app| {
                while app.repeat != to {
                    app.cycle_repeat();
                }
            });
            Ok(())
        }))?;
        Ok(c)
    };
    make().inspect_err(|e| crate::store::log(&format!("media controls: {e}"))).ok()
}

/// A picture as something Windows can read.
fn in_memory(bytes: &[u8]) -> windows::core::Result<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&stream)?;
    w.WriteBytes(bytes)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

fn show_media(win: &mut Window, hwnd: HWND, song: bool) {
    let Some(s) = win.app.current.clone() else { return };
    if song {
        let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(format!("{} · {}", s.title, s.artist))) };
    }
    let Some(c) = &win.media else { return };
    let show = || -> windows::core::Result<()> {
        let on = win.app.playing() || win.app.resolving && !win.app.hold;
        c.SetPlaybackStatus(if on { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        if song {
            let d = c.DisplayUpdater()?;
            d.SetType(MediaPlaybackType::Music)?;
            let m = d.MusicProperties()?;
            m.SetTitle(&HSTRING::from(&s.title))?;
            m.SetArtist(&HSTRING::from(&s.artist))?;
            m.SetAlbumTitle(&HSTRING::from(&s.album))?;
            let cover = links::cover(&s);
            match cover.as_ref().filter(|u| u.starts_with("http")) {
                Some(url) => d.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&windows::Foundation::Uri::CreateUri(&HSTRING::from(url))?)?)?,
                // (Or the last song's would stay.)
                None => d.SetThumbnail(None)?,
            }
            d.Update()?;
            if let Some(file) = cover.filter(|u| !u.starts_with("http")) {
                // The cover inside a music file: read on the side, and shown if it's still that song by then.
                let key = s.key();
                app::spawn(move || images::bytes(&file).filter(|b| !b.is_empty()).and_then(|b| in_memory(&b).ok()), move |app, picture| {
                    if let Some(p) = picture.filter(|_| app.current.as_ref().is_some_and(|c| c.key() == key)) {
                        let _ = d.SetThumbnail(&p).and_then(|_| d.Update());
                    }
                });
            }
        }
        c.SetShuffleEnabled(win.app.shuffle)?;
        c.SetAutoRepeatMode(match win.app.repeat {
            Repeat::Off => RepeatMode::None,
            Repeat::All => RepeatMode::List,
            Repeat::One => RepeatMode::Track,
        })?;
        let span = |s: f64| windows::Foundation::TimeSpan { duration: (s * 1e7) as i64 };
        let line = windows::Media::SystemMediaTransportControlsTimelineProperties::new()?;
        line.SetStartTime(span(0.0))?;
        line.SetEndTime(span(win.app.length))?;
        line.SetMaxSeekTime(span(win.app.length))?;
        line.SetPosition(span(win.app.position()))?;
        c.UpdateTimelineProperties(&line)
    };
    if let Err(e) = show() {
        crate::store::log(&format!("media controls: {e}"));
    }
}

// ---------------------------------------------------------------- the keyboard

/// Asks Windows for the keys that work everywhere.
fn listen(app: &mut App, hwnd: HWND) {
    unsafe {
        for i in 0..keys::ALL.len() {
            let _ = UnregisterHotKey(Some(hwnd), i as i32);
        }
        for (i, c) in keys::everywhere(&app.set) {
            let mut m = HOT_KEY_MODIFIERS(0);
            for (on, bit) in [(c.ctrl, MOD_CONTROL), (c.alt, MOD_ALT), (c.shift, MOD_SHIFT), (c.win, MOD_WIN)] {
                if on {
                    m |= bit;
                }
            }
            if RegisterHotKey(Some(hwnd), i as i32, m, c.vk as u32).is_err() {
                app.key_problem = Some((i, t("Another app already has these keys").into()));
            }
        }
    }
}

fn listen_for_keys(hwnd: HWND) {
    WINDOW.with(|s| {
        if let Some(w) = s.borrow_mut().as_mut() {
            listen(&mut w.app, hwnd);
        }
    });
}

/// What a key does. True if it was for the app, and not to be typed.
fn shortcut(app: &mut App, ui: &mut Ui, c: Chord) -> bool {
    if matches!(c.vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
        return false;
    }
    if app.recording.is_some() {
        if c.vk == VK_ESCAPE.0 { app.recording = None } else { app.record_keys(c) }
        return true;
    }
    if c.vk == VK_ESCAPE.0 {
        if app.menu.is_some() {
            app.menu = None;
        } else if app.overlay != Overlay::None {
            app.overlay = Overlay::None;
            ui.focus = None;
        } else if ui.focus.is_some() {
            ui.focus = None;
        } else if app.cinema_look {
            app.cinema_look = false;
        } else if app.sound_open {
            app.sound_open = false;
        } else if app.full_screen {
            app.actions.push(WindowAction::FullScreen);
        } else if app.cinema {
            app.cinema = false;
        }
        return true;
    }
    if c.alt && !c.ctrl && matches!(c.vk, 0x25 | 0x27) {
        app.step_view(if c.vk == 0x25 { -1 } else { 1 });
        return true;
    }
    if ui.focus.is_some() && c.is_for_typing() {
        return false;
    }
    match keys::find(&app.set, c) {
        Some(a) => {
            app.run_action(a.id);
            true
        }
        None => false,
    }
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn key_of(vk: u16) -> Option<Key> {
    Some(match VIRTUAL_KEY(vk) {
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_F11 => Key::F(11),
        VK_OEM_COMMA => Key::Char(','),
        _ if (0x41..=0x5A).contains(&vk) => Key::Char((vk as u8 + 32) as char),
        _ => return None,
    })
}

// ---------------------------------------------------------------- messages

fn show(hwnd: HWND, win: &mut Window) {
    win.hidden = false;
    win.dirty = true;
    unsafe {
        let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Out of sight: what's only for drawing is let go of.
fn rest(win: &mut Window) {
    win.surface = None;
    win.stage = Stage::default();
    win.app.images.clear();
    win.app.moods.clear();
    win.app.mood_url = None;
    if let Ok(g) = Gfx::new() {
        win.ui.g = g;
    }
    crate::memory::give_back(!win.app.playing());
}

extern "system" fn on_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let default = || unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    // (Windows calls back in the middle of things, when a menu is up for example: those are left to it.)
    let with = |f: &mut dyn FnMut(&mut Window) -> Option<LRESULT>| {
        WINDOW.with(|s| match s.try_borrow_mut() {
            Ok(mut s) => s.as_mut().and_then(|w| f(w)),
            Err(_) => None,
        })
    };
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
    let at = (((lp.0 & 0xFFFF) as i16) as f32 / scale, (((lp.0 >> 16) & 0xFFFF) as i16) as f32 / scale);
    let zero = Some(LRESULT(0));
    if msg == taskbar_ready() {
        // (Also after Explorer has started again: the buttons and the tray icon are gone then.)
        with(&mut |w| {
            let Window { app, taskbar, .. } = w;
            taskbar.show(hwnd, app, true);
            None
        });
        tray_again(hwnd);
    }
    let done = match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            // The whole window is ours; maximized, Windows makes it a little larger than the screen.
            if unsafe { IsZoomed(hwnd).as_bool() } {
                let p = unsafe { &mut *(lp.0 as *mut NCCALCSIZE_PARAMS) };
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() } {
                    p.rgrc[0] = aside(info.rcWork);
                }
            }
            zero
        }
        WM_NCHITTEST => {
            let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
            let mut r = RECT::default();
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
                let _ = GetClientRect(hwnd, &mut r);
            }
            let edge = (6.0 * scale) as i32;
            let free = unsafe { !IsZoomed(hwnd).as_bool() };
            let (l, t, rr, b) = (p.x < edge, p.y < edge, p.x >= r.right - edge, p.y >= r.bottom - edge);
            with(&mut |w| {
                let hit = match (l, t, rr, b) {
                    _ if !free || w.app.full_screen => HTNOWHERE,
                    (true, true, ..) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, _, true, true) => HTBOTTOMRIGHT,
                    (true, ..) => HTLEFT,
                    (_, true, ..) => HTTOP,
                    (_, _, true, _) => HTRIGHT,
                    (.., true) => HTBOTTOM,
                    _ => HTNOWHERE,
                };
                if hit != HTNOWHERE {
                    return Some(LRESULT(hit as isize));
                }
                let (x, y) = (p.x as f32 / scale, p.y as f32 / scale);
                // (This comes before every move: what follows finds the pointer where it is already.)
                w.dirty |= w.ui.mouse != (x, y);
                w.ui.mouse_move(x, y);
                let bar = y < screens::TITLE && !w.ui.on_control();
                if bar {
                    w.dirty = true;
                }
                Some(LRESULT(if bar { HTCAPTION } else { HTCLIENT } as isize))
            })
        }
        WM_MOUSEMOVE => with(&mut |w| {
            if w.ui.is_down && wp.0 & 1 == 0 {
                w.ui.let_go(); // the button went up where this window couldn't see it
            }
            w.ui.mouse_move(at.0, at.1);
            w.dirty = true;
            let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            // (A test moves a pointer that isn't really there.)
            if std::env::var_os("YIELD_OFFSCREEN").is_none() {
                let _ = unsafe { TrackMouseEvent(&mut e) };
            }
            zero
        }),
        WM_MOUSELEAVE => with(&mut |w| {
            if !w.ui.is_down {
                w.ui.mouse_move(-1.0, -1.0);
            }
            w.dirty = true;
            zero
        }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => with(&mut |w| {
            unsafe { SetCapture(hwnd) };
            w.ui.mouse_move(at.0, at.1);
            let near = w.last_click.is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(450) && (p.0 - at.0).abs() + (p.1 - at.1).abs() < 8.0);
            w.last_click = if near { None } else { Some((Instant::now(), at)) };
            w.ui.mouse_down(near);
            w.dirty = true;
            zero
        }),
        WM_LBUTTONUP => with(&mut |w| {
            w.ui.mouse_move(at.0, at.1);
            w.ui.mouse_up();
            w.dirty = true;
            unsafe { let _ = ReleaseCapture(); }
            zero
        }),
        WM_RBUTTONUP => with(&mut |w| {
            w.ui.mouse_move(at.0, at.1);
            w.ui.right_click();
            w.dirty = true;
            zero
        }),
        WM_XBUTTONUP => with(&mut |w| {
            w.app.step_view(if (wp.0 >> 16) & 0xFFFF == 1 { -1 } else { 1 });
            w.dirty = true;
            Some(LRESULT(1))
        }),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => with(&mut |w| {
            let d = ((wp.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0 * 110.0;
            let sideways = msg == WM_MOUSEHWHEEL;
            if sideways { w.ui.turn_wheel(d, 0.0) } else if down(VK_SHIFT) { w.ui.turn_wheel(-d, 0.0) } else { w.ui.turn_wheel(0.0, -d) }
            w.dirty = true;
            zero
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN => with(&mut |w| {
            let c = Chord { ctrl: down(VK_CONTROL), alt: down(VK_MENU), shift: down(VK_SHIFT), win: down(VK_LWIN) || down(VK_RWIN), vk: wp.0 as u16 };
            let Window { app, ui, .. } = w;
            let mut took = shortcut(app, ui, c);
            if !took {
                let key = key_of(c.vk).filter(|k| c.ctrl || c.alt || !matches!(k, Key::Char(_)));
                if let Some(key) = key {
                    if c.ctrl && key == Key::Char('v') && ui.focus.is_some() {
                        // As if it had been typed.
                        if let Some(text) = pasted() {
                            ui.keys.extend(text.trim().chars().filter(|c| !c.is_control()).map(|c| Press { key: Key::Char(c), ctrl: false, alt: false, shift: false }));
                        }
                    } else {
                        ui.keys.push(Press { key, ctrl: c.ctrl, alt: c.alt, shift: c.shift });
                    }
                    took = true;
                }
            }
            w.dirty = true;
            if took && msg == WM_KEYDOWN { zero } else { None }
        }),
        WM_CHAR => char::from_u32(wp.0 as u32).filter(|c| !c.is_control()).and_then(|c| {
            with(&mut |w| {
                if w.ui.focus.is_some() {
                    w.ui.keys.push(Press { key: Key::Char(c), ctrl: false, alt: false, shift: false });
                    w.dirty = true;
                }
                zero
            })
        }),
        // A button in the taskbar's preview.
        WM_COMMAND if (wp.0 >> 16) as u32 == THBN_CLICKED => with(&mut |w| {
            w.app.run_action(["previous", "play", "next", "mute"][(wp.0 & 3).min(3)]);
            let Window { app, taskbar, .. } = w;
            taskbar.show(hwnd, app, false);
            w.dirty = true;
            zero
        }),
        WM_HOTKEY => with(&mut |w| {
            if let Some(a) = keys::ALL.get(wp.0) {
                w.app.run_action(a.id);
                w.dirty = true;
            }
            zero
        }),
        WM_TASKS => with(&mut |w| {
            w.dirty |= w.app.run_tasks();
            zero
        }),
        WM_TIMER if wp.0 == SOON => with(&mut |w| {
            unsafe { let _ = KillTimer(Some(hwnd), SOON); }
            w.dirty = true;
            zero
        }),
        WM_TIMER => with(&mut |w| {
            w.app.tick();
            // The line under the song moves on.
            w.dirty |= !w.hidden && (w.app.playing() || w.app.notice.is_some());
            zero
        }),
        WM_SIZE => with(&mut |w| {
            if wp.0 as u32 == SIZE_MINIMIZED {
                w.app.mini |= w.app.set.mini_auto;
                return zero;
            }
            if w.app.set.mini_auto && unsafe { !IsIconic(hwnd).as_bool() } && w.ui.w == 0.0 {
                w.app.mini = false;
            }
            w.app.set.window_maximized = wp.0 as u32 == SIZE_MAXIMIZED;
            w.dirty = true;
            zero
        }).inspect(|_| {
            frame(hwnd);
        }),
        WM_DPICHANGED => {
            let r = unsafe { &*(lp.0 as *const RECT) };
            let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
            zero
        }
        WM_GETMINMAXINFO => {
            let m = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            m.ptMinTrackSize = POINT { x: (980.0 * scale) as i32, y: (560.0 * scale) as i32 };
            if std::env::var_os("YIELD_OFFSCREEN").is_some() {
                m.ptMaxPosition = POINT { x: -30000, y: -30000 }; // a test window stays off the screen
            }
            zero
        }
        WM_PAINT => {
            unsafe { let _ = ValidateRect(Some(hwnd), None); }
            with(&mut |w| {
                w.dirty = true;
                zero
            })
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_DROPFILES => {
            let drop = HDROP(wp.0 as _);
            let n = unsafe { DragQueryFileW(drop, u32::MAX, None) };
            let files = (0..n).filter_map(|i| {
                let mut b = [0u16; 1024];
                let n = unsafe { DragQueryFileW(drop, i, Some(&mut b)) };
                String::from_utf16(&b[..n as usize]).ok()
            }).collect::<Vec<_>>();
            unsafe { DragFinish(drop) };
            with(&mut |w| {
                w.app.take_files(files.clone());
                w.dirty = true;
                zero
            })
        }
        WM_CLOSE => with(&mut |w| {
            place(hwnd, w);
            if !w.app.set.close_to_tray {
                unsafe { let _ = PostMessageW(Some(hwnd), WM_DESTROY, WPARAM(0), LPARAM(0)); }
                return zero;
            }
            w.hidden = true;
            if !std::mem::replace(&mut w.app.set.told_running, true) {
                tell_running(hwnd);
                w.app.save_settings();
            }
            unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
            rest(w);
            zero
        }),
        WM_TRAY => {
            let what = lp.0 as u32;
            if what == WM_LBUTTONUP {
                with(&mut |w| {
                    show(hwnd, w);
                    zero
                })
            } else if what == WM_RBUTTONUP {
                with(&mut |w| {
                    if w.tray.is_none() {
                        w.tray = TrayWindow::open(&w.app, &w.ui.g);
                    }
                    zero
                })
            } else {
                None
            }
        }
        WM_SHOW => with(&mut |w| {
            show(hwnd, w);
            zero
        }),
        WM_QUERYENDSESSION | WM_ENDSESSION => {
            with(&mut |w| {
                w.app.shut_down();
                None
            });
            None
        }
        WM_DESTROY => {
            with(&mut |w| {
                if !w.hidden {
                    place(hwnd, w);
                }
                w.app.shut_down();
                zero
            });
            take_back();
            unsafe { PostQuitMessage(0) };
            zero
        }
        _ => None,
    };
    done.unwrap_or_else(default)
}

/// Where the window is, for the next time.
fn place(hwnd: HWND, w: &mut Window) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let dpi = unsafe { GetDpiForSystem() } as f64 / 96.0;
    if w.before_full.is_none() && unsafe { GetWindowPlacement(hwnd, &mut p) }.is_ok() {
        let r = p.rcNormalPosition;
        w.app.set.window_place = Some(vec![r.left as f64 / dpi, r.top as f64 / dpi, (r.right - r.left) as f64 / dpi, (r.bottom - r.top) as f64 / dpi]);
        w.app.save_settings();
    }
}
