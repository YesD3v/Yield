// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The tour a first start opens with: the language, the look and everything that can be made one's own, a few slow
//! previews of how things work, a first playlist to bring along, and a setup to start from. Everything in the previews
//! is made up, and drawn with the app's own colors.

use crate::app::{App, Overlay, Settings};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::{SAME, LANGUAGES, t, tf};
use crate::ui::{Key, Ui, ease_out, id};
use crate::{bar, config, icon_sets, links, logo, look, picture, services, settings};
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub struct Tour {
    page: usize,
    /// The page before, on its way out.
    from: Option<usize>,
    /// When this page came, and when the tour opened and was left.
    since: f64,
    start: Option<f64>,
    left: Option<f64>,
    /// The background's color, on its way to this page's.
    hue: Option<Color>,
    /// For pictures: how far into the page it is already.
    ahead: f32,
    /// The two setups to pick from, since that page came, and what somebody had before they took the other one.
    choice: Option<Box<Choice>>,
    mine: Option<Box<Settings>>,
}

/// What there's to pick from on the page with the configs of the one who makes Yield.
struct Choice {
    /// Which one is on: theirs, or one of those.
    on: usize,
    /// Their own, or Yield as it comes if they have none.
    left: Settings,
    own: bool,
    makers: [Settings; config::MAKERS],
}

impl Tour {
    /// For pictures: this page, so many seconds in.
    pub fn at(page: usize, ahead: f32) -> Tour {
        Tour { page: page.min(LAST), ahead, ..Default::default() }
    }

    /// Nothing of the app is seen behind it.
    pub fn covers(&self, now: f64) -> bool {
        self.left.is_none() && self.start.is_some_and(|s| now - s > 0.6)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hello,
    Language,
    Looks,
    Icons,
    Parts,
    Find,
    Artist,
    Playlist,
    Cinema,
    Subjects,
    Connection,
    Bring,
    Setup,
    Feedback,
    Thanks,
}

struct Page {
    kind: Kind,
    title: &'static str,
    about: &'static str,
    /// What the preview shows, and from which second on.
    steps: &'static [(f32, &'static str)],
    long: f32,
    color: u32,
}

const PAGES: [Page; 14] = [
    Page { kind: Kind::Hello, title: "Welcome to Yield", about: "Your music, without the noise. Set it up in a minute, and see what it can do.", steps: &[], long: 1.0, color: 0xFF7FB4E8 },
    Page { kind: Kind::Language, title: "Which language do you speak?", about: "It changes right away. You can pick another one in Settings, Appearance.", steps: &[], long: 1.0, color: 0xFF8C9BEA },
    Page { kind: Kind::Looks, title: "Make it yours", about: "Pick a look, dark or light, and a color. Dynamic takes its color from whatever is playing.", steps: &[], long: 1.0, color: 0xFFA99BE8 },
    Page { kind: Kind::Icons, title: "Down to the last icon", about: "Icon sets and logos, as big and as thick as you like. Your own icons and fonts go in Settings.", steps: &[], long: 1.0, color: 0xFFC79BE8 },
    Page { kind: Kind::Parts, title: "Your sidebar, your player", about: "Make them as big as you like. You can even move the buttons, in Settings, Sidebar.", steps: &[], long: 1.0, color: 0xFFE89BC0 },
    Page { kind: Kind::Find, title: "Find a song, keep listening", about: "Search finds songs, albums, artists and playlists.", steps: &[(0.0, "Type what you want to hear"), (5.0, "Click a song to play it"), (8.0, "Songs like it line up by themselves")], long: 14.0, color: 0xFF74C2B8 },
    Page { kind: Kind::Artist, title: "Every artist is a click away", about: "Names of artists are links, everywhere in Yield.", steps: &[(0.0, "Click an artist under a song"), (4.2, "Their page opens, with all of their music"), (7.6, "Follow them, and Yield says when something new is out")], long: 13.5, color: 0xFF8FB8F0 },
    Page { kind: Kind::Playlist, title: "Playlists in two clicks", about: "Songs, albums and queue entries all have a menu. Right-click to open it.", steps: &[(0.0, "Right-click a song"), (4.0, "Point at Add to playlist and pick one"), (8.2, "That's it, the song is in there")], long: 13.0, color: 0xFF9ACB9C },
    Page { kind: Kind::Cinema, title: "Lyrics on the big screen", about: "Cinema fills the window with the cover and the words, moving along with the song.", steps: &[(0.0, "Click the cinema button in the player"), (4.4, "The tab at the top opens its settings"), (8.4, "What you change there shows right away"), (11.9, "If a song has a video, it can play behind the words")], long: 17.5, color: 0xFFB59AE0 },
    Page { kind: Kind::Subjects, title: "Settings that make sense", about: "Everything has its place, and there's a search if you can't find it.", steps: &[(0.0, "Pick a subject on the left"), (4.4, "Change something and see it right away"), (8.8, "Try the miniplayer: it floats over your other windows")], long: 14.5, color: 0xFFE0A98F },
    Page { kind: Kind::Connection, title: "Your way to the music", about: "Most people can just go on: Yield connects like the rest of your PC, with a VPN too. If you use a proxy, for YouTube or for everything, put it in here.", steps: &[], long: 1.0, color: 0xFF8FC7A6 },
    Page { kind: Kind::Bring, title: "Bring your music with you", about: "Paste the share link of a playlist or an album, and it's in your library.", steps: &[], long: 1.0, color: 0xFF7FC4DC },
    Page { kind: Kind::Setup, title: "Or start with one of mine", about: "This is how I use Yield. Click one to try it, and click yours to go back.", steps: &[], long: 1.0, color: 0xFFFFC27A },
    Page { kind: Kind::Feedback, title: "Got an idea, or found a bug?", about: "Tell me what's missing, or what doesn't work. It only takes a minute, and it goes straight to me.", steps: &[], long: 1.0, color: 0xFF7ED6A5 },
];

/// The very last page. Every way out of the tour leads here first, and only from here does it close.
const THANKS: Page = Page { kind: Kind::Thanks, title: "Free, like everything I make", about: "No ads, no account, and nothing is locked. If you like Yield, you can support me on Patreon. That gives me more time to work on it.", steps: &[], long: 1.0, color: 0xFFFF8A8C };
const LAST: usize = PAGES.len();

/// Where people can support Yield's maker.
pub const PATREON: &str = "https://www.patreon.com/YesDev";
/// Where people say what they'd like, and what doesn't work.
pub const FEEDBACK: &str = "https://yesdev.net/yield/feedback";

fn at_page(n: usize) -> &'static Page {
    PAGES.get(n).unwrap_or(&THANKS)
}

const LEAVE: f64 = 0.45;

// ---------------------------------------------------------------- how things move

