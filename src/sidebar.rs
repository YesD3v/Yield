// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The sidebar: its buttons in the order and with the icons people gave them, what's pinned, and the page in Settings
//! where all of that is set.

use crate::app::{App, Item, Overlay, Settings, View};
use crate::gfx::*;
use crate::icon_sets::{self, BUTTONS, FAINT, IconLook, Inks, Look, SETS, SIDE, Tone};
use crate::icons;
use crate::lang::{t, tf};
use crate::logo;
use crate::look;
use crate::screens::{Stage, library_cover, library_items, library_menu};
use crate::settings::{Normal, Rows, glass_top};
use crate::ui::{Got, Ui, id};

/// How wide it is when it's open.
pub const OPEN: f32 = 248.0;
const WIDEST: f64 = 120.0;
/// The buttons that can be put in another order.
const MOVABLE: [&str; 4] = ["Home", "Library", "Explore", "Search"];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// How big the things in it are.
#[derive(Clone, Copy)]
pub struct Size {
    /// The icons and their lines, next to how they come.
    k: f32,
    thick: f32,
    row: f32,
    cover: f32,
    /// How wide it is when it's closed.
    pub closed: f32,
}

impl Size {
    pub fn of(set: &Settings) -> Size {
        let k = set.sidebar_icons.large();
        let cover = (32.0 * k).round();
        Size { k, thick: set.sidebar_icons.thick(), row: (39.0 + (k - 1.0) * 22.0).round(), cover, closed: (set.sidebar_width.min(WIDEST) as f32).max(Self::least(k)) }
    }

    /// The narrowest it can be with icons of this size.
    fn least(k: f32) -> f32 {
        8.0 + 12.0 + (32.0 * k).round() + 10.0
    }

    /// Between its edge and its buttons, `open` of the way.
    fn margin(&self, open: f32) -> f32 {
        mix(((self.closed - 8.0 - self.cover - 10.0) / 2.0).clamp(6.0, 11.0), 11.0, open)
    }

    /// How much of a button is its icon's: all of it when it's closed.
    fn column(&self, open: f32) -> f32 {
        mix(self.closed - 8.0 - 2.0 * self.margin(0.0), self.cover + 10.0, open)
    }

    /// From one button to the next.
    fn step(&self) -> f32 {
        self.row + 1.7
    }

    fn fold(&self) -> f32 {
        36.0 + (self.row - 39.0)
    }

    /// Where the buttons start.
    fn top(&self, fold: bool) -> f32 {
        10.0 + if fold { self.fold() + 8.4 } else { 0.0 }
    }
}

/// All buttons that can be moved, in their order.
fn order(set: &Settings) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = vec![];
    for k in set.sidebar_order.iter().filter_map(|k| MOVABLE.into_iter().find(|m| m == k)).chain(MOVABLE) {
        if !all.contains(&k) {
            all.push(k);
        }
    }
    all
}

fn shown(set: &Settings, key: &str) -> bool {
    !set.sidebar_hidden.iter().any(|h| h == key)
}

pub fn open_or_close(app: &mut App) {
    app.set.sidebar_collapsed = !app.set.sidebar_collapsed;
    app.save_settings();
}

/// As many pinned ones count for the fade; the ones after them have its last color.
const PINS: usize = 8;

/// What a right click on it offers. `on` is the button that was under it.
fn menu(app: &mut App, ui: &Ui, on: Option<&'static str>) {
    let words = t(if app.set.sidebar_collapsed { "Open the sidebar" } else { "Close the sidebar" });
    let mut items = vec![
        Item::Do(&icons::SIDEBAR, words.into(), Box::new(open_or_close)),
        Item::Do(&icons::EDIT, t("Customize the sidebar").into(), Box::new(|a| (a.overlay, a.settings_page) = (Overlay::Settings, "sidebar".into()))),
    ];
    if let Some(key) = on {
        items.push(Item::Line);
        items.push(Item::Do(&icons::CLOSE, t("Remove this button").into(), Box::new(move |a| {
            a.set.sidebar_hidden.push(key.into());
            a.save_settings();
        })));
    }
    app.show_menu(ui.mouse, items);
}

// ---------------------------------------------------------------- drawing it

#[allow(clippy::too_many_arguments)]
fn item(app: &mut App, ui: &mut Ui, key: &str, look: Option<Look>, text: &str, r: Rect, size: &Size, open: f32, on: bool, ink: Tone) -> Got {
    let i = id(("side", key));
    let got = ui.press(i, r);
    let lit = ui.glide(i, if on { 1.0 } else { 0.0 }, 260.0);
    let h = ui.glide(i ^ 3, if got.hover { 1.0 } else { 0.0 }, 160.0);
    ui.mark(i, r, 11.0, ink.back, on);
    ui.light(i, r, 11.0, got.hover && !on);
    let c = ink.rest.mix(ink.over, h).mix(ink.on, lit);
    let column = size.column(open);
    if let Some(l) = look {
        icon_sets::draw_now(app, ui, l, rect(r.x + 0.5, r.y, column, r.h), 16.5 * size.k, c, 0.85, size.thick);
    }
    if open > 0.02 {
        ui.g.text_mid(text, rect(r.x + column + 4.0, r.y, (r.w - column - 10.0).max(1.0), r.h), &Font::new(14.0, 600), c.fade(open));
    } else if got.hover {
        ui.tip(i, r, text);
    }
    got
}

/// The button that opens and closes it.
fn fold(app: &mut App, ui: &mut Ui, size: &Size, r: Rect, ink: Tone) {
    let i = id("fold");
    let look = icon_sets::now(app, "Fold");
    let hit = icon_sets::button(app, ui, i, look, r, (15.5 * size.k, size.thick), t("Show / hide sidebar"), ink, false, false);
    if ui.hit(i, r).right {
        menu(app, ui, Some("Fold"));
    }
    if hit {
        open_or_close(app);
    }
}

