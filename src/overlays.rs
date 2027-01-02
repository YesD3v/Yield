// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What floats over the app: search, menus, the playlist editor, Settings and the pill at the top.

use crate::app::{App, Item, Overlay, Way};
use crate::gfx::*;
use crate::icons;
use crate::lang::{t, tf};
use crate::model::*;
use crate::net::Silent;
use crate::ui::{Key, Ui, id};
use crate::{links, screens};

pub fn draw(app: &mut App, ui: &mut Ui, shade: f32) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    if shade > 0.0 && app.tour.is_none() {
        if app.overlay != Overlay::None {
            ui.wall(all);
            if ui.hit(id("shade"), all).clicked {
                app.leave();
            }
        }
        ui.g.frost(all, 0.0, shade);
        let dim = if ui.p.light { 0.2 } else { 0.45 };
        ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(dim * shade));
        crate::bar::show(app, ui, shade);
        // It rises into place.
        ui.g.push_move(moved(0.0, 40.0 * (1.0 - shade)));
        ui.g.push_opacity(all, shade);
        match app.overlay {
            Overlay::Search => search(app, ui),
            Overlay::Settings => crate::settings::draw(app, ui),
            Overlay::Editor => editor(app, ui),
            Overlay::Wrong => wrong(app, ui),
            Overlay::Review => review(app, ui),
            Overlay::Update => crate::update::draw(app, ui),
            Overlay::News => crate::news::draw(app, ui),
            Overlay::Month => crate::month::draw(app, ui),
            Overlay::Welcome | Overlay::None => {}
        }
        ui.g.pop_layer();
        ui.g.pop_move();
    }
    crate::welcome::draw(app, ui);
    menu(app, ui);
    // (The tour isn't interrupted.)
    if app.overlay != Overlay::Welcome {
        screens::notice(app, ui);
    }
}

pub fn card(ui: &mut Ui, r: Rect) {
    ui.wall(r);
    ui.hit(id(("card", r.w.to_bits())), r);
    let tint = ui.p.sheet;
    ui.pane(r, 18.0, tint, 1.0);
}

// ---------------------------------------------------------------- menus

fn menu(app: &mut App, ui: &mut Ui) {
    let Some(mut m) = app.menu.take() else { return };
    let all = rect(0.0, 0.0, ui.w, ui.h);
    ui.wall(all);
    let out = ui.hit(id("menu out"), all);
    if ui.keys.iter().any(|k| k.key == Key::Escape) {
        ui.keys.retain(|k| k.key != Key::Escape);
        ui.busy = true;
        // The one at the side first.
        let mut last = &mut m;
        while let Some(n) = last.open.filter(|n| last.subs.iter().any(|s| s.0 == *n && s.1.open.is_some())) {
            last = &mut last.subs.iter_mut().find(|s| s.0 == n).unwrap().1;
        }
        if last.open.take().is_some() {
            last.over = None;
            app.menu = Some(m);
        }
        return;
    }
    if out.clicked || out.right {
        ui.busy = true;
        return; // closed
    }
    match menu_card(app, ui, &mut m) {
        // (What it does may open a menu of its own.)
        Some(act) => {
            ui.busy = true;
            act(app);
        }
        None => app.menu = Some(m),
    }
}

const MENU_FONT: Font = Font::new(13.0, 600);

fn menu_size(ui: &mut Ui, items: &[Item]) -> (f32, f32) {
    let tall = items.iter().map(|i| if matches!(i, Item::Line) { 11.0 } else { 34.0 }).sum::<f32>() + 12.0;
    let wide = items.iter().map(|i| match i { Item::Do(_, s, _) | Item::More(_, s, _) => ui.g.measure(s, &MENU_FONT, 0.0).0, Item::Sure(_, s, sure, _) => ui.g.measure(s, &MENU_FONT, 0.0).0.max(ui.g.measure(t(sure), &MENU_FONT, 0.0).0), Item::Line => 0.0 }).fold(150.0, f32::max).min(290.0) + 66.0;
    (wide, tall)
}

