// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What floats over the app: search, menus, the playlist editor, Settings and the pill at the top.

use crate::app::{App, Item, Menu, Overlay, WindowAction};
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::{t, tf};
use crate::model::*;
use crate::ui::{Key, Ui, id};
use crate::{links, screens};

pub fn draw(app: &mut App, ui: &mut Ui, shade: f32) {
    let all = rect(0.0, 0.0, ui.w, ui.h);
    if shade > 0.0 {
        if app.overlay != Overlay::None {
            ui.wall(all);
            if ui.hit(id("shade"), all).clicked {
                app.overlay = Overlay::None;
            }
        }
        ui.g.frost(all, 0.0, shade);
        let dim = if ui.p.light { 0.2 } else { 0.45 };
        ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(dim * shade));
        // It rises into place.
        ui.g.push_move(moved(0.0, 18.0 * (1.0 - shade)));
        ui.g.push_opacity(all, shade);
        match app.overlay {
            Overlay::Search => search(app, ui),
            Overlay::Settings => crate::settings::draw(app, ui),
            Overlay::Editor => editor(app, ui),
            Overlay::Wrong => wrong(app, ui),
            Overlay::Review => review(app, ui),
            Overlay::Update => crate::update::draw(app, ui),
            Overlay::None => {}
        }
        ui.g.pop_layer();
        ui.g.pop_move();
    }
    menu(app, ui);
    screens::notice(app, ui);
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

fn search(app: &mut App, ui: &mut Ui) {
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
    if app.search.busy {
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
    if empty {
        recent = app.set.recent_searches.clone();
        if filter < 2 {
            let played: Vec<Song> = app.current.iter().chain(&app.history).take(30).cloned().collect();
            all = played.iter().map(|s| Found::Song(s.clone(), vec![s.clone()])).collect();
        }
    } else {
        if filter < 2 {
            let songs = app.search.songs.clone();
            all.extend(app.search.mine.iter().map(|s| Found::Song(s.clone(), vec![s.clone()])));
            let mine: Vec<String> = app.search.mine.iter().map(|s| s.key()).collect();
            all.extend(songs.iter().filter(|s| !mine.contains(&s.key())).take(if filter == 1 { 40 } else { 8 }).map(|s| Found::Song(s.clone(), songs.clone())));
        }
        let kinds = [TileKind::Artist, TileKind::Album, TileKind::Playlist];
        all.extend(app.search.tiles.iter().filter(|t| filter == 0 || filter > 1 && t.kind == kinds[filter as usize - 2]).map(|t| Found::Tile(t.clone())));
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
    let ghosts = app.search.busy && all.is_empty();
    let none = !empty && all.is_empty() && !ghosts;
    let content = recent_h + label_h + 16.0 + if ghosts { 240.0 } else if none { 30.0 } else { all.len() as f32 * 60.0 };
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
        }
        cx += cw + 4.0;
    }
    ui.slide_end();
    ui.g.fill(rect(r.x + 15.0, r.y + 53.0, w - 30.0, 1.0), 0.0, p.divider);
    let view = rect(r.x + 1.0, r.y + 54.0, w - 2.0, (high - 55.0).max(0.0));
    ui.clip(view);
    let sid = Ui::scroll_id("search list", false);
    let off = ui.scroll(sid, view, content);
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
        ui.g.text(t("Nothing found"), rect(view.x + 24.0, y + 4.0, w, 20.0), &Font::new(14.0, 500), p.subtle);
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
        ui.g.text(&title, rect(b.x + 70.0, b.y + 11.0, room, 21.0), &Font::new(14.5, 700), p.text);
        ui.g.text(&sub, rect(b.x + 70.0, b.y + 32.0, room, 18.0), &Font::new(12.5, 500), p.subtle);
        ui.g.text_mid(&time, rect(b.right() - 110.0, b.y, 58.0, b.h), &Font::new(13.0, 500).right(), p.subtle);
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
            crate::yt::YT.warm(s.clone());
        }
    }
    ui.unclip();
    ui.slide_end();
    ui.scrollbar(sid, view);
}

// ---------------------------------------------------------------- the playlist editor, and "Wrong song?"