pub fn draw(app: &mut App, ui: &mut Ui, st: &mut Stage, r: Rect, open: f32) {
    let size = Size::of(&app.set);
    ui.clip(r);
    let ground = ui.hit(id("side ground"), r);
    if ground.right {
        menu(app, ui, None);
    }
    let fill = ui.p.raised;
    ui.slide(id("side"), (r.x, r.y), fill, true);
    let margin = size.margin(open);
    let (x, w) = (r.x + margin, r.w - 2.0 * margin);
    let has_fold = shown(&app.set, "Fold");
    let inks = Inks::of(&app.set.sidebar_icons, &ui.p, &ui.cover);
    let buttons: Vec<&'static str> = order(&app.set).into_iter().filter(|k| shown(&app.set, k)).collect();
    let all = usize::from(has_fold) + buttons.len() + app.set.pinned_library.len().min(PINS) + 1;
    if has_fold {
        fold(app, ui, &size, rect(x, r.y + 10.0, size.column(open), size.fold()), inks.at(0, all));
    }
    let view = app.view().clone();
    let mut y = r.y + size.top(has_fold);
    let mut n = usize::from(has_fold);
    for key in buttons {
        let go = match key {
            "Home" => Some(View::Home),
            "Library" => Some(View::Library),
            "Explore" => Some(View::Explore),
            _ => None,
        };
        let look = icon_sets::now(app, key);
        let got = item(app, ui, key, Some(look), t(key), rect(x, y, w, size.row), &size, open, go.as_ref() == Some(&view), inks.at(n, all));
        n += 1;
        if got.right {
            menu(app, ui, Some(key));
        }
        if got.clicked {
            match go {
                Some(v) => app.go(v),
                None => app.open_search(),
            }
        }
        y += size.step();
    }
    // What's pinned.
    let low = size.row + 11.5; // Settings, at the bottom
    let update = if app.has_update() { size.row + 2.0 } else { 0.0 };
    let lib = library_items(app, st);
    let pins: Vec<usize> = app.set.pinned_library.iter().filter_map(|k| lib.iter().position(|i| i.key == *k)).collect();
    if !pins.is_empty() {
        if y > r.y + 10.0 {
            let line = ui.p.divider;
            ui.g.fill(rect(x + 8.0, y + 8.6, w - 16.0, 1.0), 0.0, line);
        } else {
            y -= 19.8; // nothing above them
        }
        let list = rect(r.x, y + 19.8, r.w, r.bottom() - low - 9.5 - update - y - 20.0);
        ui.clip(list);
        let sid = Ui::scroll_id("pins", false);
        let (high, step) = (size.cover + 10.0, size.cover + 12.0);
        let off = ui.scroll(sid, list, pins.len() as f32 * step);
        ui.fade(sid, list);
        for (i, at) in pins.into_iter().enumerate() {
            let one = &lib[at];
            let b = rect(x, list.y + i as f32 * step - off, w, high);
            if !ui.sees(&b) {
                continue;
            }
            let got = item(app, ui, &one.key, None, &one.title, b, &size, open, one.view == view, inks.at(n + i.min(PINS), all));
            let c = rect(b.x + (size.column(open) - size.cover) / 2.0, b.y + 5.0, size.cover, size.cover);
            library_cover(app, ui, one, c, 9.0);
            if got.clicked {
                app.go(one.view.clone());
            }
            if got.right {
                library_menu(app, ui, one);
            }
        }
        ui.unfade();
        ui.unclip();
    }
    if app.has_update() {
        let b = rect(x, r.bottom() - low - update, w, size.row);
        let name = app.update_name();
        if item(app, ui, "Update", None, &name, b, &size, open, false, inks.at(all, all)).clicked {
            app.show_update();
        }
        let (going, part, done) = app.update.mark();
        let c = inks.at(all, all).rest;
        let at = (b.x + 0.5 + size.column(open) / 2.0, b.mid().1);
        crate::marks::download(ui, id("side update"), at, 24.0 * size.k, 12, going, part, done, c);
        if app.update.step == crate::update::Step::Found {
            let c = ui.p.accent;
            ui.g.circle(at.0 + 9.0 * size.k, at.1 - 8.0 * size.k, 3.0, c); // it's waiting
        }
    }
    let look = icon_sets::now(app, "Settings");
    let got = item(app, ui, "Settings", Some(look), t("Settings"), rect(x, r.bottom() - low, w, size.row), &size, open, false, inks.at(all, all));
    if got.clicked {
        (app.overlay, app.settings_page) = (Overlay::Settings, "you".into());
    }
    if got.right {
        menu(app, ui, None);
    }
    ui.slide_end();
    ui.unclip();
}

/// The sidebar the way it's set as a picture, `open` of the way: nothing in it can be pressed, and what's pinned is made up.
pub fn still(app: &mut App, ui: &mut Ui, r: Rect, open: f32) {
    let p = ui.p;
    let (size, inks) = (Size::of(&app.set), Inks::of(&app.set.sidebar_icons, &p, &ui.cover));
    let mut buttons: Vec<&'static str> = order(&app.set).into_iter().filter(|k| shown(&app.set, k)).collect();
    let has_fold = shown(&app.set, "Fold");
    let all = usize::from(has_fold) + buttons.len() + 3;
    let (margin, column) = (size.margin(open), size.column(open));
    let (x, w) = (r.x + margin, r.w - 2.0 * margin);
    let f = Font::new(14.0, 600);
    if has_fold {
        let look = icon_sets::now(app, "Fold");
        icon_sets::draw_now(app, ui, look, rect(x, r.y + 10.0, column, size.fold()), 15.5 * size.k, inks.at(0, all).rest, 0.0, size.thick);
    }
    let mut y = r.y + size.top(has_fold);
    let low = r.bottom() - size.row - 11.5;
    buttons.push("Settings");
    for (n, key) in buttons.into_iter().enumerate() {
        let (ink, on, last) = (inks.at(usize::from(has_fold) + n, all), key == "Home", key == "Settings");
        let b = rect(x, if last { low } else { y }, w, size.row);
        let ink = if last { inks.at(all, all) } else { ink };
        let c = if on { ink.on } else { ink.rest };
        if on {
            ui.g.fill(b, 11.0, ink.back);
        }
        let look = icon_sets::now(app, key);
        icon_sets::draw_now(app, ui, look, rect(b.x + 0.5, b.y, column, b.h), 16.5 * size.k, c, 0.85, size.thick);
        if open > 0.02 {
            ui.g.text_mid(t(key), rect(b.x + column + 4.0, b.y, (b.w - column - 10.0).max(1.0), b.h), &f, c.fade(open));
        }
        if !last {
            y += size.step();
        }
    }
    ui.g.fill(rect(x + 8.0, y + 8.6, w - 16.0, 1.0), 0.0, p.divider);
    y += 20.0;
    for (name, look) in [("Late trains", "wave:1:262|"), ("Evenings", "wave:7:38|"), ("Focus", "wave:3:158|"), ("Harbor Lights", "wave:4:186|")] {
        if y + size.cover + 16.0 > low {
            break;
        }
        let c = rect(x + (column - size.cover) / 2.0, y + 5.0, size.cover, size.cover);
        crate::presets::cover(app, ui, look, c, 9.0);
        if open > 0.02 {
            ui.g.text_mid(name, rect(x + column + 4.0, y, (w - column - 10.0).max(1.0), size.cover + 10.0), &f, inks.at(all - 3, all).rest.fade(open));
        }
        y += size.cover + 12.0;
    }
}