/// One menu, and the one open beside it. Returns what was picked.
fn menu_card(app: &mut App, ui: &mut Ui, m: &mut crate::app::Menu) -> Option<crate::app::Act> {
    let v = ui.glide(id(("menu", m.number)), 1.0, 1.0);
    if m.room.is_none() {
        ui.launch(id(("menu", m.number)), 0.0, 1.0, 200.0);
    }
    let v = if m.room.is_none() { 0.0 } else { v };
    let (wide, tall) = menu_size(ui, &m.items);
    let h = tall.min(ui.h - 24.0);
    let x = m.at.0.min(ui.w - wide - 12.0).max(12.0);
    let y = m.at.1.min(ui.h - h - 12.0).max(12.0);
    let r = rect(x, y, wide, h);
    m.room = Some(r);
    ui.g.push_move(scaled(0.95 + 0.05 * v, x, y));
    ui.wall(r);
    ui.hit(id(("menu card", m.number)), r);
    let tint = ui.p.menu;
    ui.pane(r, 14.0, tint, v);
    ui.clip(r);
    let sid = Ui::scroll_id(("menu", m.number), false);
    let off = ui.scroll(sid, r, tall);
    ui.fade(sid, r);
    let mut y = r.y + 6.0 - off;
    let (mut picked, mut on, mut side) = (None, None, r.y);
    let mut ask = None;
    let fill = ui.p.hover.fade(v);
    ui.slide(id(("menu", m.number)), (r.x, r.y - off), fill, false);
    for (n, i) in m.items.iter().enumerate() {
        let p = ui.p;
        let (icon, text, more) = match i {
            Item::Line => {
                ui.g.fill(rect(r.x + 12.0, y + 5.0, r.w - 24.0, 1.0), 0.0, p.divider.fade(v));
                y += 11.0;
                continue;
            }
            Item::Do(icon, text, _) => (*icon, text.as_str(), false),
            Item::Sure(icon, text, sure, _) => (*icon, if m.asked == Some(n) { t(sure) } else { text.as_str() }, false),
            Item::More(icon, text, _) => (*icon, text.as_str(), true),
        };
        let b = rect(r.x + 6.0, y, r.w - 12.0, 34.0);
        let k = id(("item", m.number, n));
        let got = ui.press(k, b);
        // (The one whose choices are open stays lit while the pointer is in them.)
        let lit = got.hover || m.open == Some(n) && !r.has(ui.mouse.0, ui.mouse.1);
        let h = ui.glide(k, if lit { 1.0 } else { 0.0 }, 120.0);
        ui.light(k, b, 9.0, lit);
        // Asked once, it's red until it's clicked again or the pointer leaves.
        let red = if p.light { Color::hex(0xFFC5221F) } else { Color::hex(0xFFFF7B7B) };
        let asked = m.asked == Some(n);
        let (ink, quiet) = if asked { (red, red) } else { (p.text, p.subtle.mix(p.text, h)) };
        ui.g.icon(icon, rect(b.x + 6.0, b.y, 28.0, b.h), 13.0, quiet.fade(v));
        ui.g.text_mid(text, rect(b.x + 40.0, b.y, b.w - 52.0, b.h), &MENU_FONT, ink.fade(v));
        if more {
            ui.g.icon(&icons::RIGHT, rect(b.right() - 24.0, b.y, 16.0, b.h), 10.0, p.subtle.fade(v));
        }
        if got.hover {
            on = Some((n, more));
        }
        if m.open == Some(n) {
            side = y - 6.0;
        }
        if got.clicked {
            if more {
                m.over = Some((n, f64::MIN));
            } else if matches!(i, Item::Sure(..)) && !asked {
                ask = Some(n);
            } else {
                picked = Some(n);
            }
        }
        y += 34.0;
    }
    ui.slide_end();
    ui.unfade();
    ui.scrollbar(sid, r);
    ui.unclip();
    ui.g.pop_move();
    if let Some(n) = picked {
        if let Item::Do(_, _, act) | Item::Sure(_, _, _, act) = m.items.swap_remove(n) {
            return Some(act);
        }
    }
    if ask.is_some() {
        m.asked = ask;
        ui.busy = true;
    } else if m.asked.is_some() && on.map(|o: (usize, bool)| o.0) != m.asked {
        m.asked = None;
        ui.busy = true;
    }
    // Resting on one for a moment opens its choices, or closes another's (not at once: the way there may lead across it).
    if let Some((n, more)) = on {
        let since = match m.over {
            Some((i, at)) if i == n => at,
            _ => {
                m.over = Some((n, ui.now));
                ui.now
            }
        };
        let wait = if m.open.is_some() { 0.26 } else { 0.16 };
        if m.open == Some(n) {
        } else if ui.now - since < wait {
            if more || m.open.is_some() {
                ui.later(wait - (ui.now - since) + 0.005);
            }
        } else {
            m.open = more.then_some(n);
            ui.busy = true;
            if more && !m.subs.iter().any(|s| s.0 == n) {
                if let Item::More(_, _, make) = &mut m.items[n] {
                    let make = std::mem::replace(make, Box::new(|_| vec![]));
                    let items = make(app);
                    let number = app.next_number();
                    m.subs.push((n, crate::app::Menu::new((0.0, 0.0), items, number)));
                }
            }
            if let Some(s) = m.subs.iter_mut().find(|s| s.0 == n) {
                s.1.room = None; // it comes in again
                s.1.open = None;
            }
        }
    } else if r.has(ui.mouse.0, ui.mouse.1) {
        m.over = None;
    }
    let n = m.open?;
    let sub = &mut m.subs.iter_mut().find(|s| s.0 == n)?.1;
    let w = menu_size(ui, &sub.items).0;
    sub.at = (if r.right() + w + 8.0 < ui.w { r.right() - 4.0 } else { r.x - w + 4.0 }, if sub.room.is_some() && side == r.y { sub.at.1 } else { side.max(12.0) });
    menu_card(app, ui, sub)
}

// ---------------------------------------------------------------- search

/// Something found: a song, or a page.
enum Found {
    Song(Song, Vec<Song>),
    Tile(Tile),
}

/// What's said where there's nothing to show: that there isn't anything, or that nobody said so. In a few words, and what
/// that means.
fn nothing(why: Option<Silent>) -> (&'static str, &'static str) {
    match why {
        None => (t("Nothing found"), t("YouTube Music has nothing like that. Check the spelling, or try fewer words.")),
        Some(Silent::Limited) => (t("Rate limited by YouTube"), t("That's about your connection, not about what you searched for: YouTube turns it away for a while after many questions. Try again in a few minutes, or without a VPN.")),
        Some(Silent::Down) => (t("YouTube Music didn't answer"), t("Check your internet connection, then try again.")),
    }
}

/// The same in the middle of an empty list.
fn say_nothing(ui: &mut Ui, r: Rect, why: Option<Silent>) {
    let p = ui.p;
    let (title, about) = nothing(why);
    let (f, small) = (Font::new(13.5, 600).center(), Font { line: 17.0, ..Font::new(12.5, 500) }.wrap(0).center());
    if why.is_none() {
        ui.g.text_mid(title, r, &Font::new(13.0, 500).center(), p.subtle);
        return;
    }
    let w = (r.w - 40.0).min(420.0);
    let h = ui.g.measure(about, &small, w).1;
    let top = r.mid().1 - (24.0 + h) / 2.0;
    ui.g.text(title, rect(r.x, top, r.w, 20.0), &f, p.warn);
    ui.g.text(about, rect(r.mid().0 - w / 2.0, top + 24.0, w, h), &small, p.subtle);
}