fn editor(app: &mut App, ui: &mut Ui) {
    let r = rect(0.0, 0.0, ui.w, ui.h).center(560.0, 290.0);
    card(ui, r);
    let p = ui.p;
    let new = app.editor.id.is_none();
    ui.g.text(t(if new { "New playlist" } else { "Edit playlist" }), rect(r.x + 24.0, r.y + 18.0, 400.0, 30.0), &Font::heading(20.0), p.text);
    let c = rect(r.x + 24.0, r.y + 62.0, 148.0, 148.0);
    let image = app.editor.cover.clone().or_else(|| app.editor.songs.iter().find_map(|s| links::cover(s)));
    screens::cover(app, ui, image.as_deref(), c, 12.0);
    let got = ui.press(id("editor cover"), c);
    let h = ui.glide(id("editor cover"), if got.hover { 1.0 } else { 0.0 }, 180.0);
    ui.g.fill(c, 12.0, Color::rgb(0.0, 0.0, 0.0).alpha(0.5 * h));
    ui.g.icon(&icons::PICTURE, c, 26.0, Color::rgb(1.0, 1.0, 1.0).fade(h));
    if got.clicked {
        app.actions.push(WindowAction::PickCover);
    }
    let name = id("editor name");
    if ui.focus.is_none() {
        ui.focus = Some(name);
    }
    let x = c.right() + 20.0;
    let (_, enter) = ui.input(name, rect(x, c.y, r.right() - 24.0 - x, 44.0), &mut app.editor.name, t("Name"), 17.0, None);
    let (_, enter2) = ui.input(id("editor about"), rect(x, c.y + 54.0, r.right() - 24.0 - x, 38.0), &mut app.editor.about, t("Description"), 13.5, None);
    if !app.editor.songs.is_empty() {
        ui.g.text(&tf("{0} songs", &[&app.editor.songs.len()]), rect(x + 2.0, c.y + 104.0, 200.0, 20.0), &Font::new(12.5, 500), p.subtle);
    }
    if ui.pill(id("editor ok"), t(if new { "Create" } else { "Save" }), None, rect(r.right() - 24.0 - 104.0, r.bottom() - 56.0, 104.0, 36.0), true) || enter || enter2 {
        return app.keep_edit();
    }
    if ui.pill(id("editor no"), t("Cancel"), None, rect(r.right() - 24.0 - 212.0, r.bottom() - 56.0, 100.0, 36.0), false) {
        app.overlay = Overlay::None;
    }
}