// ---------------------------------------------------------------- its page in Settings

/// Everything on that page that "Start over" puts back.
fn looks(s: &Settings) -> impl PartialEq + '_ {
    let logo = (&s.logo, s.logo_size, s.logo_detail, &s.logo_fill, &s.logo_color, &s.logo_colors, &s.logo_fade_from, &s.logo_fade_to, s.logo_fade_rest, &s.logo_fade_way, s.logo_fade_middle);
    ((&s.icon_set, &s.sidebar_icons, &s.player_icons, &s.control_icons), logo)
}

/// How big and how thick the icons in one place are.
fn sizes(ui: &mut Ui, r: &mut Rows, look: &mut IconLook, about: &str, set: &str) -> bool {
    let mut hit = r.slide(ui, &icons::GRID, "Icon size", about, &mut look.size, icon_sets::SIZES, |v| format!("{v:.0}%"));
    hit |= r.only(ui, set != "pixels").slide(ui, &icons::EDIT, "Icon thickness", "Pixels and pictures stay as they are", &mut look.weight, icon_sets::THICK, |v| format!("{v:.0}%"));
    hit
}

/// The colors of the icons in one place.
fn paints(app: &mut App, ui: &mut Ui, r: &mut Rows, look: &mut IconLook, name: &str) -> bool {
    let (p, cover) = (ui.p, ui.cover);
    let main = |c: Color| if app.follows_cover() { Normal::Cover(c) } else { Normal::Color(c) };
    let (on, back) = (main(p.accent), main(p.selected));
    let mut hit = r.choice(ui, &icons::PALETTE, name, "A fade goes from the first one to the last", &mut look.fill, &logo::FILLS[..2]);
    if look.fill == "fade" {
        hit |= r.color(app, ui, &icons::PALETTE, "Starts with", "", &mut look.color, Normal::Color(p.subtle), &cover);
        let first = look::picked(&look.color, p.subtle, &cover);
        hit |= r.color(app, ui, &icons::PALETTE, "Fades into", "", &mut look.fade_to, Normal::Fades(first.fade(FAINT), "Almost nothing"), &cover);
    } else {
        hit |= r.color(app, ui, &icons::PALETTE, "Their color", "", &mut look.color, Normal::Color(p.subtle), &cover);
    }
    hit |= r.color(app, ui, &icons::CHECK, "The one that's open", "", &mut look.on, on, &cover);
    hit | r.color(app, ui, &icons::LAYERS, "Behind the one that's open", "", &mut look.back, back, &icon_sets::behind(&cover))
}

/// The icons in one place as they look now, side by side: the ones next to the player on a bit of its bar.
fn strip(app: &mut App, ui: &mut Ui, r: Rect, s: &Settings, player: bool) {
    let p = ui.p;
    ui.g.push_round(r, 13.0, 1.0);
    ground(app, ui, r);
    let (place, look, lit) = if player { (SIDE..BUTTONS.len(), &s.player_icons, 0) } else { (0..SIDE, &s.sidebar_icons, 1) };
    let (size, bold, wide, high) = if player { (15.0, 0.0, 38.0, 32.0) } else { (16.5, 0.85, 42.0f32.max(32.0 * look.large() + 10.0), 40.0) };
    if player {
        ui.g.fill(r, 0.0, p.bar);
    }
    let inks = Inks::of(look, &p, &ui.cover);
    let all = place.len();
    let step = wide + if player { 2.0 } else { 14.0 };
    let x = r.mid().0 - (all as f32 * step - (step - wide)) / 2.0;
    for (n, (key, _)) in BUTTONS[place].iter().enumerate() {
        // (The volume comes after the player's.)
        let ink = inks.at(n, all + usize::from(player));
        let b = rect(x + n as f32 * step, r.mid().1 - high / 2.0, wide, high);
        if n == lit {
            ui.g.fill(b, if player { 9.0 } else { 11.0 }, ink.back);
        }
        let icon = icon_sets::of(app, &s.icon_set, key);
        icon_sets::draw_now(app, ui, icon, b, size * look.large(), if n == lit { ink.on } else { ink.rest }, bold, look.thick());
    }
    ui.g.pop_layer();
    ui.g.edge(r, 13.0, 1.0, p.text.alpha(0.12));
}

/// How high a button's row is, and the card with them.
const ROW: f32 = 48.0;
const CARD: f32 = 344.0;