fn search(app: &mut App, ui: &mut Ui) {
    crate::ai::looked_for(true);
    let w = 640f32.min(ui.w - 48.0);
    let x = (ui.w - w) / 2.0;
    let box_i = id("search box");
    if ui.focus.is_none() {
        ui.focus = Some(box_i);
    }
    let p = ui.p;
    let pane = |ui: &mut Ui, r: Rect| {
        ui.wall(r);
        ui.hit(id(("search pane", r.y.to_bits())), r);
        ui.g.shadow(r, 14.0, 30.0, 8.0, 0.3);
        ui.g.fill(r, 14.0, p.floor.alpha(0.7));
        ui.g.fill(r, 14.0, p.sheet);
        ui.pane_edge(r, 14.0);
    };
    // The bar.
    let bar = rect(x, 64.0, w, 54.0);
    pane(ui, bar);
    if app.search.busy || app.search.tiles_busy {
        ui.spinner(bar.x + 27.0, bar.mid().1, 7.5, p.subtle);
    } else {
        ui.g.icon(&icons::SEARCH, rect(bar.x + 1.0, bar.y, 52.0, 54.0), 16.0, p.subtle);
    }
    let mut e = std::mem::take(&mut app.search.edit);
    let (changed, enter) = ui.input_bare(box_i, rect(bar.x + 53.0, bar.y, w - 106.0, 54.0), &mut e, t("What do you want to listen to?"), 16.0);
    if !e.text.is_empty() {
        let b = rect(bar.right() - 37.0, bar.y + 14.0, 26.0, 26.0);
        ui.g.fill(b, 13.0, p.raised);
        if ui.icon_button(id("search clear"), &icons::CLOSE, b, 10.0, t("Clear"), false) {
            e.set("");
            app.search.edit = e;
            return app.search_changed();
        }
    }
    let empty = e.text.trim().is_empty();
    app.search.edit = e;
    let step: i32 = ui.keys.iter().map(|k| match k.key { crate::ui::Key::Down => 1, crate::ui::Key::Up => -1, _ => 0 }).sum();
    if changed {
        app.search.pick = None;
        app.search_changed();
    }
    let filter = app.search.filter;
    let mut all: Vec<Found> = vec![];
    let mut recent = vec![];
    // What's made with AI isn't shown, but it's said that it's there.
    let mut hidden = 0;
    let keep = !app.search.ai;
    if empty {
        recent = app.set.recent_searches.clone();
        if filter < 2 {
            let played: Vec<Song> = app.current.iter().chain(&app.history).take(30).cloned().collect();
            all = played.iter().map(|s| Found::Song(s.clone(), vec![s.clone()])).collect();
        }
    } else {
        if filter < 2 {
            let mut songs = app.search.songs.clone();
            let before = songs.len();
            songs.retain(|s| !keep || !crate::ai::silent(s));
            hidden += before - songs.len();
            all.extend(app.search.mine.iter().map(|s| Found::Song(s.clone(), vec![s.clone()])));
            let mine: Vec<String> = app.search.mine.iter().map(|s| s.key()).collect();
            all.extend(songs.iter().filter(|s| !mine.contains(&s.key())).take(if filter == 1 { 40 } else { 8 }).map(|s| Found::Song(s.clone(), songs.clone())));
        }
        let kinds = [TileKind::Artist, TileKind::Album, TileKind::Playlist];
        let tiles: Vec<&Tile> = app.search.tiles.iter().filter(|t| filter == 0 || filter > 1 && t.kind == kinds[filter as usize - 2]).collect();
        let before = tiles.len();
        let tiles: Vec<Found> = tiles.into_iter().filter(|t| !keep || !crate::ai::silent_tile(t)).map(|t| Found::Tile(t.clone())).collect();
        hidden += before - tiles.len();
        all.extend(tiles);
    }
    if links::parse(&app.search.edit.text).is_some() && enter {
        let text = app.search.edit.text.clone();
        app.import.set(&text);
        return app.import();
    }
    // The results.
    let f = Font::new(13.0, 600);
    let mut lines = 1;
    let mut cx = 0.0;
    for q in &recent {
        let cw = ui.g.measure(q, &f, 230.0).0.min(230.0) + 66.0;
        if cx + cw > w - 32.0 {
            (cx, lines) = (0.0, lines + 1);
        }
        cx += cw;
    }
    let recent_h = if recent.is_empty() { 0.0 } else { 42.0 + lines as f32 * 38.0 };
    let label_h = if empty && !all.is_empty() { 28.0 } else { 0.0 };
    // (What's shown may be songs, the others, or both.)
    let comes = filter < 2 && app.search.busy || filter != 1 && app.search.tiles_busy;
    let ghosts = comes && all.is_empty();
    let none = !empty && all.is_empty() && !ghosts;
    let hidden_h = if hidden > 0 { 44.0 } else { 0.0 };
    // Nobody answered, for all of what's shown here or for a part of it.
    let silent = match filter { 0 => app.search.silent.iter().flatten().next().copied(), n => app.search.silent[n as usize - 1] }.filter(|_| !empty && !comes);
    let (title, about) = nothing(silent);
    let small = Font { line: 18.0, ..Font::new(13.0, 500) }.wrap(0);
    let about = if hidden > 0 && silent.is_none() { "" } else { about }; // (there's something, but it's hidden)
    let about_h = if none && !about.is_empty() { ui.g.measure(about, &small, w - 60.0).1 + 4.0 } else { 0.0 };
    let list_h = if ghosts { 240.0 } else if none { 30.0 + about_h + if silent.is_some() { 48.0 } else { 0.0 } } else { all.len() as f32 * 60.0 };
    let part_h = if silent.is_some() && !none { 44.0 } else { 0.0 };
    let content = recent_h + label_h + 16.0 + list_h + part_h + hidden_h;
    let high = (54.0 + content).min(ui.h - 34.0 - 126.0);
    let high = ui.glide(id("search h"), high, 220.0);
    let r = rect(x, 126.0, w, high);
    pane(ui, r);
    let mut cx = r.x + 11.0;
    ui.slide(id("search tabs"), (r.x, r.y), p.raised, false);
    for (i, (icon, name)) in [(&icons::GRID, "All"), (&icons::NOTE, "Songs"), (&icons::ARTIST, "Artists"), (&icons::ALBUM, "Albums"), (&icons::PLAYLIST, "Playlists")].into_iter().enumerate() {
        let cw = ui.g.measure(t(name), &f, 0.0).0 + 36.0 + 10.0;
        let b = rect(cx, r.y + 11.0, cw, 32.0);
        let k = id(("find", i));
        let got = ui.press(k, b);
        let lit = ui.glide(k, if filter == i as u8 { 1.0 } else { 0.0 }, 220.0);
        let h = ui.glide(k ^ 1, if got.hover { 1.0 } else { 0.0 }, 160.0);
        ui.mark(k, b, 9.0, p.selected, filter == i as u8);
        ui.light(k, b, 9.0, got.hover && filter != i as u8);
        let c = p.subtle.mix(p.text, lit.max(h));
        ui.g.icon(icon, rect(b.x + 11.0, b.y, 14.0, b.h), 13.0, if lit > 0.5 { p.accent } else { c });
        ui.g.text_mid(t(name), rect(b.x + 36.0, b.y, cw, b.h), &f, c);
        if got.clicked {
            app.search.filter = i as u8;
            app.search.pick = None;
            app.search_tab();
        }
        cx += cw + 4.0;
    }
    ui.slide_end();
    ui.g.fill(rect(r.x + 15.0, r.y + 53.0, w - 30.0, 1.0), 0.0, p.divider);
    let view = rect(r.x + 1.0, r.y + 54.0, w - 2.0, (high - 55.0).max(0.0));
    ui.clip(view);
    let sid = Ui::scroll_id("search list", false);
    let off = ui.scroll(sid, view, content);
    ui.fade(sid, view);
    let mut y = view.y - off;
    if !recent.is_empty() {
        let small = Font::new(12.0, 600);
        ui.g.text_mid(t("Searched lately"), rect(view.x + 24.0, y + 12.0, 200.0, 24.0), &small, p.faint);
        let cw = ui.g.measure(t("Clear"), &small, 0.0).0 + 16.0;
        let b = rect(view.right() - 26.0 - cw, y + 12.0, cw, 24.0);
        let got = ui.press(id("forget all"), b);
        if got.hover {
            ui.g.fill(b, 8.0, p.hover);
        }
        ui.g.text_mid(t("Clear"), b, &small.center(), p.text);
        if got.clicked {
            app.set.recent_searches.clear();
            app.save_settings();
        }
        let (mut cx, mut cy) = (0.0, y + 42.0);
        for (n, q) in recent.iter().enumerate() {
            let tw = ui.g.measure(q, &f, 0.0).0.min(230.0);
            let cw = tw + 60.0;
            if cx + cw + 6.0 > w - 32.0 {
                (cx, cy) = (0.0, cy + 38.0);
            }
            let b = rect(view.x + 18.0 + cx, cy, cw, 32.0);
            let got = ui.press(id(("recent", n)), b);
            ui.g.fill(b, 12.0, p.raised);
            if got.hover {
                ui.g.fill(b, 12.0, p.hover);
            }
            ui.g.icon(&icons::HISTORY, rect(b.x + 11.0, b.y, 14.0, b.h), 12.5, p.text);
            ui.g.text_mid(q, rect(b.x + 34.0, b.y, tw + 2.0, b.h), &f, p.text);
            if ui.icon_button(id(("forget", n)), &icons::CLOSE, rect(b.right() - 26.0, b.y + 6.0, 20.0, 20.0), 7.5, t("Forget this one"), false) {
                app.set.recent_searches.retain(|r| r != q);
                app.save_settings();
            } else if got.clicked {
                app.search.edit.set(q);
                app.search_changed();
            }
            cx += cw + 6.0;
        }
        y += recent_h;
    }
    if label_h > 0.0 {
        ui.g.text(t("Played lately"), rect(view.x + 24.0, y + 12.0, 200.0, 16.0), &Font::new(12.0, 600), p.faint);
        y += label_h;
    }
    y += 8.0;
    if ghosts {
        for i in 0..4 {
            let y = y + i as f32 * 60.0;
            ui.ghost(rect(view.x + 18.0, y + 7.0, 46.0, 46.0), 8.0);
            ui.ghost(rect(view.x + 78.0, y + 16.0, 170.0, 11.0), 5.0);
            ui.ghost(rect(view.x + 78.0, y + 36.0, 100.0, 9.0), 4.0);
        }
    } else if none && app.search.since.is_none() {
        let x = view.x + 24.0;
        let (f, c) = if silent.is_some() { (Font::new(14.5, 700), p.warn) } else { (Font::new(14.0, 600), p.text) };
        ui.g.text(title, rect(x, y + 4.0, w - 60.0, 20.0), &f, c);
        if about_h > 0.0 {
            ui.g.text(about, rect(x, y + 28.0, w - 60.0, about_h), &small, p.subtle);
        }
        if silent.is_some() {
            let words = t("Try again");
            let b = rect(x, y + 34.0 + about_h, ui.pill_width(words, true), 34.0);
            if ui.pill(id("search again"), words, Some(&icons::AGAIN), b, false) {
                app.search_again();
            }
        }
    }
    // Enter takes the picked one: the first, or where the arrow keys went.
    app.search.back = if empty { None } else { all.iter().find_map(|h| match h { Found::Song(s, _) => links::cover(s), Found::Tile(t) => t.image.clone() }) };
    let pick = app.search.pick.or((!empty).then_some(0)).filter(|_| !all.is_empty()).map(|n| n.min(all.len() - 1));
    if step != 0 && !all.is_empty() {
        let to = pick.map_or(if step > 0 { 0 } else { all.len() as i32 - 1 }, |n| (n as i32 + step).clamp(0, all.len() as i32 - 1)) as usize;
        app.search.pick = Some(to);
        // Into view, with the one after it.
        let (from, now) = (y + off - view.y + to as f32 * 60.0, ui.scrolls.get(&sid).map_or(0.0, |s| s.to));
        ui.scroll_to(sid, now.clamp((from + 68.0 - view.h).max(0.0), from.max(0.0)), false);
    }
    ui.slide(id("search hits"), (view.x, view.y - off), p.raised, false);
    for (n, hit) in all.iter().enumerate() {
        let b = rect(view.x + 8.0, y + n as f32 * 60.0, w - 28.0, 60.0);
        let first = Some(n) == pick && enter;
        if !ui.sees(&b) && !first {
            continue;
        }
        let k = id(("found", n, empty));
        let got = ui.press(k, b);
        ui.mark(k, b, 10.0, p.selected, Some(n) == pick);
        if Some(n) == pick {
            ui.g.live.push(b);
        }
        ui.light(k, b, 10.0, got.hover && Some(n) != pick);
        let art = rect(b.x + 10.0, b.y + 7.0, 46.0, 46.0);
        let gray = match hit { Found::Song(s, _) => crate::ai::silent(s), Found::Tile(tl) => crate::ai::silent_tile(tl) };
        if gray {
            ui.g.push_opacity(b, 0.42);
        }
        let (title, sub, time) = match hit {
            Found::Song(s, _) => {
                screens::song_cover(app, ui, s, art, 8.0);
                (s.title.clone(), s.artist.clone(), s.duration_text())
            }
            Found::Tile(tl) => {
                let url = tl.image.as_deref().map(|u| app.tile_picture(u));
                screens::cover(app, ui, url.as_deref(), art, if tl.kind == TileKind::Artist { 23.0 } else { 8.0 });
                let kind = match tl.kind { TileKind::Artist => t("Artist"), TileKind::Album => t("Album"), _ => t("Playlist") };
                let sub = tl.subtitle.strip_prefix("Album · ").or(tl.subtitle.strip_prefix("Artist · ")).unwrap_or(&tl.subtitle);
                (tl.title.clone(), if sub.is_empty() || sub == "Artist" { kind.into() } else { format!("{kind} · {sub}") }, String::new())
            }
        };
        let room = b.w - 70.0 - 110.0;
        let ai = match hit { Found::Song(s, _) => crate::ai::tag(s), Found::Tile(tl) => crate::ai::tag_tile(tl) };
        let used = ui.g.text(&title, rect(b.x + 70.0, b.y + 11.0, room - if ai.is_some() { 24.5 } else { 0.0 }, 21.0), &Font::new(14.5, 700).of(Text::Songs), p.text).0;
        ui.g.text(&sub, rect(b.x + 70.0, b.y + 32.0, room, 18.0), &Font::new(12.5, 500), p.subtle);
        ui.g.text_mid(&time, rect(b.right() - 110.0, b.y, 58.0, b.h), &Font::new(13.0, 500).right(), p.subtle);
        if gray {
            ui.g.pop_layer();
        }
        if let Some(says) = ai {
            ui.ai_mark(b.x + 76.0 + used, b.y + 15.0, says);
        }
        let mb = rect(b.right() - 40.0, b.y + 15.0, 30.0, 30.0);
        ui.g.push_move(turned(90.0, mb.mid().0, mb.mid().1));
        let more = ui.icon_button(id(("found more", n)), &icons::MORE, mb, 14.0, t("More"), false);
        ui.g.pop_move();
        if more || got.right {
            let items = match hit {
                Found::Song(s, _) => app.song_menu(s, None),
                Found::Tile(tl) => app.tile_menu(tl),
            };
            app.show_menu(ui.mouse, items);
        } else if got.clicked || first {
            if let Found::Song(s, _) = hit && app.stays_silent(s) {
                continue;
            }
            app.remember_search();
            match hit {
                Found::Song(s, list) => {
                    app.overlay = Overlay::None;
                    let at = list.iter().position(|x| x.key() == s.key());
                    app.play_list(list.clone(), at.or(Some(0)), true);
                }
                Found::Tile(tl) => app.open_tile(tl),
            }
        } else if let (Found::Song(s, _), true) = (hit, got.hover) {
            crate::yt::YT.looked_at(s);
        }
    }
    if part_h > 0.0 {
        // Some of it is here, the rest wasn't answered.
        let f = Font::new(13.0, 500);
        let words = t(if silent == Some(Silent::Limited) { "Some results are missing: rate limited by YouTube" } else { "Some results are missing: YouTube Music didn't answer" });
        let at = view.x + 24.0;
        ui.g.text(words, rect(at, y + list_h + 13.5, w - 160.0, 18.0), &f, p.warn);
        let wide = ui.g.measure(words, &f, 0.0).0.min(w - 160.0) + 10.0;
        if screens::link(ui, id("search part again"), t("Try again"), rect(at + wide, y + list_h + 13.5, 120.0, 18.0), 13.0) {
            app.search_again();
        }
    }
    if hidden > 0 && !ghosts {
        let b = rect(view.x + 24.0, y + list_h + part_h + if none { 6.0 } else { 4.0 }, w - 60.0, 36.0);
        let words = if hidden == 1 { t("1 result made with AI is hidden").to_string() } else { tf("{0} results made with AI are hidden", &[&hidden]) };
        ui.g.text(&words, rect(b.x, b.y + 9.5, b.w, 18.0), &Font::new(13.0, 500), p.subtle);
        let at = b.x + ui.g.measure(&words, &Font::new(13.0, 500), 0.0).0 + 10.0;
        if screens::link(ui, id("show ai"), t("Show"), rect(at, b.y + 9.5, 120.0, 18.0), 13.0) {
            app.search.ai = true;
        }
    }
    ui.unfade();
    ui.unclip();
    ui.slide_end();
    ui.scrollbar(sid, view);
}