/// How far something is that goes on between two moments, slow at both ends.
fn span(t: f32, from: f32, to: f32) -> f32 {
    let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// There between two moments: it comes and goes in `e` seconds.
fn stay(t: f32, from: f32, to: f32, e: f32) -> f32 {
    span(t, from, from + e) * (1.0 - span(t, to, to + e))
}

fn mix(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

fn between(a: Rect, b: Rect, u: f32) -> Rect {
    rect(mix(a.x, b.x, u), mix(a.y, b.y, u), mix(a.w, b.w, u), mix(a.h, b.h, u))
}

/// Where something is that rests at places at given moments: (from, until, x, y).
fn along(t: f32, stops: &[(f32, f32, f32, f32)]) -> (f32, f32) {
    let mut at = (stops[0].2, stops[0].3);
    for w in stops.windows(2) {
        let u = span(t, w[0].1, w[1].0);
        if t >= w[0].1 {
            at = (mix(w[0].2, w[1].2, u), mix(w[0].3, w[1].3, u));
        }
    }
    at
}

/// A pointer that clicks at given moments. `right`: with the other button.
fn pointer(ui: &mut Ui, (x, y): (f32, f32), t: f32, clicks: &[f32], shown: f32) {
    let mut down = 0.0f32;
    for &c in clicks {
        down = down.max(stay(t, c - 0.12, c + 0.06, 0.12));
        let ring = (t - c) / 0.7;
        if (0.0..1.0).contains(&ring) {
            let o = (1.0 - ring).powi(2) * 0.55 * shown;
            let r = 5.0 + 17.0 * ease_out(ring);
            ui.g.edge(rect(x - r, y - r, 2.0 * r, 2.0 * r), r, 2.0, ui.p.accent.fade(o));
        }
    }
    let k = 1.0 - 0.16 * down;
    ui.g.push_move(scaled(k, x, y));
    let r = rect(x - 8.2, y - 5.2, 32.0, 32.0);
    for (dy, a) in [(2.4, 0.16), (1.2, 0.24)] {
        ui.g.icon_bold(&icons::POINTER, r.shift(0.0, dy), 32.0, Color::rgb(0.0, 0.0, 0.0).alpha(a * shown), 3.0);
    }
    ui.g.icon_bold(&icons::POINTER, r, 32.0, Color::hex(0xFF101014).fade(shown), 2.6);
    ui.g.icon(&icons::POINTER, r, 32.0, Color::rgb(1.0, 1.0, 1.0).fade(shown));
    ui.g.pop_move();
}

// ---------------------------------------------------------------- the tour

pub fn draw(app: &mut App, ui: &mut Ui) {
    let Some(mut tour) = app.tour.take() else { return };
    let now = ui.now;
    let start = *tour.start.get_or_insert(now);
    if tour.since == 0.0 {
        tour.since = now;
    }
    ui.busy = true; // something always moves
    let all = rect(0.0, 0.0, ui.w, ui.h);
    let here = tour.left.is_none();
    let shown = if let Some(l) = tour.left { 1.0 - ease_out(((now - l) / LEAVE) as f32) } else { ease_out(((now - start) / 0.6) as f32) };
    if !here && now - tour.left.unwrap() >= LEAVE {
        return; // it's over
    }
    if here {
        ui.wall(all);
        ui.hit(id("tour"), all);
    }
    ui.g.push_opacity(all, shown);
    ui.g.push_move(scaled(if here { 1.0 } else { 1.0 + 0.06 * (1.0 - shown) }, ui.w / 2.0, ui.h / 2.0));
    back(app, ui, &mut tour);
    let went = (now - tour.since) as f32;
    let next = tour.from.is_none_or(|f| f <= tour.page);
    let side = if next { 1.0 } else { -1.0 };
    if let Some(f) = tour.from.filter(|_| went < 0.3) {
        let u = ease_out(went / 0.3);
        let mouse = std::mem::replace(&mut ui.mouse, (-1.0, -1.0));
        ui.off = true;
        ui.g.push_move(moved(-70.0 * u * side, 0.0));
        ui.g.push_opacity(all, (1.0 - u).powi(2));
        page(app, ui, &mut tour, f, 100.0, side);
        ui.g.pop_layer();
        ui.g.pop_move();
        ui.off = false;
        ui.mouse = mouse;
    }
    let come = tour.ahead + went - if tour.from.is_some() { 0.16 } else { 0.25 };
    let at = tour.page;
    let mut to = page(app, ui, &mut tour, at, come, side);
    to = foot(app, ui, &tour, here).or(to);
    let glass = ui.p;
    window(app, ui);
    ui.p = glass;
    ui.g.pop_move();
    ui.g.pop_layer();
    if here {
        for k in ui.keys.iter().map(|k| k.key).collect::<Vec<_>>() {
            match k {
                Key::Right | Key::Enter if ui.focus.is_none() => to = to.or(Some(tour.page + 1)),
                Key::Left if ui.focus.is_none() => to = to.or(Some(tour.page.wrapping_sub(1).min(tour.page))),
                _ => {}
            }
        }
        if app.overlay != Overlay::Welcome {
            // Escape, or another way out
            to = Some(if tour.page < LAST { LAST } else { LAST + 1 });
        }
        match to {
            Some(n) if n > LAST => {
                tour.left = Some(now);
                if app.overlay == Overlay::Welcome {
                    app.overlay = Overlay::None;
                }
                ui.focus = None;
                app.set.welcomed = true;
                app.save_settings();
            }
            Some(n) if n != tour.page => {
                (tour.from, tour.page, tour.since) = (Some(tour.page), n, now);
                ui.focus = None;
                if at_page(n).kind == Kind::Setup {
                    tour.choice = None; // (what there is to pick from may have changed)
                }
                if n == LAST {
                    // (Closing Yield here doesn't bring the tour back.)
                    app.overlay = Overlay::Welcome;
                    app.set.welcomed = true;
                    app.save_settings();
                }
            }
            _ => {}
        }
    }
    app.tour = Some(tour);
}

fn window(app: &mut App, ui: &mut Ui) {
    crate::screens::window_buttons(app, ui, ui.w - 10.0, 9.0);
}

/// Soft light in the page's color, and a few slow waves.
fn back(app: &mut App, ui: &mut Ui, tour: &mut Tour) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    let own = at_page(tour.page).color;
    // (Where the look is picked, it's in the color that's picked.)
    let want = if [Kind::Looks, Kind::Icons, Kind::Parts, Kind::Setup].contains(&at_page(tour.page).kind) { app.accent(false).mix(Color::hex(own), 0.25) } else { Color::hex(own) };
    let c = match tour.hue {
        Some(h) => h.mix(want, 1.0 - (-ui.dt * 2.2).exp()),
        None => want,
    };
    tour.hue = Some(c);
    let light = ui.p.light;
    let ground = if light { Color::hex(0xFFF3F4F7) } else { Color::hex(0xFF090A0E) };
    ui.g.fill(all, 0.0, ground.mix(c, if light { 0.10 } else { 0.05 }));
    let t = ui.now as f32;
    let (w, h) = (ui.w, ui.h);
    let much = if light { 0.42 } else { 0.24 };
    let (hue, s, l) = look::to_hsl(c);
    let near = |by: f32| look::from_hsl((hue + by).rem_euclid(360.0), s, l);
    ui.g.glow(w * (0.16 + 0.05 * (t * 0.11).sin()), h * (0.10 + 0.06 * (t * 0.09).cos()), w * 0.62, h * 0.85, all, c.alpha(much));
    ui.g.glow(w * (0.90 + 0.04 * (t * 0.08).cos()), h * (0.96 + 0.05 * (t * 0.10).sin()), w * 0.58, h * 0.80, all, near(38.0).alpha(much * 0.8));
    // The waves at the bottom.
    for i in 0..4 {
        let f = i as f32;
        let n = 48;
        let points: Vec<(f32, f32)> = (0..=n).map(|k| {
            let u = k as f32 / n as f32;
            let y = (u * TAU * (0.9 + 0.22 * f) + t * (0.17 + 0.05 * f) + f * 1.4).sin() * 0.6 + (u * TAU * (1.9 - 0.2 * f) - t * 0.12 + f).sin() * 0.4;
            (u * w, h - 74.0 - 9.0 * f + y * (17.0 + 6.0 * f))
        }).collect();
        ui.g.polyline(&points, 1.4, c.alpha(if light { 0.34 } else { 0.20 } - 0.035 * f), Some((h, c.alpha(if light { 0.055 } else { 0.028 }))));
    }
}

/// The dots, and the ways on.
fn foot(app: &mut App, ui: &mut Ui, tour: &Tour, here: bool) -> Option<usize> {
    let mut to = None;
    let p = ui.p;
    let y = ui.h - 66.0;
    let (n, last) = (tour.page, PAGES.len() - 1);
    if n == LAST {
        return None; // (its buttons are on the page)
    }
    // Where it is, as a pill between dots.
    let gap = 16.0;
    let wide = gap * last as f32 + 18.0;
    let mut x = ui.w / 2.0 - wide / 2.0;
    for i in 0..=last {
        let on = ui.glide(id(("tour dot", i)), if i == n { 1.0 } else { 0.0 }, 380.0);
        let b = rect(x - 4.0, y + 8.0, gap + 18.0 * on, 20.0);
        let got = ui.press(id(("tour to", i)), b);
        let lit = ui.glide(id(("tour lit", i)), if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.g.fill(rect(x, y + 14.5, 7.0 + 18.0 * on, 7.0), 3.5, p.text.alpha(0.22 + 0.25 * lit).mix(p.text, on));
        x += gap + 18.0 * on;
        if got.clicked {
            to = Some(i);
        }
    }
    if n > 0 {
        let words = t("Back");
        let w = ui.pill_width(words, false).max(92.0);
        if ui.pill(id("tour back"), words, None, rect(40.0, y, w, 38.0), false) {
            to = Some(n - 1);
        }
    }
    if n < last {
        // (A link that's there is taken along on the way.)
        let brings = at_page(n).kind == Kind::Bring && links::parse(&app.import.text).is_some();
        let words = t(if n == 0 { "Let's go" } else if brings { "Import" } else { "Next" });
        let w = ui.pill_width(words, false).max(112.0);
        if ui.pill(id("tour next"), words, None, rect(ui.w - 40.0 - w, y, w, 38.0), true) {
            if brings {
                app.import();
            }
            to = Some(n + 1);
        }
        let skip = t("Skip the tour");
        let sw = ui.g.measure(skip, &Font::new(13.0, 600), 0.0).0;
        if crate::screens::link(ui, id("tour skip"), skip, rect(ui.w - 40.0 - w - 22.0 - sw, y + 10.0, sw + 4.0, 19.0), 13.0) {
            to = Some(LAST);
        }
    } else {
        let words = t("Next");
        let w = ui.pill_width(words, false).max(112.0);
        if ui.pill(id("tour next"), words, None, rect(ui.w - 40.0 - w, y, w, 38.0), true) {
            to = Some(LAST);
        }
    }
    to.filter(|_| here)
}

/// Comes in from the side it's on, a little after what's before it.
fn enter(ui: &mut Ui, come: f32, order: f32, side: f32, r: Rect, f: impl FnOnce(&mut Ui)) {
    let u = ease_out((come - order * 0.09) / 0.55);
    if u <= 0.0 {
        return;
    }
    if u >= 1.0 {
        return f(ui);
    }
    ui.g.push_move(moved(46.0 * side * (1.0 - u), 14.0 * (1.0 - u)));
    ui.g.push_opacity(r.inset(-60.0), u);
    f(ui);
    ui.g.pop_layer();
    ui.g.pop_move();
}

fn page(app: &mut App, ui: &mut Ui, tour: &mut Tour, n: usize, come: f32, side: f32) -> Option<usize> {
    let pg = at_page(n);
    let p = ui.p;
    match pg.kind {
        Kind::Thanks => return thanks(ui, pg, come),
        Kind::Hello => hello(ui, pg, come),
        Kind::Language => language(app, ui, pg, come, side),
        Kind::Looks => looks(app, ui, pg, come, side),
        Kind::Icons => sets(app, ui, pg, come, side),
        Kind::Parts => parts(app, ui, pg, come, side),
        Kind::Connection => connection(app, ui, pg, come, side),
        Kind::Bring => return bring(app, ui, pg, come, side).then_some(n + 1),
        Kind::Setup => setup(app, ui, tour, pg, come, side),
        Kind::Feedback => feedback(ui, pg, come, side),
        _ => {
            // Words on the left, the preview on the right.
            let high = ui.h - 66.0 - 100.0;
            let left = (ui.w * 0.30).clamp(290.0, 400.0);
            let gap = (ui.w * 0.045).clamp(34.0, 80.0);
            let mut dw = (ui.w - left - gap - 88.0).min(900.0);
            dw = dw.min((high - 10.0) / DEMO.1 * DEMO.0);
            let dh = dw / DEMO.0 * DEMO.1;
            let x = ((ui.w - left - gap - dw) / 2.0).max(40.0);
            let cy = 58.0 + high / 2.0;
            let demo = rect(x + left + gap, cy - dh / 2.0, dw, dh);
            let t0 = (come - 0.7).max(0.0) % pg.long;
            let (big, small) = (Font { display: true, ..Font::new(32.0, 700) }.wrap(0), Font::new(15.0, 500).wrap(0));
            let (th, ah) = (ui.g.measure(t(pg.title), &big, left).1, ui.g.measure(t(pg.about), &small, left).1);
            let sf = Font::new(14.5, 600).wrap(0);
            let highs: Vec<f32> = pg.steps.iter().map(|s| ui.g.measure(t(s.1), &sf, left - 62.0).1.max(20.0) + 24.0).collect();
            let total = th + 10.0 + ah + 26.0 + highs.iter().sum::<f32>() + 8.0 * (highs.len() - 1) as f32;
            let mut y = (cy - total / 2.0).max(56.0);
            enter(ui, come, 0.0, side, rect(x, y, left, th), |ui| { ui.g.text(t(pg.title), rect(x, y, left, th + 8.0), &big, p.text); });
            y += th + 10.0;
            enter(ui, come, 1.0, side, rect(x, y, left, ah), |ui| { ui.g.text(t(pg.about), rect(x, y, left, ah + 8.0), &small, p.subtle); });
            y += ah + 26.0;
            let step = pg.steps.iter().rposition(|s| t0 >= s.0).unwrap_or(0);
            for (i, (s, h)) in pg.steps.iter().zip(&highs).enumerate() {
                let r = rect(x, y, left, *h);
                let on = ui.glide(id(("tour step", n, i)), if i == step { 1.0 } else { 0.0 }, 420.0);
                enter(ui, come, 2.0 + i as f32, side, r, |ui| {
                    ui.g.fill(r, 14.0, p.text.alpha(0.075 * on));
                    let (cx, cy) = (r.x + 25.0, r.y + 22.0);
                    ui.g.circle(cx, cy, 11.5, p.text.alpha(0.10).mix(p.accent, on));
                    ui.g.text_mid(&(i + 1).to_string(), rect(cx - 12.0, cy - 12.0, 24.0, 24.0), &Font::new(12.0, 700).center(), p.text.mix(p.on_accent, on));
                    ui.g.text(t(s.1), rect(r.x + 48.0, r.y + 12.0, left - 62.0, r.h), &sf, p.subtle.mix(p.text, on));
                    // How far this step is.
                    let end = pg.steps.get(i + 1).map_or(pg.long, |n| n.0);
                    let part = ((t0 - s.0) / (end - s.0)).clamp(0.0, 1.0);
                    if on > 0.02 {
                        ui.g.fill(rect(r.x + 48.0, r.bottom() - 6.0, (left - 62.0) * part, 2.0), 1.0, p.accent.fade(on * 0.7));
                    }
                });
                y += h + 8.0;
            }
            enter(ui, come, 2.0, side, demo, |ui| show(app, ui, demo, pg.kind, t0, pg.long));
        }
    }
    None
}

fn hello(ui: &mut Ui, pg: &Page, come: f32) {
    let p = ui.p;
    let (cx, cy) = (ui.w / 2.0, ui.h / 2.0 - 74.0);
    // Rings go out from the logo, like sound.
    for i in 0..3 {
        let u = ((come * 0.22 + i as f32 / 3.0) % 1.0).max(0.0);
        let r = 62.0 + 170.0 * u;
        ui.g.edge(rect(cx - r, cy - r, 2.0 * r, 2.0 * r), r, 1.4, p.text.alpha(0.16 * (1.0 - u).powi(2) * span(come, 0.3, 1.3)));
    }
    let u = ((come - 0.05) / 0.9).clamp(0.0, 1.0);
    let v = 1.0 - u;
    let pop = 1.0 - v * v * (2.4 * v - 1.4); // a little too far, and back
    let breathe = 1.0 + 0.018 * (come * 1.3).sin();
    ui.g.push_move(scaled((0.5 + 0.5 * pop) * breathe, cx, cy));
    ui.g.push_move(turned(-60.0 * (1.0 - ease_out(u)), cx, cy));
    ui.g.mark(rect(cx - 56.0, cy - 52.0, 112.0, 104.0), p.text.fade(span(come, 0.05, 0.45)));
    ui.g.pop_move();
    ui.g.pop_move();
    let r = rect(cx - 380.0, cy + 86.0, 760.0, 60.0);
    enter(ui, come, 3.5, 0.0, r, |ui| { ui.g.text(t(pg.title), r, &Font { display: true, stretch: 1.12, ..Font::new(44.0, 800) }.center(), p.text); });
    let r = rect(cx - 290.0, cy + 150.0, 580.0, 60.0);
    enter(ui, come, 5.5, 0.0, r, |ui| { ui.g.text(t(pg.about), r, &Font::new(16.0, 500).center().wrap(0), p.subtle); });
}

/// Yield is free. Who wants to can say thanks.
fn thanks(ui: &mut Ui, pg: &Page, come: f32) -> Option<usize> {
    let p = ui.p;
    let red = Color::hex(0xFFFF5A5F);
    let (big, small) = (Font { display: true, ..Font::new(36.0, 700) }.center().wrap(0), Font::new(16.0, 500).center().wrap(0));
    let (tw, aw) = (680.0f32.min(ui.w - 80.0), 540.0f32.min(ui.w - 80.0));
    let (th, ah) = (ui.g.measure(t(pg.title), &big, tw).1, ui.g.measure(t(pg.about), &small, aw).1);
    let tall = 112.0 + 30.0 + th + 14.0 + ah + 34.0 + 46.0;
    let mut y = ((ui.h - tall) / 2.0).max(56.0);
    let cx = ui.w / 2.0;
    // A big heart, with a few small ones rising from it.
    let b = rect(cx - 56.0, y, 112.0, 112.0);
    for i in 0..5 {
        let f = i as f32;
        let u = ((come - 0.9) * 0.24 + f * 0.2).rem_euclid(1.0);
        let o = span(come, 0.9, 1.8) * stay(u, 0.02, 0.72, 0.22);
        let x = cx + (f - 2.0) * 21.0 + (u * 5.0 + f * 1.7).sin() * 9.0;
        let s = 11.0 + 3.0 * ((i * 7) % 3) as f32;
        ui.g.icon(&icons::HEART_FULL, rect(x - 12.0, b.y - 6.0 - 74.0 * u, 24.0, 24.0), s, red.alpha(0.75 * o));
    }
    let v = 1.0 - ((come - 0.05) / 0.8).clamp(0.0, 1.0);
    let pop = 1.0 - v * v * (2.4 * v - 1.4); // a little too far, and back
    ui.g.push_move(scaled((0.6 + 0.4 * pop) * (1.0 + 0.012 * (come * 1.5).sin()), cx, b.mid().1));
    ui.g.push_opacity(b.inset(-50.0), span(come, 0.05, 0.4));
    ui.g.shadow(b, 32.0, 30.0, 12.0, if p.light { 0.16 } else { 0.4 });
    ui.g.fill(b, 32.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF17181C).mix(red, 0.06) });
    ui.g.edge(b, 32.0, 1.0, red.alpha(0.4));
    ui.g.icon(&icons::HEART_FULL, b, 62.0, red);
    ui.g.pop_layer();
    ui.g.pop_move();
    y += 112.0 + 30.0;
    let r = rect(cx - tw / 2.0, y, tw, th + 8.0);
    enter(ui, come, 2.0, 0.0, r, |ui| { ui.g.text(t(pg.title), r, &big, p.text); });
    y += th + 14.0;
    let r = rect(cx - aw / 2.0, y, aw, ah + 8.0);
    enter(ui, come, 3.0, 0.0, r, |ui| { ui.g.text(t(pg.about), r, &small, p.subtle); });
    y += ah + 34.0;
    let (give, on) = (t("Support me on Patreon"), t("Start listening"));
    let (gw, ow) = (ui.pill_width(give, true).max(200.0), ui.pill_width(on, false).max(150.0));
    let x = cx - (gw + 12.0 + ow) / 2.0;
    let mut to = None;
    let r = rect(x, y, gw + 12.0 + ow, 46.0);
    enter(ui, come, 4.5, 0.0, r, |ui| {
        if ui.pill(id("tour patreon"), give, Some(&icons::HEART_FULL), rect(x, y, gw, 46.0), true) {
            crate::win::open(PATREON);
        }
        if ui.pill(id("tour done"), on, None, rect(x + gw + 12.0, y, ow, 46.0), false) {
            to = Some(LAST + 1);
        }
    });
    to
}