fn review(app: &mut App, ui: &mut Ui) {
    let r = rect(0.0, 0.0, ui.w, ui.h).center(720.0, 620f32.min(ui.h - 80.0));
    card(ui, r);
    let p = ui.p;
    ui.g.text(t("Is this the right song?"), rect(r.x + 28.0, r.y + 22.0, 500.0, 32.0), &Font { display: true, ..Font::new(22.0, 700) }, p.text);
    let f = Font { line: 18.0, ..Font::new(13.0, 500) }.wrap(0);
    let nh = ui.g.text(&app.review_note, rect(r.x + 28.0, r.y + 56.0, r.w - 100.0, 60.0), &f, p.subtle).1;
    if ui.icon_button(id("review close"), &icons::CLOSE, rect(r.right() - 48.0, r.y + 20.0, 30.0, 30.0), 11.0, "", false) {
        app.overlay = Overlay::None;
    }
    let top = r.y + 56.0 + nh + 14.0;
    let view = rect(r.x + 1.0, top, r.w - 2.0, r.bottom() - top - 2.0);
    ui.clip(view);
    let all = app.doubtful.clone();
    let high = |d: &crate::app::Doubtful| if d.settled { 62.0 } else { 76.0 + d.choices.len() as f32 * 54.0 + 52.0 };
    let tall: f32 = all.iter().map(|d| high(d) + 10.0).sum::<f32>() + 18.0;
    let sid = Ui::scroll_id("review", false);
    let mut y = view.y - ui.scroll(sid, view, tall);
    for (n, d) in all.iter().enumerate() {
        let h = high(d);
        let b = rect(view.x + 20.0, y, view.w - 44.0, h);
        y += h + 10.0;
        if !ui.sees(&b) {
            continue;
        }
        ui.plate(b, 16.0, p.card);
        screens::song_cover(app, ui, &d.song, rect(b.x + 14.0, b.y + 9.0, 44.0, 44.0), 8.0);
        ui.g.text(&d.song.title, rect(b.x + 72.0, b.y + 12.0, b.w - 72.0 - 380.0, 20.0), &Font::new(14.0, 700), p.text);
        let line = [d.song.artist.clone(), d.song.duration_text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        ui.g.text(&line, rect(b.x + 72.0, b.y + 33.0, b.w - 72.0 - 380.0, 18.0), &Font::new(12.0, 500), p.subtle);
        if d.settled {
            ui.g.icon(&icons::CHECK, rect(b.right() - 44.0, b.y, 24.0, b.h), 14.0, p.accent);
            continue;
        }
        ui.g.text(&d.why, rect(b.right() - 378.0, b.y + 22.0, 360.0, 18.0), &Font::new(12.5, 600).right(), p.warn);
        ui.slide(id(("match list", n)), (b.x, b.y), p.raised, false);
        for (i, c) in d.choices.iter().enumerate() {
            let k = id(("match", n, i));
            let row = rect(b.x + 8.0, b.y + 66.0 + i as f32 * 54.0, b.w - 16.0, 52.0);
            let got = ui.press(k, row);
            let on = d.pick.as_ref() == Some(&c.id);
            let lit = ui.glide(k, if on { 1.0 } else { 0.0 }, 160.0);
            ui.g.fill(row, 10.0, p.selected.fade(lit));
            ui.light(k, row, 10.0, got.hover && !on);
            screens::cover(app, ui, c.image.as_deref(), rect(row.x + 8.0, row.y + 6.0, 40.0, 40.0), 6.0);
            ui.g.text(&c.title, rect(row.x + 60.0, row.y + 8.0, row.w - 120.0, 19.0), &Font::new(13.0, 700), p.text);
            let apart = (c.duration - d.song.duration).round();
            let mut long = clock(c.duration);
            if d.song.duration > 0.0 && c.duration > 0.0 && apart.abs() >= 2.0 {
                long += " ";
                long += &if apart > 0.0 { tf("({0} s longer)", &[&apart]) } else { tf("({0} s shorter)", &[&-apart]) };
            }
            let words = [c.artists.clone(), long, if c.explicit == Some(true) { t("explicit").into() } else { String::new() }, if c.music { String::new() } else { t("video").into() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            ui.g.text(&words, rect(row.x + 60.0, row.y + 27.0, row.w - 120.0, 18.0), &Font::new(12.0, 500), p.subtle);
            if on {
                ui.g.icon(&icons::CHECK, rect(row.right() - 36.0, row.y, 24.0, row.h), 13.0, p.accent);
            }
            if got.clicked {
                app.pick_match(n, Some(c.id.clone()));
            }
        }
        let words = t(if d.pick.is_some() { "It's right" } else { "Leave it" });
        let w = ui.small_width(words, true);
        if ui.small(id(("match keep", n)), words, Some(&icons::CHECK), rect(b.x + 14.0, b.bottom() - 48.0, w, 36.0), d.pick.is_some(), false) {
            let keep = d.pick.clone();
            app.pick_match(n, keep);
        }
    }
    ui.unclip();
    ui.scrollbar(sid, view);
}

fn wrong(app: &mut App, ui: &mut Ui) {
    let r = rect(0.0, 0.0, ui.w, ui.h).center(620.0, 480f32.min(ui.h - 100.0));
    card(ui, r);
    let p = ui.p;
    let Some(s) = app.wrong.song.clone() else { return };
    ui.g.text(t("Wrong song?"), rect(r.x + 24.0, r.y + 18.0, 400.0, 30.0), &Font::heading(20.0), p.text);
    ui.g.text(&tf("Pick what “{0}” should play", &[&s.title]), rect(r.x + 24.0, r.y + 50.0, r.w - 48.0, 20.0), &Font::new(13.0, 500), p.subtle);
    let view = rect(r.x, r.y + 82.0, r.w, r.h - 92.0);
    if app.wrong.busy {
        return ui.spinner(view.mid().0, view.mid().1, 11.0, p.text);
    }
    ui.clip(view);
    let all = app.wrong.choices.clone();
    let sid = Ui::scroll_id("wrong", false);
    let off = ui.scroll(sid, view, all.len() as f32 * 58.0);
    ui.slide(id("wrong list"), (view.x, view.y - off), p.raised, false);
    for (n, c) in all.iter().enumerate() {
        let b = rect(r.x + 14.0, view.y + n as f32 * 58.0 - off, r.w - 28.0, 56.0);
        if !ui.sees(&b) {
            continue;
        }
        let got = ui.press(id(("choice", n)), b);
        ui.light(id(("choice", n)), b, 11.0, got.hover);
        screens::cover(app, ui, c.image.as_deref(), rect(b.x + 8.0, b.y + 7.0, 42.0, 42.0), 8.0);
        ui.g.text(&c.title, rect(b.x + 62.0, b.y + 10.0, b.w - 180.0, 20.0), &Font::new(14.0, 700), p.text);
        ui.g.text(&c.artists, rect(b.x + 62.0, b.y + 30.0, b.w - 180.0, 18.0), &Font::new(12.0, 500), p.subtle);
        let apart = c.duration - s.duration;
        let odd = s.duration > 0.0 && c.duration > 0.0 && apart.abs() > 6.0;
        ui.g.text_mid(&format!("{}{}", if c.music { "" } else { "video · " }, clock(c.duration)), rect(b.right() - 112.0, b.y, 100.0, b.h), &Font::new(12.5, 500).right(), if odd { p.warn } else { p.subtle });
        if got.clicked {
            let id = c.id.clone();
            app.choose_other(&id);
            break;
        }
    }
    ui.unclip();
    ui.scrollbar(sid, view);
}