// ---------------------------------------------------------------- the playlist editor, and "Wrong song?"

fn editor(app: &mut App, ui: &mut Ui) {
    let r = rect(0.0, 0.0, ui.w, ui.h).center(620.0, 412.0);
    card(ui, r);
    let p = ui.p;
    let new = app.editor.id.is_none();
    ui.g.text(t(if new { "New playlist" } else { "Edit playlist" }), rect(r.x + 28.0, r.y + 20.0, 400.0, 30.0), &Font::heading(20.0), p.text);
    let c = rect(r.x + 28.0, r.y + 66.0, 212.0, 212.0);
    let name = id("editor name");
    if ui.focus.is_none() {
        ui.focus = Some(name);
    }
    let x = c.right() + 24.0;
    let w = r.right() - 28.0 - x;
    let (_, enter) = ui.input(name, rect(x, c.y, w, 44.0), &mut app.editor.name, t("Name"), 17.0, None);
    let (_, enter2) = ui.input(id("editor about"), rect(x, c.y + 54.0, w, 38.0), &mut app.editor.about, t("Description"), 13.5, None);
    crate::presets::colors(app, ui, x, c.y + 112.0);
    crate::presets::own(app, ui, x, c.y + 156.0);
    if !app.editor.songs.is_empty() {
        ui.g.text(&tf("{0} songs", &[&app.editor.songs.len()]), rect(x + 2.0, c.bottom() - 18.0, 200.0, 20.0), &Font::new(12.5, 500), p.subtle);
    }
    let y = r.bottom() - 58.0;
    if ui.pill(id("editor ok"), t(if new { "Create" } else { "Save" }), None, rect(r.right() - 28.0 - 104.0, y, 104.0, 36.0), true) || enter || enter2 {
        return app.keep_edit();
    }
    if ui.pill(id("editor no"), t("Cancel"), None, rect(r.right() - 28.0 - 212.0, y, 100.0, 36.0), false) {
        app.overlay = Overlay::None;
    }
    crate::presets::picker(app, ui, c, r.w - 56.0);
}