/// A page's title over what's in the middle; returns where that starts.
fn title(ui: &mut Ui, pg: &Page, come: f32, side: f32, top: f32) -> f32 {
    let p = ui.p;
    let w = 640.0;
    let r = rect(ui.w / 2.0 - w / 2.0, top, w, 48.0);
    enter(ui, come, 0.0, side, r, |ui| { ui.g.text(t(pg.title), r, &Font { display: true, ..Font::new(33.0, 700) }.center(), p.text); });
    let f = Font::new(15.0, 500).center().wrap(0);
    let r = rect(ui.w / 2.0 - w / 2.0, top + 49.0, w, 50.0);
    enter(ui, come, 1.0, side, r, |ui| { ui.g.text(t(pg.about), r, &f, p.subtle); });
    top + 49.0 + ui.g.measure(t(pg.about), &f, w).1
}

fn language(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let p = ui.p;
    // Four in a row at most, and a shorter row in the middle.
    const ROW: usize = 4;
    let (cw, ch, gap) = (206.0, 92.0, 14.0);
    let tall = 78.0 + 34.0 + 2.0 * ch + gap + 14.0 + 48.0;
    let top = ((ui.h - 66.0 - tall) / 2.0).max(52.0);
    let y = title(ui, pg, come, side, top) + 34.0;
    let mut pick = None;
    for (i, (code, name, _)) in LANGUAGES.iter().enumerate() {
        let hello = match *code { "de" => "Hallo", "es" => "Hola", "fr" => "Bonjour", "it" => "Ciao", "pt" => "Olá", "ru" => "Привет", _ => "Hello" };
        let here = (LANGUAGES.len() - i / ROW * ROW).min(ROW) as f32;
        let x = ui.w / 2.0 - (here * (cw + gap) - gap) / 2.0;
        let b = rect(x + (i % ROW) as f32 * (cw + gap), y + (i / ROW) as f32 * (ch + gap), cw, ch);
        let k = id(("tour language", i));
        let got = ui.press(k, b);
        let on = ui.glide(k, if app.set.language == *code { 1.0 } else { 0.0 }, 300.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 200.0);
        enter(ui, come, 2.0 + i as f32 * 0.6, side, b, |ui| {
            ui.g.push_move(scaled(1.0 + 0.018 * over, b.mid().0, b.mid().1));
            ui.g.fill(b, 18.0, p.text.alpha(0.06 + 0.04 * over + 0.03 * on));
            ui.g.edge(b, 18.0, 1.0 + on, p.text.alpha(0.09).mix(p.text.alpha(0.9), on));
            ui.g.text(hello, rect(b.x + 20.0, b.y + 17.0, b.w - 40.0, 32.0), &Font { display: true, ..Font::new(22.0, 700) }, p.text);
            ui.g.text(name, rect(b.x + 20.0, b.y + 52.0, b.w - 40.0, 20.0), &Font::new(13.5, 500), p.subtle);
            ui.g.pop_move();
        });
        if got.clicked {
            pick = Some(*code);
        }
    }
    let words = t(SAME);
    let w = ui.pill_width(words, false) + 10.0;
    let b = rect(ui.w / 2.0 - w / 2.0, y + 2.0 * ch + gap + 18.0, w, 36.0);
    enter(ui, come, 6.0, side, b, |ui| {
        if ui.pill(id("tour windows"), words, None, b, app.set.language == "windows") {
            pick = Some("windows");
        }
    });
    if let Some(code) = pick {
        app.set.language = code.into();
        crate::lang::set(code);
        app.save_settings();
    }
}

/// How the internet is reached.
fn connection(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let tall = title_high(ui, pg) + 34.0 + 94.0 + 24.0 + 116.0;
    let top = ((ui.h - 66.0 - tall) / 2.0).max(52.0);
    let y = title(ui, pg, come, side, top) + 34.0;
    crate::proxy::cards(app, ui, y, |ui, order, b, f| enter(ui, come, order, side, b, f));
}

fn looks(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let p = ui.p;
    let mut s = app.set.clone();
    let mut hit = false;
    let room = ui.h - 66.0 - 52.0 - 78.0;
    let ph = ((room - 190.0) / 1.0).clamp(150.0, 250.0);
    let pw = ph * 1.62;
    let tall = 78.0 + 24.0 + ph + 36.0 + 26.0 + 36.0 + 22.0 + 58.0;
    let top = ((ui.h - 66.0 - tall) / 2.0).max(48.0);
    let y = title(ui, pg, come, side, top) + 24.0;
    let light = app.is_light();
    let color = |c: &str| look::parse_color(c).unwrap_or_default();
    let dynamic = (Color::hex(0xFF9DC3F2), Color::hex(0xFF141A2C));
    let picked = if s.look_color_mode != "theme" && s.backdrop_mode != "color" { None } else { settings::THEMES.iter().find(|c| Some(c.0) == s.theme_id.as_deref()) };
    let now = picked.map_or(dynamic, |c| (color(c.2), color(c.3)));
    let x = ui.w / 2.0 - pw - 11.0;
    for (n, (key, name)) in [("halftone", "Halftone"), ("glass", "Liquid glass")].into_iter().enumerate() {
        let b = rect(x + n as f32 * (pw + 22.0), y, pw, ph + 30.0);
        let k = id(("tour look", n));
        let got = ui.press(k, b);
        let on = ui.glide(k, if s.look == key { 1.0 } else { 0.0 }, 260.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 200.0);
        enter(ui, come, 2.0 + n as f32, side, b, |ui| {
            let r = rect(b.x, b.y, pw, ph);
            ui.g.push_move(scaled(1.0 + 0.012 * over, r.mid().0, r.mid().1));
            settings::preview(ui, r, n == 0, light, now, on);
            ui.g.pop_move();
            ui.g.text(t(name), rect(b.x, r.bottom() + 9.0, pw, 20.0), &Font::new(14.0, 600 + (100.0 * on) as u16 / 100 * 100).center(), p.subtle.mix(p.text, on));
        });
        if got.clicked && s.look != key {
            s.look = key.into();
            hit = true;
        }
    }
    // Dark or light.
    let y = y + ph + 46.0;
    let r = rect(ui.w / 2.0 - 180.0, y, 360.0, 38.0);
    enter(ui, come, 4.0, side, r, |ui| {
        ui.g.fill(r, 19.0, p.text.alpha(0.07));
        let all = [("dark", "Dark", &icons::MOON), ("light", "Light", &icons::SUN), ("windows", SAME, &icons::PALETTE)];
        let wide = [92.0, 92.0, 176.0];
        let at = |n: usize| r.x + wide[..n].iter().sum::<f32>();
        let on = all.iter().position(|a| a.0 == s.light_mode).unwrap_or(0);
        let (ax, aw) = (ui.glide(id("tour light x"), at(on) - r.x, 300.0), ui.glide(id("tour light w"), wide[on], 300.0));
        ui.g.fill(rect(r.x + ax + 3.0, r.y + 3.0, aw - 6.0, r.h - 6.0), 16.0, p.text.alpha(0.14));
        for (n, (key, name, _)) in all.into_iter().enumerate() {
            let b = rect(at(n), r.y, wide[n], r.h);
            let got = ui.press(id(("tour light", n)), b);
            let lit = ui.glide(id(("tour light", n)), if n == on || got.hover { 1.0 } else { 0.0 }, 200.0);
            ui.g.text_mid(t(name), b, &Font::new(13.5, 600).center(), p.subtle.mix(p.text, lit));
            if got.clicked && s.light_mode != key {
                s.light_mode = key.into();
                hit = true;
            }
        }
    });
    // A color.
    let y = y + 38.0 + 22.0;
    let n = settings::THEMES.len() + 1;
    let step = 46.0;
    let x = ui.w / 2.0 - step * n as f32 / 2.0;
    for i in 0..n {
        let theme = i.checked_sub(1).map(|i| &settings::THEMES[i]);
        let c = (x + step * (i as f32 + 0.5), y + 16.0);
        let b = rect(c.0 - step / 2.0, c.1 - 20.0, step, 40.0);
        let k = id(("tour theme", i));
        let got = ui.press(k, b);
        let on = ui.glide(k, if theme.map(|t| t.0) == picked.map(|t| t.0) { 1.0 } else { 0.0 }, 260.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 180.0);
        enter(ui, come, 5.0 + 0.4 * i as f32, side, b, |ui| {
            let r = 13.0 + 1.6 * over;
            let o = rect(c.0 - r, c.1 - r, 2.0 * r, 2.0 * r);
            match theme {
                Some(th) => ui.g.circle(c.0, c.1, r, color(th.2)),
                None => ui.g.fill_fade(o, r, (o.x, o.y), (o.right(), o.bottom()), &[(0.0, Color::hex(0xFF7FD6E8)), (0.5, Color::hex(0xFFA78BF0)), (1.0, Color::hex(0xFFF29AA8))]),
            }
            ui.g.edge(o, r, 1.0, p.text.alpha(0.14));
            ui.g.edge(o.inset(-4.0), r + 4.0, 2.0, p.text.fade(on));
        });
        if got.hover {
            ui.tip(k, b, theme.map_or(t("Dynamic"), |c| t(c.1)));
        }
        if got.clicked {
            settings::use_theme(&mut s, theme.map(|c| crate::app::ColorTheme { id: c.0.into(), name: t(c.1).into(), main: c.2.into(), second: c.3.into(), is_own: false }).as_ref());
            hit = true;
        }
    }
    if hit {
        app.set = s;
        app.reload_look();
        app.save_settings();
    }
}

// ---------------------------------------------------------------- everything that can be made one's own

/// How high a row to set something with is, and what's between two of them.
const ROW: (f32, f32) = (42.0, 8.0);

/// How high a page's title is, with what's under it.
fn title_high(ui: &mut Ui, pg: &Page) -> f32 {
    49.0 + ui.g.measure(t(pg.about), &Font::new(15.0, 500).center().wrap(0), 640.0).1
}

