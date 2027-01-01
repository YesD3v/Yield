// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Songs put into the queue fly there: their cover goes in an arc from where you clicked to the queue's button, which
//! bounces when it lands.

use crate::app::App;
use crate::basics::scaled;
use crate::gfx::*;
use crate::ui::{Ui, id};

/// How long one is in the air, and how much later each further one starts, in seconds.
const LONG: f64 = 0.62;
const APART: f64 = 0.085;
/// How large it is when it starts and when it lands.
const SIZES: (f32, f32) = (54.0, 20.0);

/// Covers on their way.
#[derive(Default)]
pub struct Fly {
    /// Each with where it began and when. (Neither is known until it's drawn for the first time.)
    all: Vec<(Option<String>, Option<((f32, f32), f64)>)>,
    /// Where the queue's button was seen last, and in which frame.
    button: Option<(Rect, u64)>,
    landed: bool,
}

impl Fly {
    /// Up to four of these are seen on their way: an album isn't forty covers.
    pub fn off(&mut self, covers: impl Iterator<Item = Option<String>>) {
        let mut new: Vec<Option<String>> = vec![];
        for c in covers {
            if new.len() < 4 && !new.contains(&c) {
                new.push(c);
            }
        }
        self.all.truncate(8);
        self.all.extend(new.into_iter().map(|c| (c, None)));
    }
}

/// Where along its way it is: `t` from 0 to 1.
fn way(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    // (Over both of them, and higher the further it goes.)
    let far = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
    let top = ((from.0 + to.0) / 2.0, from.1.min(to.1) - (far * 0.28).clamp(50.0, 190.0));
    let mix = |a: f32, b: f32, c: f32| a * (1.0 - t) * (1.0 - t) + b * 2.0 * t * (1.0 - t) + c * t * t;
    (mix(from.0, top.0, to.0), mix(from.1, top.1, to.1))
}

/// The bar says where its button is, and draws it bounced.
pub fn button(app: &mut App, ui: &mut Ui, r: Rect, draw: impl FnOnce(&mut App, &mut Ui) -> bool) -> bool {
    app.fly.button = Some((r, ui.frame()));
    if std::mem::take(&mut app.fly.landed) {
        ui.launch(id("queue bounces"), 1.0, 0.0, 460.0);
    }
    let v = ui.glide(id("queue bounces"), 0.0, 460.0);
    if v <= 0.0 {
        return draw(app, ui);
    }
    // Up, a little under, and back.
    let k = 1.0 + 0.34 * v * (v * std::f32::consts::PI * 1.6).sin().max(-0.35);
    ui.g.push_move(scaled(k, r.mid().0, r.mid().1));
    let hit = draw(app, ui);
    ui.g.pop_move();
    hit
}

/// Over everything else.
pub fn draw(app: &mut App, ui: &mut Ui) {
    if app.fly.all.is_empty() {
        return;
    }
    let seen = app.fly.button.filter(|b| b.1 + 1 >= ui.frame()).map(|b| b.0.mid());
    // (No button to go to, like in Cinema: nothing flies.)
    let Some(to) = seen else { return app.fly.all.clear() };
    let (now, began) = (ui.now, ui.down_at);
    for (n, (_, at)) in app.fly.all.iter_mut().filter(|f| f.1.is_none()).enumerate() {
        *at = Some((began, now + n as f64 * APART));
    }
    let mut all = std::mem::take(&mut app.fly.all);
    all.retain(|(cover, at)| {
        let Some((from, since)) = *at else { return false };
        let t = ((now - since) / LONG) as f32;
        if t >= 1.0 {
            app.fly.landed = true;
            return false;
        }
        if t >= 0.0 {
            // Slowly off, and then faster and faster, as if it were pulled in.
            let e = t * t * (1.9 - 0.9 * t);
            let (x, y) = way(from, to, e);
            let side = SIZES.0 + (SIZES.1 - SIZES.0) * e;
            let come = (t / 0.14).min(1.0);
            let side = side * (0.6 + 0.4 * come);
            let r = rect(x - side / 2.0, y - side / 2.0, side, side);
            let radius = side * 0.2;
            let o = come * ((1.0 - t) / 0.045).min(1.0);
            ui.g.push_opacity(r.inset(-22.0), o);
            ui.g.shadow(r, radius, 16.0, 6.0, 0.45);
            crate::screens::cover(app, ui, cover.as_deref(), r, radius);
            ui.g.pop_layer();
        }
        true
    });
    app.fly.all = all;
    ui.busy = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_over_and_lands() {
        let (from, to) = ((300.0, 500.0), (1200.0, 760.0));
        assert_eq!((way(from, to, 0.0), way(from, to, 1.0)), (from, to));
        let top = (0..=100).map(|n| way(from, to, n as f32 / 100.0).1).fold(f32::MAX, f32::min);
        assert!(top < 500.0 && top > 200.0, "{top}");
        // An album is a few covers, and the same one is there once.
        let mut f = Fly::default();
        f.off((0..30).map(|n| Some(format!("{}", n / 3))));
        f.off([None, None].into_iter());
        assert_eq!(f.all.len(), 5);
    }
}