pub fn page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    let mut hit = false;
    r.card(ui);
    hit |= buttons(app, ui, rect(r.x(), r.y() + 9.0, r.w(), CARD), &mut s);
    r.go(CARD + 18.0);

    r.card(ui);
    let mut now = if s.sidebar_collapsed { "closed" } else { "open" }.to_string();
    let about = match crate::keys::of(&s, "sidebar").0 {
        Some(keys) => tf("{0} opens and closes it, and so does a right click on it", &[&keys]),
        None => t("A right click on it opens and closes it too").into(),
    };
    if r.choice(ui, &icons::SIDEBAR, "Sidebar", &about, &mut now, &[("open", "With names"), ("closed", "Just icons")]) {
        s.sidebar_collapsed = now == "closed";
        hit = true;
    }
    let least = Size::least(s.sidebar_icons.large()) as f64;
    let mut wide = s.sidebar_width.clamp(least, WIDEST);
    if r.slide(ui, &icons::FULL_SCREEN, "Width when it's closed", "", &mut wide, (least, WIDEST, 1.0), |v| format!("{v:.0}")) {
        s.sidebar_width = wide;
        hit = true;
    }

    r.card(ui);
    let came = Settings::default();
    let changed = order(&s) != MOVABLE || !s.sidebar_hidden.is_empty() || s.sidebar_width != came.sidebar_width;
    if r.only(ui, changed).sure(ui, &icons::UNDO, "Start over", "Everything here goes back to how it came", (Some(&icons::UNDO), "Reset"), "Sure?") {
        (s.sidebar_order, s.sidebar_hidden, s.sidebar_width) = (came.sidebar_order, came.sidebar_hidden, came.sidebar_width);
        hit = true;
    }
    if hit {
        app.set = s;
        app.save_settings();
    }
}

// ---------------------------------------------------------------- the icons' page in Settings

pub fn icons_page(app: &mut App, ui: &mut Ui, r: &mut Rows) {
    let mut s = app.set.clone();
    let mut hit = false;
    r.label(ui, "Icon sets");
    r.card(ui);
    hit |= sets(app, ui, r, &mut s);
    if let Some(e) = app.icon_edit.take() {
        hit |= editor(app, ui, r, &mut s, e);
    }

    // The same for the two places they're in, and between them the ones that play.
    for player in [false, true] {
        if player {
            r.label(ui, "Player buttons");
            r.card(ui);
            let b = rect(r.x() + 19.0, r.y() + 13.0, r.w() - 38.0, 58.0);
            ui.g.push_round(b, 13.0, 1.0);
            ground(app, ui, b);
            crate::bar::strip(app, ui, b);
            ui.g.pop_layer();
            ui.g.edge(b, 13.0, 1.0, ui.p.text.alpha(0.12));
            r.go(84.0);
            r.line(ui, 16.0);
            let look = &mut s.control_icons;
            hit |= r.slide(ui, &icons::GRID, "Icon size", "Shuffle, back, play, next, repeat and the heart", &mut look.size, icon_sets::SIZES, |v| format!("{v:.0}%"));
            hit |= r.slide(ui, &icons::EDIT, "Icon thickness", "", &mut look.weight, icon_sets::THICK, |v| format!("{v:.0}%"));
        }
        r.label(ui, if player { "Buttons at the bottom right" } else { "Buttons in the sidebar" });
        r.card(ui);
        strip(app, ui, rect(r.x() + 19.0, r.y() + 13.0, r.w() - 38.0, 58.0), &s, player);
        r.go(84.0);
        r.line(ui, 16.0);
        let set = s.icon_set.clone();
        let (look, about, name) = if player { (&mut s.player_icons, "", "Icon color") } else { (&mut s.sidebar_icons, "Your pinned playlists and albums grow with them", "Icons and names") };
        hit |= sizes(ui, r, look, about, &set);
        hit |= paints(app, ui, r, look, name);
    }
    r.label(ui, "Yield's logo");
    r.card(ui);
    hit |= logos(app, ui, r, &mut s);
    hit |= r.slide(ui, &icons::FULL_SCREEN, "Logo size", "", &mut s.logo_size, logo::SIZES, |v| format!("{v:.0}%"));
    if ["stripes", "dots", "pixels"].contains(&s.logo.as_str()) {
        hit |= r.slide(ui, &icons::GRID, "Detail", "Few large pieces, or many small ones", &mut s.logo_detail, (0.0, 100.0, 5.0), |v| format!("{v:.0}%"));
    }
    if s.logo != "cover" {
        hit |= logo_colors(app, ui, r, &mut s);
    }

    r.card(ui);
    let came = Settings::default();
    let changed = looks(&s) != looks(&came);
    if r.only(ui, changed).sure(ui, &icons::UNDO, "Start over", "Everything here goes back to how it came. Your own icon sets stay", (Some(&icons::UNDO), "Reset"), "Sure?") {
        let d = came;
        s = Settings {
            icon_set: d.icon_set, sidebar_icons: d.sidebar_icons, player_icons: d.player_icons, control_icons: d.control_icons,
            logo: d.logo, logo_size: d.logo_size, logo_detail: d.logo_detail, logo_fill: d.logo_fill, logo_color: d.logo_color, logo_colors: d.logo_colors,
            logo_fade_from: d.logo_fade_from, logo_fade_to: d.logo_fade_to, logo_fade_rest: d.logo_fade_rest, logo_fade_way: d.logo_fade_way, logo_fade_middle: d.logo_fade_middle,
            ..s
        };
        (app.icon_edit, app.color_edit) = (None, None);
        hit = true;
    }
    if hit {
        app.set = s;
        app.save_settings();
    }
}