/// Where things go on a page with Yield in small on the left, and `high` of what's to set on the right.
fn halves(ui: &mut Ui, pg: &Page, come: f32, side: f32, high: f32) -> (Rect, Rect) {
    let wide = (ui.w - 80.0).min(1240.0);
    let gap = 34.0;
    let head = title_high(ui, pg) + 26.0;
    let room = (ui.h - 66.0 - 44.0 - head - 14.0).max(high);
    let w = ((wide - gap) * 0.575).min(room / picture::SIZE.1 * picture::SIZE.0);
    let h = w / picture::SIZE.0 * picture::SIZE.1;
    let tall = h.max(high);
    let top = ((ui.h - 66.0 - tall - head) / 2.0).max(44.0);
    let y = title(ui, pg, come, side, top) + 26.0;
    let x = (ui.w - wide) / 2.0;
    (rect(x, y + (tall - h) / 2.0, w, h), rect(x + w + gap, y + (tall - high) / 2.0, wide - gap - w, high))
}

/// The row at the top of `r`, which is one row shorter then.
fn next(r: &mut Rect) -> Rect {
    let b = rect(r.x, r.y, r.w, ROW.0);
    r.y += ROW.0 + ROW.1;
    b
}

/// A row's name; returns where the rest of it is.
fn named(ui: &mut Ui, b: Rect, name: &str, room: f32) -> Rect {
    let p = ui.p;
    ui.g.fill(b, 12.0, p.text.alpha(0.05));
    ui.g.text_mid(t(name), rect(b.x + 15.0, b.y, (b.w - room - 34.0).max(1.0), b.h), &Font::new(13.5, 600), p.text);
    rect(b.right() - 12.0 - room, b.y, room, b.h)
}

fn slide(ui: &mut Ui, b: Rect, name: &str, v: &mut f64, (from, to, step): (f64, f64, f64), unit: &str) -> bool {
    let r = named(ui, b, name, (b.w * 0.5).min(236.0));
    let (got, _) = ui.slider(id(("tour slide", name)), rect(r.x, r.mid().1 - 8.0, r.w - 56.0, 16.0), ((*v - from) / (to - from)) as f32);
    let new = got.map_or(*v, |g| (((from + g as f64 * (to - from)) / step).round() * step).clamp(from, to));
    let hit = (new - *v).abs() > step / 4.0;
    if hit {
        *v = new;
    }
    let c = ui.p.text;
    ui.g.text_mid(&format!("{:.0}{unit}", *v), rect(r.right() - 52.0, r.y, 50.0, r.h), &Font::new(13.0, 700).right(), c);
    hit
}

fn turn(ui: &mut Ui, b: Rect, name: &str, on: &mut bool) -> bool {
    let r = named(ui, b, name, 42.0);
    let hit = ui.toggle(id(("tour turn", name)), r.right() - 40.0, r.mid().1 - 12.0, *on);
    *on ^= hit;
    hit
}

fn choose(ui: &mut Ui, b: Rect, name: &str, at: &mut String, all: &[(&str, &str)]) -> bool {
    let w = settings::segments_width(ui, all);
    let r = named(ui, b, name, w - 8.0);
    settings::segments(ui, id(("tour choose", name)), r.right() - w + 8.0, b.y + 3.0, at, all)
}

/// Small pictures side by side to pick from, under their name and what's picked. `draw` draws one in its place.
fn shelf(ui: &mut Ui, r: Rect, name: &str, all: &[(&str, &str)], at: &mut String, mut draw: impl FnMut(&mut Ui, &str, Rect)) -> bool {
    let p = ui.p;
    let now = all.iter().find(|a| a.0 == *at).map_or("", |a| t(a.1));
    ui.g.text(t(name), rect(r.x + 2.0, r.y, r.w * 0.6, 20.0), &Font::new(13.5, 600), p.text);
    ui.g.text(now, rect(r.right() - r.w * 0.4 - 2.0, r.y, r.w * 0.4, 20.0), &Font::new(13.0, 500).right(), p.subtle);
    let gap = 8.0;
    let w = (r.w - gap * (all.len() - 1) as f32) / all.len() as f32;
    let mut hit = false;
    for (i, (key, name)) in all.iter().enumerate() {
        let b = rect(r.x + i as f32 * (w + gap), r.y + 26.0, w, r.h - 26.0);
        let k = id(("tour shelf", name, i));
        let got = ui.press(k, b);
        let on = ui.glide(k, if at == key { 1.0 } else { 0.0 }, 240.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 180.0);
        ui.g.fill(b, 12.0, p.text.alpha(0.05 + 0.05 * over));
        ui.g.edge(b, 12.0, 2.0, p.accent.fade(on));
        draw(ui, key, b);
        if got.hover {
            ui.tip(k, b, t(name));
        }
        if got.clicked && at != key {
            *at = key.to_string();
            hit = true;
        }
    }
    hit
}

/// The icons and the logo.
fn sets(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let (small, r) = halves(ui, pg, come, side, 78.0 + 12.0 + 72.0 + 12.0 + 3.0 * ROW.0 + 2.0 * ROW.1);
    let mut s = app.set.clone();
    let mut hit = false;
    enter(ui, come, 2.0, side, small, |ui| picture::draw(app, ui, small, &s, come, "tour icons"));
    enter(ui, come, 3.0, side, r, |ui| {
        let all: Vec<(&str, &str)> = icon_sets::SETS.iter().map(|s| (s.id, s.name)).collect();
        let c = ui.p.text;
        hit |= shelf(ui, rect(r.x, r.y, r.w, 78.0), "Icon sets", &all, &mut s.icon_set, |ui, set, b| {
            let step = (b.w * 0.42).min(22.0);
            for (i, key) in ["Home", "Library", "Search", "Settings"].into_iter().enumerate() {
                let look = icon_sets::of(app, set, key);
                let at = ((i % 2) as f32 - 0.5, (i / 2) as f32 - 0.5);
                let (x, y) = b.mid();
                icon_sets::draw(app, ui, look, rect(x + at.0 * step - 11.0, y + at.1 * 21.0 - 11.0, 22.0, 22.0), 13.0, c, 0.4);
            }
        });
        hit |= shelf(ui, rect(r.x, r.y + 90.0, r.w, 72.0), "Yield's logo", &logo::STYLES, &mut s.logo, |ui, style, b| logo::draw(app, ui, style, b.center(28.6, 26.0)));
        let mut left = rect(r.x, r.y + 174.0, r.w, r.h);
        // (One slider for all of them here. Each place has its own in Settings.)
        let (mut size, mut thick) = (s.sidebar_icons.size, s.sidebar_icons.weight);
        if slide(ui, next(&mut left), "Icon size", &mut size, icon_sets::SIZES, "%") {
            (s.sidebar_icons.size, s.player_icons.size, s.control_icons.size) = (size, size, size);
            hit = true;
        }
        if slide(ui, next(&mut left), "Icon thickness", &mut thick, icon_sets::THICK, "%") {
            (s.sidebar_icons.weight, s.player_icons.weight, s.control_icons.weight) = (thick, thick, thick);
            hit = true;
        }
        let mut colored = look::from_cover(&s.sidebar_icons.color) > 0;
        if turn(ui, next(&mut left), "Colors from the song's cover", &mut colored) {
            let c = |v: &str| if colored { v.to_string() } else { String::new() };
            (s.sidebar_icons.color, s.player_icons.color) = (c("dynamic1"), c("dynamic1"));
            (s.logo_fill, s.logo_fade_from, s.logo_fade_to) = (if colored { "fade" } else { "flat" }.into(), c("dynamic1"), c("dynamic2"));
            hit = true;
        }
    });
    if hit {
        app.set = s;
        app.save_settings();
    }
}

/// The sidebar, the player and what's on Home.
fn parts(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let (small, r) = halves(ui, pg, come, side, 6.0 * ROW.0 + 5.0 * ROW.1);
    let mut s = app.set.clone();
    let mut hit = false;
    enter(ui, come, 2.0, side, small, |ui| picture::draw(app, ui, small, &s, come, "tour parts"));
    enter(ui, come, 3.0, side, r, |ui| {
        let mut left = r;
        let mut now = if s.sidebar_collapsed { "closed" } else { "open" }.to_string();
        if choose(ui, next(&mut left), "Sidebar", &mut now, &[("open", "With names"), ("closed", "Just icons")]) {
            s.sidebar_collapsed = now == "closed";
            hit = true;
        }
        hit |= slide(ui, next(&mut left), "Player bar", &mut s.bar_size, bar::SIZES, "%");
        // (There's no line when the whole bar is one.)
        let b = next(&mut left);
        let lined = ui.glide(id("tour lined"), if s.bar_fills { 0.4 } else { 1.0 }, 200.0);
        ui.g.push_opacity(b, lined);
        let off = ui.off;
        ui.off |= s.bar_fills;
        hit |= slide(ui, b, "Progress bar", &mut s.bar_line, bar::LINES, "");
        ui.off = off;
        ui.g.pop_layer();
        hit |= turn(ui, next(&mut left), "Use the whole bar as progress bar", &mut s.bar_fills);
        hit |= choose(ui, next(&mut left), "Visualizer", &mut s.home_visual, &[("wave", "Waves"), ("bars", "Bars"), ("dots", "Dots")]);
        hit |= turn(ui, next(&mut left), "Music videos behind Cinema", &mut s.cinema_video);
    });
    if hit {
        app.set = s;
        app.save_settings();
    }
}

/// Theirs next to the ones of who makes Yield: a click puts one on, and another one takes it back.
fn setup(app: &mut App, ui: &mut Ui, tour: &mut Tour, pg: &Page, come: f32, side: f32) {
    if tour.choice.is_none() {
        let now = app.usual_settings();
        let on = app.makers_config().map_or(0, |n| n + 1);
        let [first, second, came] = config::with_everyones(&now);
        if on == 0 {
            tour.mine = Some(Box::new(now));
        }
        let own = tour.mine.is_some();
        tour.choice = Some(Box::new(Choice { on, left: tour.mine.as_ref().map_or(came, |m| (**m).clone()), own, makers: [first, second] }));
    }
    let Some(mut c) = tour.choice.take() else { return };
    let p = ui.p;
    const MANY: usize = config::MAKERS + 1;
    let gap = 26.0;
    let all = [
        (if c.own { "Yours" } else { "Yield" }, if c.own { "What you picked so far" } else { "The way it comes" }, &c.left),
        ("YesDev's", "Solid icons, a bigger player, and colors from every cover", &c.makers[0]),
        ("Liquid Glass Slop", "Dark glass, a background that moves, and the whole player as progress bar", &c.makers[1]),
    ];
    // (What they're about takes more lines in a small window.)
    let small = Font::new(13.0, 500).center().wrap(2);
    let head = title_high(ui, pg) + 26.0;
    let room = |lines: f32| (ui.h - 66.0 - 44.0 - head - 39.0 - lines - 44.0).max(180.0);
    let wide = |high: f32| ((ui.w - 80.0 - gap * (MANY - 1) as f32) / MANY as f32).min(high / picture::SIZE.1 * picture::SIZE.0).min(560.0);
    let guess = wide(room(36.0));
    let lines = all.iter().map(|a| ui.g.measure(t(a.1), &small, guess).1).fold(18.0, f32::max);
    let w = wide(room(lines));
    let words = 39.0 + lines;
    let h = w / picture::SIZE.0 * picture::SIZE.1;
    let top = ((ui.h - 66.0 - head - h - words - 44.0) / 2.0).max(44.0);
    let y = title(ui, pg, come, side, top) + 26.0;
    let x = ui.w / 2.0 - (w * MANY as f32 + gap * (MANY - 1) as f32) / 2.0;
    let mut pick = None;
    for (n, (name, about, s)) in all.into_iter().enumerate() {
        let b = rect(x + n as f32 * (w + gap), y, w, h + words);
        let k = id(("tour setup", n));
        let got = ui.press(k, b);
        let on = ui.glide(k, if c.on == n { 1.0 } else { 0.0 }, 300.0);
        let over = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 200.0);
        enter(ui, come, 2.0 + n as f32, side, b, |ui| {
            let r = rect(b.x, b.y, w, h);
            ui.g.push_move(scaled(1.0 + 0.012 * over, r.mid().0, r.mid().1));
            picture::draw(app, ui, r, s, come, ["tour mine", "tour yesdevs", "tour slop"][n]);
            let round = 18.0 * w / picture::SIZE.0;
            ui.g.edge(r.inset(-5.0), round + 5.0, 2.4, p.text.fade(on));
            // A check on the one that's on.
            ui.g.push_move(scaled(on, r.right() - 4.0, r.y + 4.0));
            ui.g.circle(r.right() - 4.0, r.y + 4.0, 13.0, p.text);
            ui.g.icon(&icons::CHECK, rect(r.right() - 17.0, r.y - 9.0, 26.0, 26.0), 12.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF101014) });
            ui.g.pop_move();
            ui.g.pop_move();
            ui.g.text(t(name), rect(b.x, r.bottom() + 15.0, w, 24.0), &Font { display: true, ..Font::new(17.0, 700) }.center(), p.subtle.mix(p.text, on.max(over)));
            ui.g.text(t(about), rect(b.x, r.bottom() + 39.0, w, lines + 4.0), &small, p.subtle);
        });
        if got.clicked && c.on != n {
            pick = Some(n);
        }
    }
    let r = rect(ui.w / 2.0 - 340.0, y + h + words + 14.0, 680.0, 22.0);
    enter(ui, come, 5.0, side, r, |ui| { ui.g.text(t("Yours is a config too: save it, share it or import others in Settings, Config."), r, &Font::new(13.0, 500).center(), p.faint); });
    if let Some(n) = pick {
        c.on = n;
        if n > 0 { app.take_makers(n - 1) } else { app.leave_makers(c.left.clone()) }
    }
    tour.choice = Some(c);
}

