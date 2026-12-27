// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Who's on a song: every artist by themself, each with their photo, and each leading to their page.

use crate::app::App;
use crate::gfx::*;
use crate::model::Song;
use crate::ui::{Ui, id};

/// How far a line has moved that's `over` too long for its place `r`: under the pointer it goes to its end, rests there,
/// comes back, and starts again. (Also while the pointer is on the row it's in, like all words that are too long.)
fn travel(ui: &mut Ui, i: u64, r: Rect, over: f32) -> f32 {
    if over <= 0.5 {
        return 0.0;
    }
    let (mx, my) = r.mid();
    let live = ui.g.live.iter().any(|a| a.has(mx, my));
    let secs = ui.since(i ^ 0x71, u64::from(live)).0;
    let way = 0.5 + over as f64 / 55.0;
    let (wait, there, back) = (0.35, way + 1.6, way + 1.2);
    let mut to = 0.0;
    if live {
        let at = secs - wait;
        let p = at.rem_euclid(there + back);
        if at >= 0.0 && p < there {
            to = over;
        }
        ui.later((if at < 0.0 { -at } else if p < there { there - p } else { there + back - p }) + 0.01);
    }
    ui.drift(i ^ 1, to, way as f32 * 1000.0)
}

/// The artists next to each other, `size` points big, in `r`. Until an artist's photo is here their name keeps to the
/// left; then it moves over, and the photo comes in where it was. More of them than there's room for move along under
/// the pointer. Returns how wide they are, at most `r.w`.
pub fn line(app: &mut App, ui: &mut Ui, place: &'static str, s: &Song, r: Rect, size: f32, o: f32) -> f32 {
    let p = ui.p;
    let f = Font::new(size, 500).of(if place == "bar" { Text::Player } else { Text::Details });
    let (side, gap) = ((size * 1.5).round(), size * 0.95);
    let all = s.everyone();
    let i = id((place, "artists", s.key()));
    let long = ui.sizes.get(&i).copied().unwrap_or(0.0);
    let over = (long - r.w).max(0.0);
    ui.hit(i, rect(r.x, r.y, long.min(r.w), r.h)); // (the gaps between them count too)
    let off = travel(ui, i, r, over);
    let faded = over > 0.5;
    if faded {
        ui.g.push_fade(r, true, if off > 0.5 { 14.0 } else { 0.0 }, if off < over - 0.5 { 26.0 } else { 0.0 });
    }
    let (from, my) = (r.x - off, r.mid().1);
    let mut x = from;
    for (n, a) in all.iter().enumerate() {
        let k = id((place, "artist", s.key(), n));
        let face = app.face(&a.name);
        let here = face.as_ref().is_some_and(|u| app.images.get(&ui.g, u, side, ui.now).is_some());
        let open = ui.drift(k ^ 1, if here { 1.0 } else { 0.0 }, 460.0);
        if n > 0 {
            // Between two names without a photo there's a dot; a photo takes its place.
            if open < 1.0 {
                ui.g.circle(x + gap / 2.0, my, size * 0.11, p.faint.fade(o * (1.0 - open)));
            }
            x += gap;
        }
        let w = ui.g.measure(&a.name, &f, 0.0).0;
        let b = rect(x, my - side / 2.0, (side + size * 0.45) * open + w, side);
        let shown = b.right() > r.x && b.x < r.right();
        if shown {
            let got = ui.press(k, Rect { x: b.x.max(r.x), w: b.right().min(r.right()) - b.x.max(r.x), ..b });
            let lit = ui.glide(k, if got.hover { 1.0 } else { 0.0 }, 150.0);
            let round = ((open - 0.45) / 0.55).clamp(0.0, 1.0);
            if round > 0.0 {
                let c = rect(b.x, b.y, side, side);
                let small = side * (0.12 * (1.0 - round) - 0.03 * lit);
                ui.g.push_opacity(c.inset(-2.0), round * o);
                crate::screens::cover(app, ui, face.as_deref(), c.inset(small), side / 2.0);
                ui.g.edge(c.inset(small), side / 2.0, 1.0, p.divider);
                ui.g.pop_layer();
            }
            let tx = b.right() - w;
            ui.g.text_mid(&a.name, rect(tx, my - size, w + 4.0, size * 2.0), &f, p.subtle.mix(p.text, lit).fade(o));
            if lit > 0.01 {
                ui.g.fill(rect(tx, my + size * 0.62, w, 1.0), 0.0, p.text.fade(0.8 * lit * o));
            }
            if got.clicked {
                app.cinema = false;
                app.open_credit(a);
            }
        }
        x = b.right();
    }
    if faded {
        ui.g.pop_layer();
    }
    let w = x - from;
    // (Only when it's really different: measured somewhere else it's off by a hair, and moving would start over.)
    if (w - long).abs() > 0.4 {
        ui.sizes.insert(i, w);
    }
    w.min(r.w)
}

/// The same as plain words, for lists: "A, B, C", where every name can be clicked.
pub fn words(app: &mut App, ui: &mut Ui, k: u64, s: &Song, r: Rect, size: f32) {
    let all = s.everyone();
    if all.len() < 2 {
        if crate::screens::link(ui, k, &s.artist, r, size) {
            app.open_artist(s);
        }
        return;
    }
    let (p, f) = (ui.p, Font::new(size, 500).of(Text::Details));
    let comma = ui.g.measure(",", &f, 0.0).0 + size * 0.28;
    let wide: Vec<f32> = all.iter().map(|a| ui.g.measure(&a.name, &f, 0.0).0).collect();
    let over = wide.iter().sum::<f32>() + comma * (all.len() - 1) as f32 - r.w;
    let off = travel(ui, id((k, "all")), r, over);
    let long = over > 0.5;
    if long {
        let room = rect(r.x, r.y - 2.0, r.w, r.h + 5.0);
        ui.clip(room);
        ui.g.push_fade(room, true, if off > 0.5 { 14.0 } else { 0.0 }, if off < over - 0.5 { 26.0 } else { 0.0 });
    }
    let mut x = r.x - off;
    for (n, a) in all.iter().enumerate() {
        let w = wide[n];
        if x + w > r.x && x < r.right() && crate::screens::link(ui, id((k, n)), &a.name, rect(x, r.y, w + 1.0, r.h), size) {
            app.open_credit(a);
        }
        x += w;
        if n + 1 < all.len() {
            ui.g.text(",", rect(x, r.y, 20.0, r.h), &f, p.subtle);
            x += comma;
        }
    }
    if long {
        ui.g.pop_layer();
        ui.unclip();
    }
}