/// The closed sidebar as it looks now, and its buttons to drag, remove and bring back.
fn buttons(app: &mut App, ui: &mut Ui, r: Rect, s: &mut Settings) -> bool {
    let p = ui.p;
    let mut hit = false;
    let mut all = order(s);
    let list = rect(r.x + 200.0, r.y, r.w - 221.0, ROW * 6.0);
    let top = list.y + ROW; // where the ones that can be moved start
    let held = app.drag_button.filter(|h| h.0 < all.len());
    if let Some((from, grab)) = held {
        // As if it was let go of now: the others make room, here and in the picture.
        let to = ((ui.mouse.1 - grab - top) / ROW).round().clamp(0.0, all.len() as f32 - 1.0) as usize;
        let key = all.remove(from);
        all.insert(to, key);
        ui.busy = true;
        if !ui.is_down {
            app.drag_button = None;
            ui.launch(id(("button row", key)), ui.mouse.1 - grab - top, to as f32 * ROW, 200.0);
            s.sidebar_order = all.iter().map(|k| k.to_string()).collect();
            hit = true;
        }
    }
    let lifted = held.filter(|_| ui.is_down).map(|(from, _)| order(s)[from]);
    rail(app, ui, rect(r.x + 19.0, r.y + 8.0, 158.0, r.h - 16.0), s, &all);

    let mut row = |app: &mut App, ui: &mut Ui, key: &'static str, b: Rect, up: bool| {
        let name = BUTTONS.iter().find(|x| x.0 == key).map_or("", |x| x.1);
        let (movable, mut on) = (MOVABLE.contains(&key), shown(s, key));
        let k = id(("button", key));
        if movable {
            let got = ui.press(k, b);
            let h = ui.glide(k, if got.hover || up { 1.0 } else { 0.0 }, 160.0);
            if up {
                ui.g.shadow(b.inset(2.0), 11.0, 18.0, 4.0, 0.3);
                ui.g.fill(b.inset(2.0), 11.0, p.floor);
            }
            ui.g.fill(b.inset(2.0), 11.0, p.raised.fade(h));
            ui.g.icon(&icons::GRIP, rect(b.x + 6.0, b.y, 20.0, b.h), 13.0, p.faint.mix(p.subtle, h));
            if ui.holds(k) && app.drag_button.is_none() && (ui.mouse.1 - ui.down_at.1).abs() > 4.0 {
                app.drag_button = order(s).iter().position(|o| *o == key).map(|n| (n, ui.down_at.1 - b.y));
                ui.busy = true;
            }
        }
        let o = ui.glide(k ^ 2, if on { 1.0 } else { 0.45 }, 220.0);
        let look = icon_sets::now(app, key);
        icon_sets::draw_now(app, ui, look, rect(b.x + 32.0, b.y, 26.0, b.h), 16.0, p.text.fade(o), 0.6, s.sidebar_icons.thick());
        ui.g.text_mid(t(name), rect(b.x + 70.0, b.y, b.w - 130.0, b.h), &Font::new(14.0, 600), p.text.fade(o));
        if key == "Settings" {
            ui.g.text_mid(t("Always there"), rect(b.right() - 170.0, b.y, 160.0, b.h), &Font::new(12.5, 500).right(), p.faint);
        } else if ui.toggle(k ^ 5, b.right() - 50.0, b.mid().1 - 12.0, on) {
            on = !on;
            s.sidebar_hidden.retain(|h| h != key);
            if !on {
                s.sidebar_hidden.push(key.into());
            }
            hit = true;
        }
    };
    row(app, ui, "Fold", rect(list.x, list.y, list.w, ROW), false);
    row(app, ui, "Settings", rect(list.x, top + 4.0 * ROW, list.w, ROW), false);
    let mut last = None;
    for (n, key) in all.iter().enumerate() {
        let y = top + ui.glide(id(("button row", key)), n as f32 * ROW, 200.0);
        if Some(*key) == lifted {
            last = Some(*key); // over the others
            continue;
        }
        row(app, ui, key, rect(list.x, y, list.w, ROW), false);
    }
    if let (Some(key), Some((_, grab))) = (last, held) {
        let y = (ui.mouse.1 - grab).clamp(top - ROW * 0.4, top + ROW * 3.4);
        row(app, ui, key, rect(list.x, y, list.w, ROW), true);
    }
    let words = t("Drag the buttons to put them in your order.");
    ui.g.text(words, rect(list.x + 8.0, list.bottom() + 12.0, list.w - 16.0, 36.0), &Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(2), p.subtle);
    hit
}

/// What the sidebar and the title bar lie on, a small piece of it.
fn ground(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.p;
    let white = Color::rgb(1.0, 1.0, 1.0);
    if p.glass {
        let (mut from, mut to) = app.mood().map_or((Color::hex(0xFF3A3A44), Color::hex(0xFF17171B)), |m| (glass_top(m.a), m.b));
        if p.light {
            (from, to) = (from.mix(white, 0.58), to.mix(white, 0.74));
        }
        ui.g.fill_fade(r, 0.0, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, from), (1.0, to)]);
    } else {
        ui.g.fill(r, 0.0, p.window);
    }
}

/// The logo as it looks now, at the top of the page: the one in the title bar can't be seen behind the settings.
pub fn logo_now(app: &mut App, ui: &mut Ui, r: Rect) {
    ui.g.push_round(r, 13.0, 1.0);
    ground(app, ui, r);
    logo::draw_now(app, ui, r.mid());
    ui.g.pop_layer();
    let c = ui.p.text.alpha(0.12);
    ui.g.edge(r, 13.0, 1.0, c);
}