/// Who has something to say about it can do that here.
fn feedback(ui: &mut Ui, pg: &Page, come: f32, side: f32) {
    let p = ui.p;
    let green = Color::hex(if p.light { 0xFF1F9D63 } else { 0xFF7ED6A5 });
    let (big, small) = (Font { display: true, ..Font::new(36.0, 700) }.center().wrap(0), Font::new(16.0, 500).center().wrap(0));
    let (tw, aw) = (680.0f32.min(ui.w - 80.0), 520.0f32.min(ui.w - 80.0));
    let (th, ah) = (ui.g.measure(t(pg.title), &big, tw).1, ui.g.measure(t(pg.about), &small, aw).1);
    let tall = 118.0 + 30.0 + th + 14.0 + ah + 34.0 + 46.0;
    let mut y = ((ui.h - 66.0 - tall) / 2.0).max(56.0);
    let cx = ui.w / 2.0;
    // Somebody writes, and an answer is being typed.
    let bubble = |ui: &mut Ui, b: Rect, left: bool, there: f32, c: Color| {
        let (x, y) = (if left { b.x + 12.0 } else { b.right() - 12.0 }, b.bottom());
        ui.g.push_move(scaled(there, x, y));
        ui.g.push_opacity(b.inset(-40.0), there.clamp(0.0, 1.0));
        ui.g.shadow(b, 20.0, 24.0, 9.0, if p.light { 0.14 } else { 0.36 });
        ui.g.fill(b, 20.0, c);
        ui.g.fill(rect(if left { b.x } else { b.right() - 20.0 }, b.bottom() - 20.0, 20.0, 20.0), 5.0, c);
    };
    let pop = |u: f32| { let v = 1.0 - u.clamp(0.0, 1.0); 1.0 - v * v * (2.4 * v - 1.4) };
    let bob = (come * 1.4).sin() * 2.0;
    let a = rect(cx - 104.0, y + bob, 148.0, 52.0);
    bubble(ui, a, true, pop((come - 0.1) / 0.6), if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF1B1D21) });
    for (i, w) in [96.0, 62.0].into_iter().enumerate() {
        ui.g.fill(rect(a.x + 20.0, a.y + 16.0 + 13.0 * i as f32, w * ease_out((come - 0.5 - 0.15 * i as f32) / 0.5), 6.0), 3.0, p.text.alpha(if i == 0 { 0.55 } else { 0.28 }));
    }
    ui.g.pop_layer();
    ui.g.pop_move();
    let b = rect(cx + 8.0, y + 62.0 - bob, 96.0, 52.0);
    bubble(ui, b, false, pop((come - 0.75) / 0.6), green);
    for i in 0..3 {
        let up = (come * 5.0 - 0.7 * i as f32).sin().max(0.0);
        ui.g.circle(b.mid().0 + 15.0 * (i as f32 - 1.0), b.mid().1 - 4.0 * up, 4.0, Color::hex(0xFF0C1A13).alpha(0.5 + 0.4 * up));
    }
    ui.g.pop_layer();
    ui.g.pop_move();
    y += 118.0 + 30.0;
    let r = rect(cx - tw / 2.0, y, tw, th + 8.0);
    enter(ui, come, 2.0, side, r, |ui| { ui.g.text(t(pg.title), r, &big, p.text); });
    y += th + 14.0;
    let r = rect(cx - aw / 2.0, y, aw, ah + 8.0);
    enter(ui, come, 3.0, side, r, |ui| { ui.g.text(t(pg.about), r, &small, p.subtle); });
    y += ah + 34.0;
    let words = t("Give feedback");
    let w = ui.pill_width(words, true).max(190.0);
    let r = rect(cx - w / 2.0, y, w, 46.0);
    enter(ui, come, 4.5, side, r, |ui| {
        if ui.pill(id("tour feedback"), words, Some(&icons::OPEN), r, true) {
            crate::win::open(FEEDBACK);
        }
    });
}

/// The services, and a first link.
fn bring(app: &mut App, ui: &mut Ui, pg: &Page, come: f32, side: f32) -> bool {
    let p = ui.p;
    let tall = 78.0 + 40.0 + 118.0 + 40.0 + 48.0 + 40.0;
    let top = ((ui.h - 66.0 - tall) / 2.0).max(52.0);
    let y = title(ui, pg, come, side, top) + 40.0;
    let link = links::parse(&app.import.text);
    let (size, gap) = (76.0, 30.0);
    let n = services::ALL.len() as f32;
    let x = ui.w / 2.0 - (n * size + (n - 1.0) * gap) / 2.0;
    for (i, s) in services::ALL.iter().enumerate() {
        let f = i as f32;
        let bob = (come * 1.1 + f * 0.9).sin() * 4.0;
        let b = rect(x + f * (size + gap), y + bob, size, size);
        // The one the link is from stands out.
        let on = ui.glide(id(("tour service", i)), if link.as_ref().is_some_and(|l| l.service() == *s) { 1.0 } else { 0.0 }, 300.0);
        let away = ui.glide(id(("tour others", i)), if link.as_ref().is_some_and(|l| l.service() != *s) { 1.0 } else { 0.0 }, 300.0);
        enter(ui, come, 2.0 + 0.8 * f, 0.0, b.inset(-20.0), |ui| {
            let (cx, cy) = b.mid();
            ui.g.push_move(scaled(1.0 + 0.10 * on, cx, cy));
            ui.g.push_opacity(b.inset(-40.0), 1.0 - 0.6 * away);
            ui.g.shadow(b, 22.0, 18.0, 7.0, 0.28);
            let deep = s.color().mix(Color::rgb(0.0, 0.0, 0.0), 0.72);
            let (from, to) = if p.light { (Color::rgb(1.0, 1.0, 1.0), s.color().mix(Color::rgb(1.0, 1.0, 1.0), 0.84)) } else { (deep.mix(s.color(), 0.14), deep.mix(Color::rgb(0.0, 0.0, 0.0), 0.35)) };
            ui.g.fill_fade(b, 22.0, (b.x, b.y), (b.x, b.bottom()), &[(0.0, from), (1.0, to)]);
            ui.g.edge(b, 22.0, 1.0, s.color().alpha(0.35 + 0.5 * on));
            ui.g.icon(s.icon(), b, 42.0, s.color());
            ui.g.text(s.name(), rect(b.x - 24.0, b.bottom() + 11.0, b.w + 48.0, 18.0), &Font::new(12.5, 600).center(), p.subtle.mix(p.text, on));
            ui.g.pop_layer();
            ui.g.pop_move();
        });
    }
    let y = y + size + 74.0;
    let w = 520.0;
    let r = rect(ui.w / 2.0 - w / 2.0, y, w, 46.0);
    let mut go = false;
    enter(ui, come, 7.0, side, r, |ui| {
        let mut e = std::mem::take(&mut app.import);
        let good = (!e.text.trim().is_empty()).then_some(link.is_some());
        let (_, enter) = ui.input_link(id("tour link"), r, &mut e, t("Paste a link"), 14.5, good);
        app.import = e;
        go = enter && link.is_some();
    });
    let words = match &link {
        Some(l) => t(l.describe()).to_string(),
        None if !app.import.text.trim().is_empty() => t("That isn't a link Yield can open. Copy the share link of a playlist, album or song.").into(),
        None => t("In your music app: open a playlist, choose Share, then Copy link. More can follow later, in Settings, Import.").into(),
    };
    let f = Font::new(13.0, 500).center().wrap(0);
    let r = rect(ui.w / 2.0 - w / 2.0, y + 58.0, w, 40.0);
    enter(ui, come, 8.0, side, r, |ui| { ui.g.text(&words, r, &f, if link.is_some() { p.accent } else { p.subtle }); });
    if go {
        app.import();
    }
    go
}

// ---------------------------------------------------------------- the previews

/// How large they're thought to be.
const DEMO: (f32, f32) = (600.0, 392.0);

/// Songs and people that don't exist.
const SONGS: [(&str, &str, &str, &str); 5] = [
    ("Slow Tide", "Mira Vale", "wave:0:212|", "3:42"),
    ("Glass Garden", "North Pier", "wave:5:158|", "4:05"),
    ("Low Sun", "Mira Vale", "wave:7:14|", "2:58"),
    ("Paper Lanterns", "June Harbor", "wave:2:318|", "3:20"),
    ("Second Shore", "North Pier", "wave:6:262|", "3:51"),
];

fn show(app: &mut App, ui: &mut Ui, r: Rect, what: Kind, t0: f32, long: f32) {
    let k = r.w / DEMO.0;
    let p = ui.p;
    ui.g.shadow(r, 16.0 * k, 34.0, 16.0, if p.light { 0.22 } else { 0.5 });
    let mouse = std::mem::replace(&mut ui.mouse, (-1.0, -1.0)); // it's only to look at
    ui.g.push_move(moved(r.x, r.y));
    ui.g.push_move(scaled(k, 0.0, 0.0));
    let all = rect(0.0, 0.0, DEMO.0, DEMO.1);
    ui.g.push_round(all, 16.0, 1.0);
    let ground = if p.light { Color::hex(0xFFF7F8FA) } else { Color::hex(0xFF0E0F12) };
    ui.g.fill(all, 0.0, ground);
    // It starts over softly.
    let soft = span(t0, 0.0, 0.5) * (1.0 - span(t0, long - 0.5, long));
    ui.g.push_opacity(all, soft);
    match what {
        Kind::Find => find(app, ui, t0),
        Kind::Artist => artist(app, ui, t0),
        Kind::Playlist => playlist(app, ui, t0),
        Kind::Cinema => cinema(app, ui, t0),
        _ => subjects(app, ui, t0),
    }
    ui.g.pop_layer();
    ui.g.pop_layer();
    ui.g.edge(all, 16.0, 1.0, p.text.alpha(0.13));
    ui.g.pop_move();
    ui.g.pop_move();
    ui.mouse = mouse;
}

fn art(app: &mut App, ui: &mut Ui, n: usize, r: Rect, radius: f32) {
    crate::presets::cover(app, ui, SONGS[n].2, r, radius);
}

/// A moving waveform for the song that "plays" in a preview.
fn playing(ui: &mut Ui, r: Rect, c: Color) {
    let t = ui.now as f32;
    let points: Vec<(f32, f32)> = (0..=22).map(|i| {
        let u = i as f32 / 22.0;
        let y = (u * TAU * 1.3 + t * 5.0).sin() * 0.55 + (u * TAU * 2.4 - t * 3.6).sin() * 0.45;
        (r.x + u * r.w, r.mid().1 + y * (PI * u).sin() * r.h * 0.42)
    }).collect();
    ui.g.polyline(&points, 1.8, c, None);
}

fn row(app: &mut App, ui: &mut Ui, n: usize, r: Rect, lit: f32, plays: f32, o: f32) {
    let p = ui.p;
    let (title, who, _, long) = SONGS[n];
    ui.g.fill(r, 11.0, p.text.alpha(0.075 * lit * o));
    if o < 1.0 {
        ui.g.push_opacity(r, o);
    }
    let c = rect(r.x + 9.0, r.y + 7.0, r.h - 14.0, r.h - 14.0);
    art(app, ui, n, c, 7.0);
    if plays > 0.0 {
        ui.g.fill(c, 7.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.5 * plays));
        playing(ui, c.center(20.0, 14.0), Color::rgb(1.0, 1.0, 1.0).fade(plays));
    }
    let x = c.right() + 13.0;
    ui.g.text(title, rect(x, r.y + r.h / 2.0 - 19.0, r.w - 130.0, 20.0), &Font::new(14.0, 700), p.text.mix(p.accent, plays));
    ui.g.text(who, rect(x, r.y + r.h / 2.0 + 1.0, r.w - 130.0, 18.0), &Font::new(12.0, 500), p.subtle);
    ui.g.text_mid(long, rect(r.right() - 60.0, r.y, 48.0, r.h), &Font::new(12.0, 500).right(), p.subtle);
    if o < 1.0 {
        ui.g.pop_layer();
    }
}