/// One of the songs to pick from.
const PICK_H: f32 = 62.0;

/// Songs to pick from. A click marks one; each has a button to listen to it. Returns the one that was clicked.
fn candidates(app: &mut App, ui: &mut Ui, key: u64, view: Rect, all: &[crate::yt::Candidate], song: &Track, pick: Option<&str>) -> Option<String> {
    let p = ui.p;
    let mut out = None;
    let sid = Ui::scroll_id(("candidates", key), false);
    let off = ui.scroll(sid, view, all.len() as f32 * PICK_H - 6.0);
    ui.clip(view);
    ui.fade(sid, view);
    ui.slide(id(("candidates light", key)), (view.x, view.y - off), p.raised, false);
    for (n, c) in all.iter().enumerate() {
        let k = id(("candidate", key, n));
        let row = rect(view.x + 20.0, view.y + n as f32 * PICK_H - off, view.w - 40.0, PICK_H - 6.0);
        if !ui.sees(&row) {
            continue;
        }
        let got = ui.press(k, row);
        let on = pick == Some(&c.id);
        let lit = ui.glide(k, if on { 1.0 } else { 0.0 }, 180.0);
        ui.light(k, row, 13.0, got.hover && !on);
        ui.g.fill(row, 13.0, p.selected.fade(lit));
        ui.g.edge(row, 13.0, 1.0, p.accent.fade(0.55 * lit));
        // What's marked has a check.
        let (cx, cy) = (row.x + 25.0, row.mid().1);
        let dot = rect(cx - 10.0, cy - 10.0, 20.0, 20.0);
        ui.g.edge(dot, 10.0, 1.5, p.faint.fade(1.0 - lit));
        if lit > 0.01 {
            ui.g.circle(cx, cy, 10.0 * (0.6 + 0.4 * lit), p.accent.fade(lit));
            ui.g.icon(&icons::CHECK, dot, 10.0, p.on_accent.fade(lit));
        }
        screens::cover(app, ui, c.image.as_deref(), rect(row.x + 48.0, cy - 21.0, 42.0, 42.0), 8.0);
        let (tx, room) = (row.x + 102.0, row.w - 102.0 - 62.0);
        ui.g.text(&c.title, rect(tx, row.y + 9.0, room, 20.0), &Font::new(13.5, 700).of(Text::Songs), p.text);
        let apart = (c.duration - song.duration).round();
        let odd = song.duration > 0.0 && c.duration > 0.0 && apart.abs() >= 2.0;
        let mut long = clock(c.duration);
        if odd {
            long += " ";
            long += &if apart > 0.0 { tf("({0} s longer)", &[&apart]) } else { tf("({0} s shorter)", &[&-apart]) };
        }
        let words = [long, c.artists.clone(), if c.explicit == Some(true) { t("explicit").into() } else { String::new() }, if c.music { String::new() } else { t("video").into() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        ui.g.text(&words, rect(tx, row.y + 29.0, room, 18.0), &Font::new(12.0, 500), if odd && apart.abs() > 6.0 { p.subtle.mix(p.warn, 0.7) } else { p.subtle });
        // Listening to it: always there, and under it how far it is.
        let b = rect(row.right() - 46.0, cy - 18.0, 36.0, 36.0);
        let mine = app.sample.id.as_deref() == Some(&c.id);
        if mine && app.sample.busy {
            ui.press(k ^ 2, b);
            let ink = ui.quiet(b, 12.0, 0.0, 1.0);
            ui.spinner(b.mid().0, b.mid().1, 7.0, ink);
        } else if ui.glass_button(k ^ 2, if mine { &icons::PAUSE } else { &icons::PLAY }, b, t(if mine { "Stop" } else { "Listen to it" }), mine) {
            app.try_song(c);
        }
        let here = ui.glide(k ^ 3, if mine { 1.0 } else { 0.0 }, 220.0);
        if here > 0.01 {
            let line = rect(tx, row.bottom() - 5.0, room, 2.0);
            ui.g.fill(line, 1.0, p.chip.fade(here));
            if mine {
                ui.g.fill(Rect { w: line.w * app.sample_at(), ..line }, 1.0, p.accent.fade(here));
                ui.busy |= !app.sample.busy;
            }
        }
        if got.clicked {
            out = Some(c.id.clone());
        }
    }
    ui.slide_end();
    ui.unfade();
    ui.unclip();
    ui.scrollbar(sid, view);
    // The keyboard does it too.
    let mut step = 0;
    ui.keys.retain(|k| {
        let by = match k.key {
            Key::Down => 1,
            Key::Up => -1,
            _ => 0,
        };
        step += by;
        by == 0
    });
    if step != 0 && !all.is_empty() {
        let now = all.iter().position(|c| pick == Some(&c.id));
        let to = now.map_or(0, |n| (n as i32 + step).rem_euclid(all.len() as i32) as usize);
        out = Some(all[to].id.clone());
    }
    out
}

/// The two buttons under songs to pick from: Some(true) is what's marked, Some(false) leaves things as they are.
fn decide(ui: &mut Ui, key: &str, r: Rect, ready: bool, (take, leave): (&str, &str)) -> Option<bool> {
    let (yes, no) = (ui.pill_width(t(take), false).max(120.0), ui.pill_width(t(leave), false).max(100.0));
    let y = r.bottom() - 56.0;
    let mut out = None;
    if ui.pill(id((key, "ignore")), t(leave), None, rect(r.right() - 28.0 - yes - 10.0 - no, y, no, 38.0), false) {
        out = Some(false);
    }
    let b = rect(r.right() - 28.0 - yes, y, yes, 38.0);
    let o = ui.glide(id((key, "ready")), if ready { 1.0 } else { 0.4 }, 200.0);
    ui.g.push_opacity(b.inset(-4.0), o);
    let was = ui.off;
    ui.off |= !ready;
    let mut enter = false;
    ui.keys.retain(|k| {
        enter |= k.key == Key::Enter;
        k.key != Key::Enter
    });
    if ui.pill(id((key, "confirm")), t(take), None, b, true) || enter && ready {
        out = Some(true);
    }
    ui.off = was;
    ui.g.pop_layer();
    out
}

/// The song that's looked at, above what there is for it.
fn asked(app: &mut App, ui: &mut Ui, s: &Song, why: &str, r: Rect) {
    let p = ui.p;
    ui.plate(r, 16.0, p.card);
    screens::song_cover(app, ui, s, rect(r.x + 14.0, r.y + 14.0, r.h - 28.0, r.h - 28.0), 10.0);
    let (x, w) = (r.x + r.h + 4.0, r.w - r.h - 20.0);
    let top = r.y + if why.is_empty() { (r.h - 42.0) / 2.0 } else { 14.0 };
    ui.g.text(&s.title, rect(x, top, w, 22.0), &Font::new(15.0, 700).of(Text::Songs), p.text);
    let line = [s.artist.clone(), s.duration_text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    ui.g.text(&line, rect(x, top + 22.0, w, 18.0), &Font::new(12.5, 500), p.subtle);
    if !why.is_empty() {
        ui.g.text(why, rect(x, top + 43.0, w, 18.0), &Font::new(12.5, 600), p.warn);
    }
}

/// Songs of an import that may be the wrong ones, one after the other: a settled one makes room for the next.
fn review(app: &mut App, ui: &mut Ui) {
    let all = app.doubtful.len();
    let Some(n) = app.doubtful.iter().position(|d| !d.settled) else {
        app.leave();
        return;
    };
    let d = app.doubtful[n].clone();
    let p = ui.p;
    let w = 640.0f32.min(ui.w - 40.0);
    let f = Font { line: 18.0, ..Font::new(13.0, 500) }.wrap(0);
    let nh = ui.g.measure(&app.review_note, &f, w - 56.0).1;
    let head = 58.0 + nh + 34.0;
    let want = head + 92.0 + 14.0 + d.choices.len().max(1) as f32 * PICK_H + 74.0;
    let high = ui.glide(id("review high"), want.min(ui.h - 60.0), 340.0);
    let r = rect(0.0, 0.0, ui.w, ui.h).center(w, high);
    card(ui, r);
    ui.g.text(t("Is this the right song?"), rect(r.x + 28.0, r.y + 22.0, w - 180.0, 32.0), &Font { display: true, ..Font::new(22.0, 700) }, p.text);
    if ui.icon_button(id("review close"), &icons::CLOSE, rect(r.right() - 48.0, r.y + 20.0, 30.0, 30.0), 11.0, "", false) {
        app.leave();
    }
    ui.g.text(&app.review_note, rect(r.x + 28.0, r.y + 56.0, w - 56.0, 60.0), &f, p.subtle);
    // How many are done.
    let done = app.doubtful.iter().filter(|d| d.settled).count();
    let bar = rect(r.x + 28.0, r.y + 58.0 + nh + 10.0, w - 56.0, 3.0);
    if all > 1 {
        ui.g.text_mid(&tf("{0} of {1}", &[&(done + 1), &all]), rect(r.right() - 160.0, r.y + 20.0, 100.0, 30.0), &Font::new(13.0, 600).right(), p.subtle);
        ui.g.fill(bar, 1.5, p.chip);
        let part = ui.glide(id("review part"), done as f32 / all as f32, 420.0);
        ui.g.fill(Rect { w: bar.w * part, ..bar }, 1.5, p.accent);
    }
    // Decided, it goes off to the left; then the next one comes in from the right.
    let gone = ui.glide(id("review out"), if app.review_out.is_some() { 1.0 } else { 0.0 }, 190.0);
    let come = ui.glide(id("review in"), 0.0, 420.0);
    let body = rect(r.x + 1.0, r.y + head, r.w - 2.0, r.h - head);
    ui.clip(body);
    ui.g.push_opacity(body, (1.0 - gone) * (1.0 - come));
    ui.g.push_move(moved(56.0 * come - 56.0 * gone, 0.0));
    let was = std::mem::replace(&mut ui.off, app.review_out.is_some());
    asked(app, ui, &d.song, &d.why, rect(r.x + 28.0, body.y, r.w - 56.0, 92.0));
    let list = rect(r.x + 8.0, body.y + 106.0, r.w - 16.0, (body.h - 106.0 - 74.0).max(0.0));
    if d.choices.is_empty() {
        ui.g.text_mid(t("Nothing found"), list, &Font::new(13.0, 500).center(), p.subtle);
    }
    if let Some(c) = candidates(app, ui, d.song.key().len() as u64 ^ id(d.song.key()), list, &d.choices, &d.song, d.pick.as_deref()) {
        app.doubtful[n].pick = Some(c);
    }
    ui.off = was;
    ui.g.pop_move();
    ui.g.pop_layer();
    ui.unclip();
    let was = std::mem::replace(&mut ui.off, app.review_out.is_some());
    if let Some(yes) = decide(ui, "review", r, d.pick.is_some(), ("Confirm", "Ignore")).filter(|_| app.review_out.is_none()) {
        app.review_out = Some(yes);
        app.stop_sample();
        ui.busy = true;
    }
    ui.off = was;
    if gone > 0.995 {
        if let Some(yes) = app.review_out.take() {
            ui.launch(id("review out"), 0.0, 0.0, 1.0);
            ui.launch(id("review in"), 1.0, 0.0, 420.0);
            app.pick_match(n, d.pick.filter(|_| yes));
        }
    }
}

/// Another upload for a song that plays the wrong one. Or for all songs an import couldn't find, one after the other: a
/// settled one makes room for the next.
fn wrong(app: &mut App, ui: &mut Ui) {
    let Some(s) = app.wrong.song.clone() else { return app.leave() };
    let p = ui.p;
    let (many, at) = (app.wrong.list.len(), app.wrong.at);
    let w = 640.0f32.min(ui.w - 40.0);
    let rows = if app.wrong.busy { 4 } else { app.wrong.choices.len().clamp(3, 6) };
    let head = if many > 1 { 76.0 } else { 62.0 };
    let high = ui.glide(id("wrong high"), (head + 76.0 + 58.0 + rows as f32 * PICK_H + 74.0).min(ui.h - 60.0), 340.0);
    let r = rect(0.0, 0.0, ui.w, ui.h).center(w, high);
    card(ui, r);
    ui.g.text(t(if many > 0 { "Find the right song" } else { "Wrong song?" }), rect(r.x + 28.0, r.y + 20.0, w - 200.0, 32.0), &Font { display: true, ..Font::new(22.0, 700) }, p.text);
    if ui.icon_button(id("wrong close"), &icons::CLOSE, rect(r.right() - 48.0, r.y + 20.0, 30.0, 30.0), 11.0, "", false) {
        return app.leave();
    }
    if many > 1 {
        ui.g.text_mid(&tf("{0} of {1}", &[&(at + 1), &many]), rect(r.right() - 160.0, r.y + 20.0, 100.0, 30.0), &Font::new(13.0, 600).right(), p.subtle);
        let bar = rect(r.x + 28.0, r.y + 60.0, w - 56.0, 3.0);
        ui.g.fill(bar, 1.5, p.chip);
        let part = ui.glide(id("wrong part"), at as f32 / many as f32, 420.0);
        ui.g.fill(Rect { w: bar.w * part, ..bar }, 1.5, p.accent);
    }
    // Decided, it goes off to one side; then the next one comes in from the other.
    let gone = ui.glide(id("wrong out"), if app.wrong.out.is_some() { 1.0 } else { 0.0 }, 170.0);
    let come = ui.glide(id("wrong in"), 0.0, 380.0);
    let side = if app.wrong.out == Some(Way::Back) || app.wrong.came_back { -1.0 } else { 1.0 };
    let body = rect(r.x + 1.0, r.y + head, r.w - 2.0, (r.h - head - 66.0).max(1.0));
    ui.clip(body);
    ui.g.push_opacity(body, (1.0 - gone) * (1.0 - come));
    ui.g.push_move(moved(side * (56.0 * come - 56.0 * gone), 0.0));
    let was = std::mem::replace(&mut ui.off, app.wrong.out.is_some());
    asked(app, ui, &s, "", rect(r.x + 28.0, body.y, r.w - 56.0, 76.0));
    // Not among them: with words of one's own.
    let mut e = std::mem::take(&mut app.wrong.words);
    let (typed, enter) = ui.input(id("wrong words"), rect(r.x + 28.0, body.y + 86.0, r.w - 56.0, 38.0), &mut e, t("Not here? Search for it yourself"), 13.5, Some(&icons::SEARCH));
    app.wrong.words = e;
    if typed {
        app.wrong.typed = Some(std::time::Instant::now());
    }
    if let Some(since) = app.wrong.typed {
        let left = 0.45 - since.elapsed().as_secs_f64();
        if enter || left <= 0.0 { app.search_others() } else { ui.later(left + 0.01) }
    }
    let list = rect(r.x + 8.0, body.y + 134.0, r.w - 16.0, (body.h - 134.0).max(0.0));
    let all = app.wrong.choices.clone();
    if app.wrong.busy {
        ui.spinner(list.mid().0, list.mid().1, 11.0, p.text);
    } else if all.is_empty() {
        say_nothing(ui, list, app.wrong.silent);
    }
    let pick = app.wrong.pick.clone();
    if !app.wrong.busy {
        if let Some(c) = candidates(app, ui, id(s.key()), list, &all, &s, pick.as_deref()) {
            app.wrong.pick = Some(c);
        }
    }
    ui.off = was;
    ui.g.pop_move();
    ui.g.pop_layer();
    ui.unclip();
    let ready = !app.wrong.busy && pick.as_ref().is_some_and(|p| all.iter().any(|c| c.id == *p));
    if many == 0 {
        match (decide(ui, "wrong", r, ready, ("Confirm", "Ignore")), pick) {
            (Some(true), Some(v)) => app.choose_other(&v),
            (Some(false), _) => app.leave(),
            _ => {}
        }
        return;
    }
    let was = std::mem::replace(&mut ui.off, app.wrong.out.is_some());
    let mut way = decide(ui, "missing", r, ready, ("Use this one", "Skip")).map(|yes| if yes { Way::Take } else { Way::Skip });
    let back = ui.pill_width(t("Back"), false).max(84.0);
    if at > 0 && ui.pill(id("missing back"), t("Back"), None, rect(r.x + 28.0, r.bottom() - 56.0, back, 38.0), false) {
        way = Some(Way::Back);
    }
    ui.off = was;
    if let Some(way) = way.filter(|_| app.wrong.out.is_none()) {
        app.wrong.out = Some(way);
        app.wrong.came_back = false;
        app.stop_sample();
        ui.busy = true;
    }
    if gone > 0.995 {
        if let Some(way) = app.wrong.out.take() {
            ui.launch(id("wrong out"), 0.0, 0.0, 1.0);
            ui.launch(id("wrong in"), 1.0, 0.0, 380.0);
            app.wrong.came_back = way == Way::Back;
            app.next_missing(way);
        }
    }
}