/// The closed sidebar next to a bit of the page, as large as it is.
fn rail(app: &mut App, ui: &mut Ui, r: Rect, s: &Settings, all: &[&'static str]) {
    let p = ui.p;
    let (size, inks) = (Size::of(s), Inks::of(&s.sidebar_icons, &p, &ui.cover));
    let first = usize::from(shown(s, "Fold"));
    let count = first + all.iter().filter(|k| shown(s, k)).count() + s.pinned_library.len().min(PINS) + 1;
    ui.g.push_round(r, 13.0, 1.0);
    ground(app, ui, r);
    // (Its left edge is where the window's is.)
    let closed = ui.glide(id("rail wide"), size.closed, 120.0);
    let page = rect(r.x + 8.0 + closed, r.y + 8.0, r.w, r.h + 20.0);
    ui.g.fill(page, 15.0, p.main);
    ui.pane_edge(page, 15.0);
    let (margin, column) = (size.margin(0.0), size.column(0.0));
    let x = r.x + 8.0 + margin;
    let has_fold = shown(s, "Fold");
    let v = ui.glide(id("rail fold"), if has_fold { 1.0 } else { 0.0 }, 260.0);
    if v > 0.01 {
        let look = icon_sets::now(app, "Fold");
        icon_sets::draw_now(app, ui, look, rect(x, r.y + 10.0, column, size.fold()), 15.5 * size.k, inks.at(0, count).rest.fade(v), 0.0, size.thick);
    }
    let top = r.y + mix(size.top(false), size.top(true), v);
    let here: Vec<&str> = all.iter().filter(|k| shown(s, k)).copied().collect();
    let draw = |app: &mut App, ui: &mut Ui, key: &str, b: Rect, on: f32, o: f32, ink: Tone| {
        ui.g.fill(b, 11.0, ink.back.fade(on * o));
        let look = icon_sets::now(app, key);
        icon_sets::draw_now(app, ui, look, rect(b.x + 0.5, b.y, b.w, b.h), 16.5 * size.k, ink.rest.mix(ink.on, on).fade(o), 0.85, size.thick);
    };
    for key in MOVABLE {
        let k = id(("rail", key));
        let place = here.iter().position(|h| *h == key);
        let o = ui.glide(k, if place.is_some() { 1.0 } else { 0.0 }, 220.0);
        let n = place.unwrap_or_else(|| all.iter().take_while(|a| **a != key).filter(|a| here.contains(a)).count());
        let y = ui.glide(k ^ 1, n as f32, 260.0);
        if o > 0.01 {
            draw(app, ui, key, rect(x, top + y * size.step(), column, size.row), if key == "Home" { 1.0 } else { 0.0 }, o, inks.at(first + n, count));
        }
    }
    let low = r.bottom() - size.row - 9.0;
    draw(app, ui, "Settings", rect(x, low, column, size.row), 0.0, 1.0, inks.at(count, count));
    // Where something is pinned, as far as there's room.
    let mut y = top + here.len() as f32 * size.step() + 8.6;
    if y > r.y + 18.7 && y + 11.2 + size.cover < low - 8.0 {
        ui.g.fill(rect(x + 8.0, y, column - 16.0, 1.0), 0.0, p.divider);
    }
    y += 16.2;
    while y + size.cover < low - 8.0 {
        ui.g.fill(rect(x + (column - size.cover) / 2.0, y, size.cover, size.cover), 9.0, p.ghost);
        y += size.cover + 12.0;
    }
    ui.g.pop_layer();
    ui.g.edge(r, 13.0, 1.0, p.text.alpha(0.12));
}

/// The sets to pick from: Yield's, people's own, and a place to make one.
fn sets(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    let p = ui.p;
    let mut hit = false;
    const HIGH: f32 = 138.0;
    let cell = (r.w() - 18.0) / 4.0;
    let all: Vec<(String, String, bool)> = SETS.iter().map(|s| (s.id.to_string(), t(s.name).to_string(), false)).chain(s.own_icon_sets.iter().map(|s| (s.id.clone(), s.name.clone(), true))).collect();
    let (x, y) = (r.x(), r.y());
    let place = |n: usize| rect(x + 9.0 + (n % 4) as f32 * cell, y + 4.0 + (n / 4) as f32 * HIGH, cell, HIGH);
    ui.slide(id("icon sets"), (x, y), p.raised, false);
    for (n, (set, name, own)) in all.iter().enumerate() {
        let b = place(n);
        let k = id(("icon set", set));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let on = ui.glide(k ^ 1, if s.icon_set == *set { 1.0 } else { 0.0 }, 240.0);
        let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 92.0);
        ui.g.fill(c, 11.0, p.text.alpha(0.05));
        ui.g.edge(c.inset(-3.3), 14.0, 2.2, p.accent.fade(on));
        let gap = (c.w / 4.0).min(34.0);
        for (i, (key, _)) in BUTTONS.iter().enumerate() {
            let look = icon_sets::of(app, set, key);
            let at = rect(c.mid().0 + (i % 4) as f32 * gap - gap * 2.0, c.y + 4.0 + (i / 4) as f32 * 28.0, gap, 28.0);
            icon_sets::draw(app, ui, look, at, 14.0, p.text, 0.5);
        }
        ui.g.text(name, rect(b.x + 10.0, b.y + 111.0, cell - if *own { 42.0 } else { 20.0 }, 18.0), &Font::new(12.5, 600), p.text);
        if *own && ui.icon_button(k ^ 3, &icons::EDIT, rect(b.right() - 30.0, b.y + 109.0, 22.0, 22.0), 10.0, t("Change this set"), false) {
            s.icon_set = set.clone();
            if app.icon_edit.as_ref().is_some_and(|e| e.set == *set) { app.icon_edit = None } else { app.edit_icon_set(set) }
            hit = true;
        } else if got.clicked && s.icon_set != *set {
            s.icon_set = set.clone();
            app.icon_edit = None;
            hit = true;
        }
    }
    let b = place(all.len());
    let k = id("icon set new");
    let got = ui.press(k, b);
    ui.light(k, b, 14.0, got.hover);
    ui.slide_end();
    let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 92.0);
    ui.g.fill(c, 11.0, p.text.alpha(0.05));
    ui.g.edge(c, 11.0, 1.2, p.text.alpha(0.2));
    let (mx, my) = c.mid();
    ui.g.line((mx - 8.0, my), (mx + 8.0, my), 2.4, p.text.alpha(0.85));
    ui.g.line((mx, my - 8.0), (mx, my + 8.0), 2.4, p.text.alpha(0.85));
    ui.g.text(t("Make your own"), rect(b.x + 10.0, b.y + 111.0, cell - 20.0, 18.0), &Font::new(12.5, 600), p.text);
    if got.clicked {
        app.new_icon_set();
        (s.own_icon_sets, s.icon_set) = (app.set.own_icon_sets.clone(), app.set.icon_set.clone());
    }
    r.go((all.len() + 1).div_ceil(4) as f32 * HIGH + 4.0);
    hit
}

/// The styles of the logo at the top left.
fn logos(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    let p = ui.p;
    let mut hit = false;
    const HIGH: f32 = 118.0;
    let cell = (r.w() - 18.0) / 4.0;
    let (x, y) = (r.x(), r.y());
    ui.slide(id("logos"), (x, y), p.raised, false);
    for (n, (style, name)) in logo::STYLES.iter().enumerate() {
        let b = rect(x + 9.0 + (n % 4) as f32 * cell, y + 4.0 + (n / 4) as f32 * HIGH, cell, HIGH);
        let k = id(("logo", style));
        let got = ui.press(k, b);
        ui.light(k, b, 14.0, got.hover);
        let on = ui.glide(k ^ 1, if s.logo == *style { 1.0 } else { 0.0 }, 240.0);
        let c = rect(b.x + 9.0, b.y + 9.0, cell - 18.0, 74.0);
        ui.g.fill(c, 11.0, p.text.alpha(0.05));
        ui.g.edge(c.inset(-3.3), 14.0, 2.2, p.accent.fade(on));
        logo::draw(app, ui, style, c.center(44.0, 40.0));
        ui.g.text(t(name), rect(b.x + 10.0, b.y + 92.0, cell - 20.0, 18.0), &Font::new(12.5, 600), p.text);
        if got.clicked && s.logo != *style {
            s.logo = style.to_string();
            hit = true;
        }
    }
    ui.slide_end();
    r.go(2.0 * HIGH + 4.0);
    r.line(ui, 16.0);
    hit
}