/// The player at the bottom, with song `n`; `up` is how far it has come in.
fn bar(app: &mut App, ui: &mut Ui, n: usize, up: f32, part: f32) -> Rect {
    let p = ui.p;
    let r = rect(10.0, DEMO.1 - 68.0 + 84.0 * (1.0 - up), DEMO.0 - 20.0, 58.0);
    ui.g.fill(r, 14.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF1B1C20) });
    ui.g.edge(r, 14.0, 1.0, p.text.alpha(0.07));
    art(app, ui, n, rect(r.x + 9.0, r.y + 9.0, 40.0, 40.0), 8.0);
    ui.g.text(SONGS[n].0, rect(r.x + 60.0, r.y + 11.0, 150.0, 19.0), &Font::new(13.0, 700), p.text);
    let (cx, y) = (DEMO.0 / 2.0, r.y + 21.0);
    ui.g.circle(cx, y, 12.0, p.text);
    ui.g.icon(&icons::PAUSE, rect(cx - 12.0, y - 12.0, 24.0, 24.0), 10.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF101014) });
    ui.g.icon(&icons::PREVIOUS, rect(cx - 46.0, y - 12.0, 24.0, 24.0), 12.0, p.text);
    ui.g.icon(&icons::NEXT, rect(cx + 22.0, y - 12.0, 24.0, 24.0), 12.0, p.text);
    let line = rect(cx - 64.0, r.y + 43.0, 128.0, 3.5);
    ui.g.fill(line, 1.8, p.text.alpha(0.16));
    ui.g.fill(rect(line.x, line.y, line.w * part, line.h), 1.8, p.text);
    for (i, icon) in [&icons::LYRICS, &icons::QUEUE, &icons::CINEMA].into_iter().enumerate() {
        ui.g.icon(icon, rect(r.right() - 104.0 + 32.0 * i as f32, r.y + 15.0, 28.0, 28.0), 15.0, p.subtle);
    }
    r
}

fn find(app: &mut App, ui: &mut Ui, t0: f32) {
    let p = ui.p;
    let words = "slow tide";
    let typed = (((t0 - 1.0) / 0.19).max(0.0) as usize).min(words.len());
    // The songs move over for what's next.
    let side = span(t0, 8.2, 9.2);
    let w = mix(420.0, 338.0, side);
    let x = mix(90.0, 20.0, side);
    let b = rect(x, 24.0, w, 42.0);
    ui.g.fill(b, 21.0, p.text.alpha(0.08));
    ui.g.edge(b, 21.0, 1.0, p.text.alpha(0.08 + 0.10 * stay(t0, 0.5, 4.0, 0.4)));
    ui.g.icon(&icons::SEARCH, rect(b.x + 12.0, b.y, 24.0, b.h), 15.0, p.subtle);
    let f = Font::new(14.5, 600);
    let at = rect(b.x + 44.0, b.y, b.w - 60.0, b.h);
    if typed == 0 {
        ui.g.text_mid(t("Search"), at, &f, p.subtle.fade(0.7));
    }
    ui.g.text_mid(&words[..typed], at, &f, p.text);
    if t0 < 4.6 && (t0 * 1.6) % 1.0 < 0.6 {
        let tw = ui.g.measure(&words[..typed], &f, 0.0).0;
        ui.g.fill(rect(at.x + tw + 2.0, b.y + 12.0, 1.8, 18.0), 0.9, p.accent);
    }
    let over = stay(t0, 5.9, 7.6, 0.25);
    let plays = span(t0, 6.6, 7.0);
    for i in 0..4 {
        let come = span(t0, 3.0 + 0.16 * i as f32, 3.6 + 0.16 * i as f32);
        if come > 0.0 {
            let r = rect(x, 80.0 + 57.0 * i as f32 + 16.0 * (1.0 - come), w, 53.0);
            row(app, ui, i, r, if i == 0 { over.max(plays * 0.8) } else { 0.0 }, if i == 0 { plays } else { 0.0 }, come);
        }
    }
    // What plays after it.
    if side > 0.0 {
        let q = rect(DEMO.0 - 212.0 * side - 10.0 * side, 14.0, 212.0, DEMO.1 - 94.0);
        ui.g.push_opacity(q.inset(-4.0), side);
        ui.g.fill(q, 14.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF18191D) });
        ui.g.text(t("Up next"), rect(q.x + 15.0, q.y + 13.0, 180.0, 22.0), &Font::new(15.0, 700), p.text);
        ui.g.text(t("Similar songs"), rect(q.x + 15.0, q.y + 34.0, 180.0, 18.0), &Font::new(11.5, 500), p.subtle);
        for (i, n) in [4usize, 1, 3, 2].into_iter().enumerate() {
            let there = span(t0, 10.0 + 0.22 * i as f32, 10.5 + 0.22 * i as f32);
            let y = q.y + 62.0 + 53.0 * i as f32;
            let c = rect(q.x + 13.0, y, 40.0, 40.0);
            if there < 1.0 {
                let glow = 0.07 + 0.05 * (t0 * 3.4 - i as f32 * 0.5).sin().max(0.0);
                for g in [c, rect(c.right() + 11.0, y + 7.0, 104.0, 10.0), rect(c.right() + 11.0, y + 24.0, 66.0, 8.0)] {
                    ui.g.fill(g, 5.0, p.text.alpha(glow * (1.0 - there)));
                }
            }
            if there > 0.0 {
                ui.g.push_opacity(rect(q.x, y - 2.0, q.w, 46.0), there);
                art(app, ui, n, c, 7.0);
                ui.g.text(SONGS[n].0, rect(c.right() + 11.0, y + 2.0, 130.0, 19.0), &Font::new(13.0, 700), p.text);
                ui.g.text(SONGS[n].1, rect(c.right() + 11.0, y + 21.0, 130.0, 17.0), &Font::new(11.5, 500), p.subtle);
                ui.g.pop_layer();
            }
        }
        ui.g.pop_layer();
    }
    let up = span(t0, 6.8, 7.7);
    if up > 0.0 {
        let r = bar(app, ui, 0, up, 0.02 + (t0 - 7.0).max(0.0) * 0.012);
        ui.g.text(SONGS[0].1, rect(r.x + 60.0, r.y + 30.0, 150.0, 17.0), &Font::new(11.5, 500), p.subtle);
    }
    let at = along(t0, &[(0.0, 4.4, 470.0, 330.0), (5.9, 7.9, 250.0, 108.0), (9.4, 14.0, 330.0, 300.0)]);
    pointer(ui, at, t0, &[6.5], span(t0, 3.8, 4.5));
}

fn artist(app: &mut App, ui: &mut Ui, t0: f32) {
    let p = ui.p;
    let opens = span(t0, 3.7, 4.7);
    // A page to start from.
    if opens < 1.0 {
        ui.g.push_opacity(rect(0.0, 0.0, DEMO.0, DEMO.1), 1.0 - opens);
        ui.g.text(t("Liked Songs"), rect(24.0, 20.0, 400.0, 34.0), &Font { display: true, ..Font::new(24.0, 700) }, p.text);
        for i in 0..4 {
            row(app, ui, i, rect(16.0, 64.0 + 60.0 * i as f32, DEMO.0 - 32.0, 55.0), if i == 1 { 0.6 } else { 0.0 }, if i == 1 { 1.0 } else { 0.0 }, 1.0);
        }
        ui.g.pop_layer();
    }
    let follows = span(t0, 9.0, 9.35);
    if opens > 0.0 {
        ui.g.push_move(moved(0.0, 34.0 * (1.0 - opens)));
        ui.g.push_opacity(rect(0.0, 0.0, DEMO.0, DEMO.1), opens);
        let head = rect(0.0, 0.0, DEMO.0, 158.0);
        ui.g.push_clip(head);
        crate::presets::cover(app, ui, "wave:1:186|", rect(0.0, -210.0, DEMO.0, DEMO.0), 0.0);
        ui.g.pop_clip();
        let ground = if p.light { Color::hex(0xFFF7F8FA) } else { Color::hex(0xFF0E0F12) };
        ui.g.fill_fade(rect(0.0, 0.0, DEMO.0, head.h + 2.0), 0.0, (0.0, 20.0), (0.0, head.bottom() - 2.0), &[(0.0, ground.alpha(0.0)), (1.0, ground)]);
        let c = rect(26.0, 66.0, 92.0, 92.0);
        crate::presets::cover(app, ui, "wave:5:158|", c, 46.0);
        ui.g.edge(c, 46.0, 2.0, ground);
        ui.g.text("North Pier", rect(134.0, 78.0, 300.0, 40.0), &Font { display: true, stretch: 1.1, ..Font::new(29.0, 800) }, p.text);
        ui.g.text(&format!("{} · {}", t("Songs"), t("Albums")), rect(134.0, 119.0, 300.0, 20.0), &Font::new(12.5, 500), p.subtle);
        // Follow turns into Following.
        let (a, b) = (t("Follow"), t("Following"));
        let f = Font::new(13.0, 700);
        let (wa, wb) = (ui.g.measure(a, &f, 0.0).0 + 34.0, ui.g.measure(b, &f, 0.0).0 + 54.0);
        let w = mix(wa, wb, follows);
        let r = rect(DEMO.0 - 24.0 - w, 108.0, w, 34.0);
        let press = stay(t0, 8.7, 8.95, 0.12);
        ui.g.push_move(scaled(1.0 - 0.05 * press, r.mid().0, r.mid().1));
        ui.g.fill(r, 17.0, p.accent.mix(p.text.alpha(0.13), follows));
        ui.g.text_mid(a, r, &f.center(), p.on_accent.fade(1.0 - follows));
        ui.g.text_mid(b, rect(r.x + 18.0, r.y, r.w - 18.0, r.h), &f.center(), p.text.fade(follows));
        crate::marks::check(&mut ui.g, rect(r.x + 12.0, r.y, 18.0, r.h), 13.0, ((t0 - 9.05) / 0.5).clamp(0.0, 1.0), p.text.fade(follows));
        ui.g.pop_move();
        for (i, n) in [1usize, 4].into_iter().enumerate() {
            row(app, ui, n, rect(16.0, 172.0 + 56.0 * i as f32, 330.0, 52.0), 0.0, if i == 0 { 1.0 } else { 0.0 }, span(t0, 4.4 + 0.2 * i as f32, 5.0 + 0.2 * i as f32));
        }
        for i in 0..2 {
            let come = span(t0, 4.8 + 0.2 * i as f32, 5.4 + 0.2 * i as f32);
            let c = rect(366.0 + 112.0 * i as f32, 174.0 + 14.0 * (1.0 - come), 100.0, 100.0);
            ui.g.push_opacity(rect(c.x, c.y, c.w, 130.0), come);
            crate::presets::cover(app, ui, ["wave:4:186|", "wave:6:158|"][i], c, 10.0);
            ui.g.text(["Harbor Lights", "Undertow"][i], rect(c.x + 1.0, c.bottom() + 7.0, c.w, 18.0), &Font::new(12.0, 700), p.text);
            ui.g.pop_layer();
        }
        ui.g.pop_layer();
        ui.g.pop_move();
    }
    // The player, with both names under the song.
    let r = bar(app, ui, 1, 1.0, 0.30 + t0 * 0.008);
    let f = Font::new(11.5, 600);
    let y = r.y + 31.0;
    let hot = stay(t0, 2.5, 4.0, 0.2);
    let mut x = r.x + 60.0;
    for (i, who) in ["North Pier", "Mira Vale"].into_iter().enumerate() {
        let on = if i == 0 { hot } else { 0.0 };
        crate::presets::cover(app, ui, ["wave:5:158|", "wave:0:212|"][i], rect(x, y, 15.0, 15.0), 7.5);
        let w = ui.g.text(who, rect(x + 20.0, y - 1.0, 90.0, 17.0), &f, p.subtle.mix(p.text, on)).0;
        ui.g.fill(rect(x + 20.0, y + 15.0, w * on, 1.2), 0.6, p.text.fade(on));
        x += 20.0 + w + 12.0;
    }
    // Word of something new.
    let says = stay(t0, 10.3, 14.0, 0.45);
    if says > 0.0 {
        let words = tf("New from {0}", &[&"North Pier"]);
        let f = Font::new(13.0, 600);
        let w = ui.g.measure(&words, &f, 0.0).0 + 58.0;
        let b = rect(DEMO.0 / 2.0 - w / 2.0, 14.0 - 54.0 * (1.0 - says), w, 38.0);
        ui.g.shadow(b, 19.0, 14.0, 5.0, 0.35 * says);
        ui.g.fill(b, 19.0, Color::hex(0xFF25262C));
        ui.g.icon(&icons::BELL, rect(b.x + 13.0, b.y, 22.0, b.h), 15.0, Color::rgb(1.0, 1.0, 1.0));
        ui.g.text_mid(&words, rect(b.x + 42.0, b.y, w, b.h), &f, Color::rgb(1.0, 1.0, 1.0));
    }
    let at = along(t0, &[(0.0, 1.0, 380.0, 230.0), (2.6, 4.6, r.x + 106.0, r.y + 41.0), (6.0, 7.0, 330.0, 250.0), (8.4, 9.9, DEMO.0 - 66.0, 128.0), (11.2, 14.0, 420.0, 300.0)]);
    pointer(ui, at, t0, &[3.4, 8.85], 1.0);
}

fn playlist(app: &mut App, ui: &mut Ui, t0: f32) {
    let p = ui.p;
    // What you made, on the left.
    let side = rect(10.0, 10.0, 168.0, DEMO.1 - 20.0);
    ui.g.fill(side, 14.0, p.text.alpha(0.045));
    ui.g.text(t("Library"), rect(side.x + 16.0, side.y + 13.0, 130.0, 22.0), &Font::new(15.0, 700), p.text);
    let lands = span(t0, 9.3, 9.6);
    let bump = (PI * ((t0 - 9.3) / 0.5).clamp(0.0, 1.0)).sin();
    let mut target = Rect::default();
    for (i, (name, look, n)) in [("Late trains", "wave:1:262|", 31), ("Evenings", "wave:7:38|", 12), ("Focus", "wave:3:158|", 48)].into_iter().enumerate() {
        let r = rect(side.x + 8.0, side.y + 46.0 + 58.0 * i as f32, side.w - 16.0, 54.0);
        let c = rect(r.x + 7.0, r.y + 6.0, 42.0, 42.0);
        if i == 1 {
            target = c;
            ui.g.fill(r, 11.0, p.accent.alpha(0.20 * bump));
            ui.g.push_move(scaled(1.0 + 0.10 * bump, c.mid().0, c.mid().1));
        }
        crate::presets::cover(app, ui, look, c, 8.0);
        if i == 1 {
            ui.g.pop_move();
        }
        ui.g.text(name, rect(c.right() + 10.0, r.y + 9.0, 90.0, 19.0), &Font::new(13.0, 700), p.text);
        let count = |k: i32| tf("{0} songs", &[&k]);
        let f = Font::new(11.5, 500);
        let at = rect(c.right() + 10.0, r.y + 28.0, 90.0, 17.0);
        if i == 1 && lands > 0.0 {
            ui.g.text(&count(n + 1), at, &f, p.accent.fade(lands));
        }
        if i != 1 || lands < 1.0 {
            ui.g.text(&count(n), at, &f, p.subtle.fade(if i == 1 { 1.0 - lands } else { 1.0 }));
        }
    }
    ui.g.text(t("Songs"), rect(200.0, 20.0, 300.0, 34.0), &Font { display: true, ..Font::new(24.0, 700) }, p.text);
    let rows = |i: usize| rect(192.0, 62.0 + 60.0 * i as f32, DEMO.0 - 208.0, 55.0);
    let menu = stay(t0, 2.9, 7.9, 0.28);
    for i in 0..5 {
        row(app, ui, i, rows(i), if i == 1 { stay(t0, 1.8, 7.9, 0.3) } else { 0.0 }, 0.0, 1.0);
    }
    let from = rows(1);
    let from = rect(from.x + 9.0, from.y + 7.0, 41.0, 41.0);
    let sheet = |ui: &mut Ui, r: Rect, o: f32| {
        ui.g.shadow(r, 13.0, 22.0, 9.0, 0.42 * o);
        ui.g.fill(r, 13.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF26272D) });
        ui.g.edge(r, 13.0, 1.0, p.text.alpha(0.10));
    };
    let item = |ui: &mut Ui, r: Rect, icon: &Icon, words: &str, lit: f32, more: bool| {
        ui.g.fill(r, 8.0, p.text.alpha(0.11 * lit));
        ui.g.icon(icon, rect(r.x + 7.0, r.y, 22.0, r.h), 14.0, p.text);
        ui.g.text_mid(words, rect(r.x + 38.0, r.y, r.w - 60.0, r.h), &Font::new(13.0, 600), p.text);
        if more {
            ui.g.icon(&icons::RIGHT, rect(r.right() - 24.0, r.y, 18.0, r.h), 10.0, p.subtle);
        }
    };
    let (mx, my) = (248.0, 150.0);
    if menu > 0.0 {
        let r = rect(mx, my, 178.0, 146.0);
        ui.g.push_opacity(r.inset(-30.0), menu);
        ui.g.push_move(scaled(0.94 + 0.06 * menu, mx, my));
        sheet(ui, r, menu);
        let line = |i: usize| rect(r.x + 6.0, r.y + 6.0 + 33.5 * i as f32, r.w - 12.0, 33.0);
        item(ui, line(0), &icons::PLAY, t("Play next"), stay(t0, 3.9, 4.15, 0.15), false);
        item(ui, line(1), &icons::QUEUE, t("Add to queue"), stay(t0, 4.3, 4.5, 0.15), false);
        item(ui, line(2), &icons::ADD, t("Add to playlist"), span(t0, 4.7, 4.9), true);
        item(ui, line(3), &icons::HEART, t("Add to Liked Songs"), 0.0, false);
        ui.g.pop_move();
        ui.g.pop_layer();
    }
    let sub = stay(t0, 5.2, 7.8, 0.28);
    if sub > 0.0 {
        let r = rect(mx + 172.0, my + 66.0, 164.0, 112.0);
        ui.g.push_opacity(r.inset(-30.0), sub);
        ui.g.push_move(moved(-10.0 * (1.0 - sub), 0.0));
        sheet(ui, r, sub);
        let line = |i: usize| rect(r.x + 6.0, r.y + 6.0 + 33.5 * i as f32, r.w - 12.0, 33.0);
        item(ui, line(0), &icons::PLAYLIST, "Late trains", 0.0, false);
        item(ui, line(1), &icons::PLAYLIST, "Evenings", span(t0, 6.6, 6.8), false);
        item(ui, line(2), &icons::PLAYLIST, "Focus", 0.0, false);
        ui.g.pop_move();
        ui.g.pop_layer();
    }
    // The song goes there.
    let flies = (t0 - 8.0) / 1.35;
    if (0.0..1.0).contains(&flies) {
        let u = span(flies, 0.0, 1.0);
        let mut r = between(from, target, u);
        r.y -= 62.0 * (PI * u).sin();
        let r = r.center(r.w * (1.0 + 0.25 * (PI * u).sin()), r.h * (1.0 + 0.25 * (PI * u).sin()));
        ui.g.shadow(r, 9.0, 16.0, 7.0, 0.5);
        art(app, ui, 1, r, 8.0);
    }
    let at = along(t0, &[(0.0, 0.8, 470.0, 340.0), (2.2, 3.4, mx, my), (3.9, 4.0, mx + 40.0, my + 22.0), (4.8, 5.6, mx + 92.0, my + 90.0), (5.9, 6.0, mx + 160.0, my + 92.0), (6.7, 8.4, mx + 250.0, my + 124.0), (10.2, 13.0, 440.0, 330.0)]);
    pointer(ui, at, t0, &[2.7, 7.5], 1.0);
}

fn cinema(app: &mut App, ui: &mut Ui, t0: f32) {
    let p = ui.p;
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    let opens = span(t0, 3.0, 4.1);
    if opens < 1.0 {
        for i in 0..5 {
            row(app, ui, i, rect(16.0, 16.0 + 60.0 * i as f32, DEMO.0 - 32.0, 55.0), if i == 0 { 0.6 } else { 0.0 }, if i == 0 { 1.0 } else { 0.0 }, 1.0);
        }
        let r = bar(app, ui, 0, 1.0, 0.2);
        ui.g.text(SONGS[0].1, rect(r.x + 60.0, r.y + 30.0, 150.0, 17.0), &Font::new(11.5, 500), p.subtle);
        let hot = stay(t0, 1.8, 3.4, 0.25);
        let b = rect(r.right() - 40.0, r.y + 15.0, 28.0, 28.0);
        ui.g.fill(b, 9.0, p.text.alpha(0.14 * hot));
        ui.g.icon(&icons::CINEMA, b, 15.0, p.subtle.mix(p.text, hot));
    }
    if opens > 0.0 {
        let all = rect(0.0, 0.0, DEMO.0, DEMO.1);
        ui.g.push_opacity(all, opens);
        ui.g.push_move(scaled(1.06 - 0.06 * opens, DEMO.0 / 2.0, DEMO.1 / 2.0));
        ui.g.fill_fade(all, 0.0, (0.0, 0.0), (DEMO.0, DEMO.1), &[(0.0, Color::hex(0xFF1D3A55)), (0.55, Color::hex(0xFF101D30)), (1.0, Color::hex(0xFF0A0F1A))]);
        let video = span(t0, 11.9, 12.8);
        if video > 0.0 {
            film(ui, all, t0, video);
        }
        let c = rect(46.0, 82.0, 186.0, 186.0);
        ui.g.shadow(c, 14.0, 26.0, 12.0, 0.5);
        art(app, ui, 0, c, 14.0);
        ui.g.text(SONGS[0].0, rect(c.x, c.bottom() + 15.0, 200.0, 26.0), &Font { display: true, ..Font::new(19.0, 700) }, white(1.0));
        ui.g.text(SONGS[0].1, rect(c.x, c.bottom() + 41.0, 200.0, 20.0), &Font::new(13.0, 500), white(0.65));
        // The words, line after line; the setting makes them larger.
        let large = span(t0, 9.6, 10.4);
        let size = mix(18.0, 25.0, large);
        let lines = ["The water keeps the time", "I hum it as I go", "A slow tide, a slow tide", "Is all I need to know", "The harbor light is swaying", "The morning's in no hurry", "A slow tide, a slow tide", "And nobody to worry"];
        let pace = ((t0 - 3.4) / 2.3).max(0.0);
        let at = pace.floor() + span(pace.fract(), 0.0, 0.28) - 1.0;
        let view = rect(268.0, 46.0, DEMO.0 - 288.0, DEMO.1 - 78.0);
        ui.g.push_fade(view, false, 60.0, 70.0);
        let step = size * 2.35;
        for (i, l) in lines.iter().enumerate() {
            let away = i as f32 - at.max(0.0);
            let lit = (1.0 - away.abs()).clamp(0.0, 1.0);
            let y = view.y + 98.0 + away * step;
            ui.g.push_move(scaled(1.0 + 0.05 * lit, view.x, y + size / 2.0));
            ui.g.text(l, rect(view.x, y, view.w * 1.1, size * 1.6), &Font::new(size, 700), white(0.26 + 0.74 * lit));
            ui.g.pop_move();
        }
        ui.g.pop_layer();
        // The tab, and the menu it turns into.
        let menu = stay(t0, 7.3, 13.6, 0.75);
        let hover = stay(t0, 6.2, 7.4, 0.35);
        if menu > 0.0 {
            ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.38 * menu));
        }
        let (w, h) = (mix(186.0 + 14.0 * hover, 268.0, menu), mix(30.0 + 5.0 * hover, 190.0, menu));
        let r = rect(DEMO.0 / 2.0 - w / 2.0, -(1.0 - span(t0, 4.0, 4.7)) * 40.0, w, h);
        if let Some(o) = ui.g.outline(&[crate::lyric_view::tab_edge(r, 14.0 + 6.0 * menu, 15.0 + 7.0 * menu)]) {
            let deep = Color::hex(0xF20B0C10);
            ui.g.fill_outline(&o, r.y, r.bottom(), &[(0.0, deep), (1.0, deep)]);
            ui.g.edge_outline(&o, r.y, r.bottom(), &[(0.0, white(0.0)), (0.4, white(0.06)), (1.0, white(0.2))]);
        }
        let face = (1.0 - menu * 2.4).clamp(0.0, 1.0);
        playing(ui, rect(r.x + 18.0, r.y + r.h.min(35.0) / 2.0 - 6.0, 18.0, 12.0), white(face));
        ui.g.text_mid(&tf("Lyrics from {0}", &[&"LRCLIB"]), rect(r.x + 46.0, r.y, r.w - 56.0, r.h.min(35.0)), &Font::new(12.0, 600), white(0.92 * face));
        let there = ((menu - 0.45) / 0.55).clamp(0.0, 1.0);
        if there > 0.0 {
            ui.g.push_opacity(r, there);
            ui.g.text(t("Cinema"), rect(r.x + 20.0, r.y + 15.0, 180.0, 22.0), &Font::new(15.0, 700), white(1.0));
            for (i, (words, on)) in [("Large lyrics", large), ("Music video background", span(t0, 11.8, 12.1)), ("Hide the bar when idle", 1.0)].into_iter().enumerate() {
                let y = r.y + 50.0 + 42.0 * i as f32;
                ui.g.text_mid(t(words), rect(r.x + 20.0, y, r.w - 80.0, 36.0), &Font::new(13.0, 600), white(0.92));
                switch(ui, r.right() - 56.0, y + 8.0, on, Color::hex(0xFF9FD0FF));
            }
            ui.g.pop_layer();
        }
        ui.g.pop_move();
        ui.g.pop_layer();
    }
    let at = along(t0, &[(0.0, 0.8, 330.0, 250.0), (2.0, 3.5, DEMO.0 - 36.0, DEMO.1 - 39.0), (5.0, 5.2, 440.0, 250.0), (6.3, 7.6, 308.0, 18.0), (9.0, 10.6, 393.0, 69.0), (11.4, 12.4, 393.0, 111.0), (14.0, 18.0, 470.0, 340.0)]);
    pointer(ui, at, t0, &[2.7, 7.1, 9.5, 11.7], 1.0);
}