/// What the logo is filled with, and the colors for that.
fn logo_colors(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings) -> bool {
    let (one, cover) = (ui.p.accent, ui.cover);
    let main = if app.follows_cover() { Normal::Cover(one) } else { Normal::Color(one) };
    let mut hit = r.choice(ui, &icons::PALETTE, "Logo color", "", &mut s.logo_fill, &logo::FILLS);
    match s.logo_fill.as_str() {
        "fade" => {
            hit |= r.color(app, ui, &icons::PALETTE, "Starts with", "", &mut s.logo_fade_from, main, &cover);
            hit |= r.color(app, ui, &icons::PALETTE, "Fades into", "Nothing lets what's behind it show through", &mut s.logo_fade_to, Normal::Fades(one.alpha(0.0), "Nothing"), &cover);
            let ways = logo::WAYS;
            let now = ways.iter().find(|w| w.0 == s.logo_fade_way).map_or(t(ways[0].1), |w| t(w.1));
            r.pick(app, ui, &icons::SORT, "Direction", "", now, |_| ways.into_iter().map(|(key, name)| Item::Do(&icons::SORT, t(name).into(), Box::new(move |a: &mut App| {
                a.set.logo_fade_way = key.into();
                a.save_settings();
            }))).collect());
            hit |= r.slide(ui, &icons::EQUALIZER, "Middle of the fade", "Early or late on the way", &mut s.logo_fade_middle, (5.0, 95.0, 5.0), |v| format!("{v:.0}%"));
            if look::untouched(&s.logo_fade_to) {
                hit |= r.slide(ui, &icons::SHOW, "Left at the end", "How much of it can still be seen there", &mut s.logo_fade_rest, (0.0, 70.0, 5.0), |v| format!("{v:.0}%"));
            }
        }
        "colorful" => {
            s.logo_colors.resize(3, String::new());
            for (n, name) in ["Top", "Right", "Left"].into_iter().enumerate() {
                hit |= r.color(app, ui, &icons::PALETTE, name, "", &mut s.logo_colors[n], Normal::Color(ui.three[n]), &cover);
            }
        }
        _ => hit |= r.color(app, ui, &icons::PALETTE, "Its color", "", &mut s.logo_color, main, &cover),
    }
    hit
}