/// A music video that doesn't exist: the sun goes down over the sea. `o` is how much of it is there.
fn film(ui: &mut Ui, r: Rect, t0: f32, o: f32) {
    let c = |hex: u32, a: f32| Color::hex(hex).alpha(a * o);
    let sea = r.y + r.h * 0.60;
    ui.g.fill_fade(r, 0.0, (0.0, r.y), (0.0, sea), &[(0.0, c(0xFF2A1C4E, 1.0)), (0.55, c(0xFFB2486C, 1.0)), (1.0, c(0xFFF7B267, 1.0))]);
    let (x, y) = (r.x + r.w * 0.60, sea - 34.0 + 3.0 * (t0 - 11.9));
    ui.g.glow(x, y, 190.0, 150.0, rect(r.x, r.y, r.w, sea - r.y), c(0xFFFFE3A8, 0.8));
    ui.g.push_clip(rect(r.x, r.y, r.w, sea - r.y));
    ui.g.circle(x, y, 40.0, c(0xFFFFF0CF, 1.0));
    ui.g.pop_clip();
    ui.g.fill_fade(rect(r.x, sea, r.w, r.bottom() - sea), 0.0, (0.0, sea), (0.0, r.bottom()), &[(0.0, c(0xFF8A3F63, 1.0)), (1.0, c(0xFF160F2A, 1.0))]);
    // Its light on the water, in waves that come closer.
    for i in 0..15 {
        let deep = ((i as f32 + t0 * 0.9) % 15.0) / 15.0;
        let (y, w) = (sea + 4.0 + (r.bottom() - sea) * deep * deep, (30.0 + 120.0 * deep) * (0.7 + 0.3 * (i as f32 * 2.3 + t0 * 2.0).sin()));
        ui.g.fill(rect(x - w / 2.0 + 9.0 * (i as f32 * 1.7 + t0 * 1.3).sin(), y, w, 1.6 + 3.0 * deep), 1.5, c(0xFFFFD79A, 0.75 * (1.0 - deep) * (deep * 8.0).min(1.0)));
    }
    ui.g.fill(r, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.34 * o)); // the words have to be read
}

fn switch(ui: &mut Ui, x: f32, y: f32, on: f32, c: Color) {
    let off = if ui.p.light { Color::hex(0xFFC9CBD1) } else { Color::hex(0xFF3A3B42) };
    ui.g.fill(rect(x, y, 36.0, 20.0), 10.0, off.mix(c, on));
    ui.g.circle(x + 10.0 + 16.0 * on, y + 10.0, 7.0, Color::rgb(1.0, 1.0, 1.0).mix(Color::hex(0xFF15161A), on * 0.9));
}

fn subjects(app: &mut App, ui: &mut Ui, t0: f32) {
    let p = ui.p;
    // The color that's picked on the way.
    let turns = span(t0, 5.9, 6.7);
    let tone = p.accent.mix(if p.light { Color::hex(0xFF8A5AD8) } else { Color::hex(0xFFC9B4FF) }, turns);
    let frame = rect(34.0, 24.0, DEMO.0 - 68.0, DEMO.1 - 48.0);
    ui.g.fill(rect(0.0, 0.0, DEMO.0, DEMO.1), 0.0, tone.alpha(if p.light { 0.20 } else { 0.10 }));
    ui.g.shadow(frame, 16.0, 26.0, 12.0, 0.4);
    ui.g.fill(frame, 16.0, if p.light { Color::hex(0xFFE8E9ED) } else { Color::hex(0xFF050506) });
    ui.g.edge(frame, 16.0, 1.0, p.text.alpha(0.10));
    let page = rect(frame.x + 156.0, frame.y + 7.0, frame.w - 163.0, frame.h - 14.0);
    ui.g.fill(page, 11.0, if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::hex(0xFF17181B) });
    let names = [(&icons::ARTIST, "You"), (&icons::PLAY, "Playback"), (&icons::LYRICS, "Lyrics"), (&icons::PALETTE, "Appearance"), (&icons::MINI, "Miniplayer"), (&icons::LINK, "Import"), (&icons::ABOUT, "About")];
    let line = |i: f32| rect(frame.x + 10.0, frame.y + 16.0 + 40.0 * i, 138.0, 36.0);
    let (a, b) = (span(t0, 2.7, 3.1), span(t0, 9.9, 10.3));
    let at = mix(mix(1.0, 3.0, a), 4.0, b);
    ui.g.fill(line(at), 9.0, p.text.alpha(0.12));
    // (As large as the longest of the names lets them be.)
    let longest = names.iter().map(|n| ui.g.measure(t(n.1), &Font::new(13.0, 600), 0.0).0).fold(0.0, f32::max);
    let size = 13.0 * (92.0 / longest.max(1.0)).clamp(0.75, 1.0);
    for (i, (icon, name)) in names.into_iter().enumerate() {
        let r = line(i as f32);
        let lit = (1.0 - (at - i as f32).abs()).clamp(0.0, 1.0);
        ui.g.icon(icon, rect(r.x + 7.0, r.y, 24.0, r.h), 14.0, p.subtle.mix(p.text, lit));
        ui.g.text_mid(t(name), rect(r.x + 38.0, r.y, r.w - 44.0, r.h), &Font::new(size, 600), p.subtle.mix(p.text, lit));
    }
    let x = page.x + 20.0;
    let w = page.w - 40.0;
    // Each subject slides up as it's opened.
    let place = |ui: &mut Ui, o: f32, late: f32, f: &mut dyn FnMut(&mut Ui)| {
        if o > 0.0 {
            ui.g.push_move(moved(0.0, 22.0 * late));
            ui.g.push_opacity(page, o);
            f(ui);
            ui.g.pop_layer();
            ui.g.pop_move();
        }
    };
    let heading = |ui: &mut Ui, words: &str| { ui.g.text(t(words), rect(x, page.y + 17.0, w, 28.0), &Font { display: true, ..Font::new(20.0, 700) }, p.text); };
    place(ui, 1.0 - a, 0.0, &mut |ui| {
        heading(ui, "Playback");
        for (i, (words, on)) in [("Fade between songs", 1.0), ("Same loudness for every song", 1.0), ("Skip silence", 0.0)].into_iter().enumerate() {
            let y = page.y + 60.0 + 50.0 * i as f32;
            ui.g.fill(rect(x, y, w, 44.0), 11.0, p.text.alpha(0.05));
            ui.g.text_mid(t(words), rect(x + 14.0, y, w - 80.0, 44.0), &Font::new(13.0, 600), p.text);
            switch(ui, x + w - 50.0, y + 12.0, on, tone);
        }
    });
    place(ui, a * (1.0 - b), 1.0 - a, &mut |ui| {
        heading(ui, "Appearance");
        let pr = rect(x, page.y + 56.0, w, 172.0);
        settings::preview(ui, pr, app.set.halftone(), p.light, (tone, tone.mix(Color::rgb(0.0, 0.0, 0.0), 0.85)), 0.0);
        for i in 0..5 {
            let c = [p.accent, Color::hex(0xFF8FEBDD), if p.light { Color::hex(0xFF8A5AD8) } else { Color::hex(0xFFC9B4FF) }, Color::hex(0xFFFFA3C4), Color::hex(0xFFFFB27A)][i];
            let (cx, cy) = (x + 20.0 + 42.0 * i as f32, pr.bottom() + 32.0);
            ui.g.circle(cx, cy, 12.0, c);
            let on = match i { 0 => 1.0 - turns, 2 => turns, _ => 0.0 };
            ui.g.edge(rect(cx - 16.0, cy - 16.0, 32.0, 32.0), 16.0, 2.0, p.text.fade(on));
        }
    });
    place(ui, b, 1.0 - b, &mut |ui| {
        heading(ui, "Miniplayer");
        ui.g.text(t("The small player that floats over your other windows."), rect(x, page.y + 47.0, w, 36.0), &Font::new(12.5, 500).wrap(2), p.subtle);
        let y = page.y + 92.0;
        ui.g.fill(rect(x, y, w, 44.0), 11.0, p.text.alpha(0.05));
        ui.g.text_mid(t("Lyrics below it"), rect(x + 14.0, y, w - 80.0, 44.0), &Font::new(13.0, 600), p.text);
        switch(ui, x + w - 50.0, y + 12.0, span(t0, 12.0, 12.35), tone);
    });
    // The miniplayer itself.
    let mini = span(t0, 10.4, 11.2);
    if mini > 0.0 {
        let sings = span(t0, 12.1, 12.9);
        let r = rect(DEMO.0 - 246.0, DEMO.1 - 122.0 - 50.0 * sings + 30.0 * (1.0 - mini), 226.0, 62.0);
        let all = rect(r.x, r.y, r.w, r.h + 56.0 * sings);
        ui.g.push_opacity(all.inset(-40.0), mini);
        ui.g.shadow(all, 14.0, 24.0, 10.0, 0.55);
        ui.g.fill(all, 14.0, Color::hex(0xFF000000));
        ui.g.fill_fade(r, 14.0, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, Color::hex(0xFF2A4A68)), (1.0, Color::hex(0xFF16263A))]);
        ui.g.edge(all, 14.0, 1.0, Color::rgb(1.0, 1.0, 1.0).alpha(0.14));
        art(app, ui, 0, rect(r.x + 9.0, r.y + 9.0, 44.0, 44.0), 8.0);
        let white = Color::rgb(1.0, 1.0, 1.0);
        ui.g.text(SONGS[0].0, rect(r.x + 64.0, r.y + 13.0, 110.0, 20.0), &Font::new(13.0, 700), white);
        ui.g.text(SONGS[0].1, rect(r.x + 64.0, r.y + 32.0, 110.0, 18.0), &Font::new(11.5, 500), white.alpha(0.65));
        playing(ui, rect(r.right() - 36.0, r.y + 24.0, 20.0, 14.0), white);
        if sings > 0.0 {
            ui.g.text(["The water keeps the time", "I hum it as I go"][0], rect(r.x + 14.0, r.bottom() + 9.0, r.w - 28.0, 20.0), &Font::new(13.0, 700), white.fade(sings));
            ui.g.text("I hum it as I go", rect(r.x + 14.0, r.bottom() + 30.0, r.w - 28.0, 20.0), &Font::new(13.0, 700), white.alpha(0.35 * sings));
        }
        ui.g.pop_layer();
    }
    let to = |i: f32| (line(i).x + 66.0, line(i).y + 20.0);
    let dot = (x + 20.0 + 84.0, page.y + 56.0 + 172.0 + 32.0);
    let (l3, l4) = (to(3.0), to(4.0));
    let at = along(t0, &[(0.0, 1.0, 380.0, 330.0), (2.3, 3.6, l3.0, l3.1), (5.4, 7.6, dot.0, dot.1), (9.4, 10.2, l4.0, l4.1), (11.5, 12.4, x + w - 32.0, page.y + 116.0), (13.6, 15.0, 300.0, 330.0)]);
    pointer(ui, at, t0, &[2.6, 5.7, 9.8, 11.9], 1.0);
}

/// Opens it: for a first start, and from Settings.
pub fn open(app: &mut App) {
    (app.menu, app.cinema) = (None, false);
    app.overlay = Overlay::Welcome;
    app.tour = Some(Tour::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_in_order() {
        for p in PAGES.iter().chain([&THANKS]) {
            assert!(p.steps.windows(2).all(|w| w[0].0 < w[1].0), "{}", p.title);
            assert!(p.steps.iter().all(|s| s.0 < p.long), "{}", p.title);
        }
    }

    #[test]
    fn it_ends_with_a_setup_then_feedback_then_thanks() {
        let kinds: Vec<Kind> = (0..=LAST).map(|n| at_page(n).kind).collect();
        assert!(kinds.ends_with(&[Kind::Bring, Kind::Setup, Kind::Feedback, Kind::Thanks]));
        assert!(kinds.iter().enumerate().all(|(i, k)| !kinds[..i].contains(k)), "a page is there twice");
    }

    #[test]
    fn it_goes_from_stop_to_stop() {
        let stops = [(0.0, 1.0, 0.0, 0.0), (2.0, 3.0, 10.0, 20.0), (4.0, 9.0, 0.0, 5.0)];
        assert_eq!(along(0.5, &stops), (0.0, 0.0));
        assert_eq!(along(1.5, &stops), (5.0, 10.0));
        assert_eq!(along(2.5, &stops), (10.0, 20.0));
        assert_eq!(along(8.0, &stops), (0.0, 5.0));
    }
}