/// Under the sets, for one of people's own: its name, a button to pick, and the icons that one can have.
fn editor(app: &mut App, ui: &mut Ui, r: &mut Rows, s: &mut Settings, mut e: icon_sets::IconEdit) -> bool {
    let p = ui.p;
    let Some(at) = s.own_icon_sets.iter().position(|o| o.id == e.set && s.icon_set == o.id) else { return false };
    let mut hit = false;
    if std::mem::take(&mut e.fresh) {
        r.show_here(ui, 70.0);
    }
    r.go(8.0);
    r.line(ui, 16.0);
    let (x, w) = (r.x() + 17.0, r.w() - 34.0);
    let mut y = r.y() + 14.0;
    // Its name.
    let (_, enter) = ui.input(id("icon set name"), rect(x, y, 200.0, 36.0), &mut e.name, t("Name"), 14.0, None);
    let name: String = e.name.text.trim().chars().take(24).collect();
    if !name.is_empty() && name != s.own_icon_sets[at].name {
        s.own_icon_sets[at].name = name;
        hit = true;
    }
    let done = ui.small_width(t("Done"), true);
    let closes = ui.small(id("icon set done"), t("Done"), Some(&icons::CHECK), rect(x + 208.0, y, done, 36.0), true, false) || enter;
    let words = t("Delete this set");
    let dw = ui.small_width(words, true);
    let gone = ui.small_sure(id("icon set delete"), words, t("Delete it?"), Some(&icons::REMOVE), rect(x + w - dw, y, dw, 36.0), true);
    y += 50.0;
    // Its buttons: the one whose icon is being picked is lit.
    let gap = 8.0;
    let cw = (w - gap * 5.0) / 6.0;
    for (n, (key, name)) in BUTTONS.iter().enumerate() {
        let b = rect(x + (n % SIDE) as f32 * (cw + gap), y + (n / SIDE) as f32 * 92.0, cw, 84.0);
        let k = id(("icon slot", key));
        let got = ui.press(k, b);
        let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let on = ui.glide(k ^ 1, if e.button == *key { 1.0 } else { 0.0 }, 220.0);
        ui.g.fill(b, 12.0, p.text.alpha(0.05 + 0.04 * h));
        ui.g.edge(b, 12.0, 2.0, p.accent.fade(on));
        let look = icon_sets::of(app, &e.set, key);
        icon_sets::draw_now(app, ui, look, rect(b.x, b.y + 8.0, b.w, 44.0), 22.0, p.text, 0.5, 1.0);
        ui.g.text_mid(t(name), rect(b.x + 6.0, b.bottom() - 27.0, b.w - 12.0, 18.0), &Font::new(11.5, 600).center(), p.subtle.mix(p.text, on));
        if got.clicked {
            e.button = key;
        }
    }
    y += 190.0;
    // What it can be: icons of theirs, then this button's in every set, then Yield's others.
    let now = s.own_icon_sets[at].icons.get(e.button).cloned().unwrap_or_else(|| format!("yield/{}", e.button));
    let theirs: Vec<(String, String)> = s.own_icons.iter().rev().map(|i| (format!("own/{}", i.file), i.name.clone())).collect();
    let yields: Vec<(String, String)> = SETS.iter().map(|s| (format!("{}/{}", s.id, e.button), t(s.name).to_string())).chain(icon_sets::MORE.iter().map(|m| (format!("yield/{}", m.0), String::new()))).collect();
    let plain = s.own_icon_sets[at].plain;
    let side = 44.0;
    let across = ((w + 4.0) / (side + 4.0)).floor().max(1.0);
    let step = (w + 4.0) / across;
    let mut drop = None;
    let mut choice = None;
    for (title, all) in [("Your icons", &theirs), ("Yield's icons", &yields)] {
        ui.g.text(t(title), rect(x + 2.0, y, w, 18.0), &Font::new(12.5, 600), p.subtle);
        y += 25.0;
        let mut n = 0;
        let mut next = || {
            let b = rect(x + (n as f32 % across) * step, y + (n as f32 / across).floor() * (side + 4.0), side, side);
            n += 1;
            b
        };
        if title == "Your icons" {
            let b = next();
            let k = id("icon file");
            let got = ui.press(k, b);
            let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
            ui.g.fill(b, 11.0, p.text.alpha(0.05 + 0.05 * h));
            ui.g.edge(b, 11.0, 1.2, p.text.alpha(0.2 + 0.2 * h));
            ui.g.icon(&icons::ADD, b, 15.0, p.text);
            if got.hover {
                ui.tip(k, b, t("Pick a file"));
            }
            if got.clicked {
                app.actions.push(crate::app::WindowAction::PickIcon);
            }
            if all.is_empty() {
                let f = Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(2);
                let r = rect(b.right() + 14.0, b.y, w - side - 18.0, side);
                let words = t("Add your own. SVG files look best; PNG, WebP and JPG work too.");
                let h = ui.g.measure(words, &f, r.w).1;
                ui.g.text(words, r.center(r.w, h), &f, p.subtle);
            }
        }
        for (what, name) in all {
            let Some(look) = icon_sets::find(app, what, plain) else { continue };
            let b = next();
            let k = id(("icon choice", what));
            let got = ui.press(k, b);
            let h = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 160.0);
            let on = ui.glide(k ^ 1, if *what == now { 1.0 } else { 0.0 }, 200.0);
            ui.g.fill(b, 11.0, p.raised.fade(h.max(on)));
            ui.g.edge(b, 11.0, 2.0, p.accent.fade(on));
            icon_sets::draw(app, ui, look, b, 17.0, p.text, 0.7);
            if got.hover && !name.is_empty() {
                ui.tip(k, b, name);
            }
            if got.clicked && *what != now {
                choice = Some(what.clone());
            }
            if let Some(file) = what.strip_prefix("own/").filter(|_| ui.inside(&b.inset(-3.0))) {
                // A small cross to take it away.
                let c = rect(b.right() - 13.0, b.y - 5.0, 18.0, 18.0);
                ui.g.circle(c.mid().0, c.mid().1, 9.0, p.floor);
                if ui.icon_button(k ^ 7, &icons::CLOSE, c, 8.0, t("Remove"), false) {
                    drop = Some(file.to_string());
                }
            }
        }
        y += (n as f32 / across).ceil() * (side + 4.0) + 12.0;
    }
    if let Some(c) = choice {
        s.own_icon_sets[at].icons.insert(e.button.into(), c);
        hit = true;
    }
    r.go(y - r.y());
    if s.own_icons.iter().any(|i| i.colorful && !i.full) {
        r.line(ui, 16.0);
        let mut colors = !plain;
        if r.switch(ui, &icons::PALETTE, "Keep their colors", "Icons of yours that have colors. Off, they're in one color like the others", &mut colors) {
            s.own_icon_sets[at].plain = !colors;
            hit = true;
        }
    }
    let set = e.set.clone();
    if !closes {
        app.icon_edit = Some(e);
    }
    if gone || drop.is_some() {
        // (Those change the settings themselves.)
        app.set = s.clone();
        match drop {
            Some(file) => app.drop_icon(&file),
            None => app.drop_icon_set(&set),
        }
        *s = app.set.clone();
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_2026_12_25_kept_still_works() {
        let v = || "dynamic".to_string();
        let mut s = Settings { logo: "ascii".into(), logo_color: v(), logo_fade_from: "#FF8800".into(), logo_fade_to: v(), logo_colors: vec![v(), v(), String::new()], ..Default::default() };
        s.sidebar_icons = IconLook { color: v(), fade_to: v(), on: v(), ..Default::default() };
        s.from_before();
        assert_eq!(s.logo, "plain");
        assert_eq!((s.logo_color.as_str(), s.logo_fade_from.as_str(), s.logo_fade_to.as_str()), ("dynamic1", "#FF8800", "dynamic2"));
        assert_eq!(s.logo_colors, ["dynamic1", "dynamic2", ""]);
        let i = &s.sidebar_icons;
        assert_eq!([&i.color, &i.fade_to, &i.on, &i.back], ["dynamic1", "dynamic2", "dynamic1", ""]);
    }

    #[test]
    fn it_comes_as_it_always_was() {
        let s = Size::of(&Settings::default());
        assert_eq!((s.closed, s.row, s.cover, s.margin(0.0), s.margin(1.0), s.column(0.0), s.column(1.0)), (72.0, 39.0, 32.0, 11.0, 11.0, 42.0, 42.0));
        assert_eq!((s.top(true), s.fold()), (54.4, 36.0));
        assert!((s.step() - 40.7).abs() < 0.001);
    }

    #[test]
    fn icons_always_fit() {
        for size in [0.0, 80.0, 95.0, 100.0, 125.0, 150.0, 900.0] {
            for width in [0.0, 56.0, 72.0, 120.0, 4000.0] {
                let s = Size::of(&Settings { sidebar_icons: IconLook { size, ..Default::default() }, sidebar_width: width, ..Default::default() });
                assert!(s.closed <= 120.0 && s.margin(0.0) >= 6.0 && s.column(0.0) >= s.cover + 9.99, "{size} {width}");
                assert!(s.row >= 16.5 * 1.25 * s.k && s.closed - 8.0 >= 2.0 * s.margin(0.0) + s.column(0.0) - 0.01);
            }
        }
    }

    #[test]
    fn every_button_has_a_place() {
        let of = |o: &[&str]| order(&Settings { sidebar_order: o.iter().map(|s| s.to_string()).collect(), ..Default::default() });
        assert_eq!(of(&[]), MOVABLE);
        assert_eq!(of(&["Search", "Home"]), ["Search", "Home", "Library", "Explore"]);
        assert_eq!(of(&["Search", "Search", "Nonsense", "Fold", "Explore"]), ["Search", "Explore", "Home", "Library"]);
    }
}
