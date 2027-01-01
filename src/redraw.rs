// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Only what changed is drawn again. A frame is first written down, piece by piece, and compared with the one before it:
//! while music plays that's a wave, a few bars and the line under the song, not the whole window. What's drawn of it is
//! exactly what a whole frame would have there, as every piece that touches those places is drawn again, in order.

use crate::gfx::*;
use crate::space::Seen;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Interface;

/// What something is painted with.
#[derive(Clone)]
pub enum Paint {
    Plain(Color),
    /// From one place to another. (The key says which colors.)
    Fade((f32, f32), (f32, f32), u64, ID2D1GradientStopCollection),
    /// Out of the middle: where that is, and how far.
    Glow((f32, f32), (f32, f32), u64, ID2D1GradientStopCollection),
    Picture(ID2D1Bitmap1, Matrix3x2, f32),
}

#[derive(Clone)]
pub enum Mask {
    None,
    Round(Rect, f32),
    Shape(ID2D1Geometry),
}

/// One piece of a frame.
#[derive(Clone)]
pub enum Op {
    Clear(Color),
    /// Filled, with corners this round (less than none: a plain box).
    Box(Rect, f32, Paint),
    /// A line along the inside of a box, this wide.
    Edge(Rect, f32, f32, Paint),
    Dot(f32, f32, f32, Color),
    Line((f32, f32), (f32, f32), f32, Color),
    /// A line through many points, or what's between it and this height.
    Lines(Vec<(f32, f32)>, Result<f32, f32>, Color),
    /// Shapes with four corners as one, with a round pen drawn around them.
    Blocks(Vec<[(f32, f32); 4]>, f32, Color),
    Fill(ID2D1Geometry, Rect, Paint, bool),
    /// With a pen this wide, round or not.
    Draw(ID2D1Geometry, Rect, f32, bool, Paint, bool),
    Words(Rc<Laid>, (f32, f32), Paint, bool),
    Picture(ID2D1Bitmap1, Rect, f32, D2D1_INTERPOLATION_MODE),
    /// A picture made soft, over everything.
    Soft(ID2D1Bitmap1, f32),
    /// One that hangs in space, and how much of it is there.
    Space(ID2D1Bitmap1, Seen, f32, D2D1_INTERPOLATION_MODE),
    Clip(Rect),
    Unclip,
    Layer(Rect, Mask, f32, Option<Paint>),
    Unlayer,
    /// What's between these two is the scene that something floats over: it's drawn on a sheet of its own first, as it shows
    /// blurred through the glass. (`floating` finds them.)
    Scene,
    Unscene,
}

/// A piece, and where it is.
#[derive(Clone)]
pub struct Piece {
    pub op: Op,
    pub m: Matrix3x2,
    /// The same as in the last frame: it looks the same. (Everything it's inside of counts too.)
    key: u64,
    /// As far as what it's inside of lets it be seen, in pixels.
    within: Rect,
}

const EVERYWHERE: Rect = rect(-1e6, -1e6, 2e6, 2e6);

fn point(h: &mut DefaultHasher, p: (f32, f32)) {
    (p.0.to_bits(), p.1.to_bits()).hash(h);
}

fn area(h: &mut DefaultHasher, r: Rect) {
    [r.x, r.y, r.w, r.h].map(f32::to_bits).hash(h);
}

fn color(h: &mut DefaultHasher, c: Color) {
    [c.r, c.g, c.b, c.a].map(f32::to_bits).hash(h);
}

fn matrix(h: &mut DefaultHasher, m: Matrix3x2) {
    [m.m11, m.m12, m.m21, m.m22, m.m31, m.m32].map(f32::to_bits).hash(h);
}

impl Paint {
    fn hash(&self, h: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(h);
        match self {
            Paint::Plain(c) => color(h, *c),
            Paint::Fade(a, b, key, _) | Paint::Glow(a, b, key, _) => {
                point(h, *a);
                point(h, *b);
                key.hash(h);
            }
            // (Pictures and shapes never change once they're made, and the last frame holds on to its own: another one can't
            // have the same address.)
            Paint::Picture(b, m, o) => {
                (b.as_raw() as usize, o.to_bits()).hash(h);
                matrix(h, *m);
            }
        }
    }
}

impl Op {
    fn hash(&self, h: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(h);
        match self {
            Op::Clear(c) => color(h, *c),
            Op::Box(r, radius, p) => {
                area(h, *r);
                radius.to_bits().hash(h);
                p.hash(h);
            }
            Op::Edge(r, radius, width, p) => {
                area(h, *r);
                point(h, (*radius, *width));
                p.hash(h);
            }
            Op::Dot(x, y, r, c) => {
                [*x, *y, *r].map(f32::to_bits).hash(h);
                color(h, *c);
            }
            Op::Line(a, b, width, c) => {
                point(h, *a);
                point(h, *b);
                width.to_bits().hash(h);
                color(h, *c);
            }
            Op::Lines(all, how, c) => {
                all.iter().for_each(|p| point(h, *p));
                how.map(f32::to_bits).map_err(f32::to_bits).hash(h);
                color(h, *c);
            }
            Op::Blocks(all, pen, c) => {
                all.iter().flatten().for_each(|p| point(h, *p));
                pen.to_bits().hash(h);
                color(h, *c);
            }
            Op::Fill(g, _, p, rub) => {
                (g.as_raw() as usize, rub).hash(h);
                p.hash(h);
            }
            Op::Draw(g, _, width, round, p, rub) => {
                (g.as_raw() as usize, width.to_bits(), round, rub).hash(h);
                p.hash(h);
            }
            Op::Words(l, at, p, colorful) => {
                (Rc::as_ptr(l) as usize, colorful).hash(h);
                point(h, *at);
                p.hash(h);
            }
            Op::Picture(b, r, o, how) => {
                (b.as_raw() as usize, o.to_bits(), how.0).hash(h);
                area(h, *r);
            }
            Op::Soft(b, sigma) => (b.as_raw() as usize, sigma.to_bits()).hash(h),
            Op::Space(b, seen, o, how) => (b.as_raw() as usize, seen.0.map(f32::to_bits), o.to_bits(), how.0).hash(h),
            Op::Clip(r) => area(h, *r),
            Op::Layer(r, mask, o, p) => {
                area(h, *r);
                o.to_bits().hash(h);
                match mask {
                    Mask::None => {}
                    Mask::Round(r, radius) => {
                        area(h, *r);
                        radius.to_bits().hash(h);
                    }
                    Mask::Shape(g) => (g.as_raw() as usize).hash(h),
                }
                p.iter().for_each(|p| p.hash(h));
            }
            Op::Unclip | Op::Unlayer | Op::Scene | Op::Unscene => {}
        }
    }

    /// Where it draws at most, in its own terms. (None: anywhere.)
    fn reach(&self) -> Option<Rect> {
        let around = |all: &mut dyn Iterator<Item = &(f32, f32)>| {
            let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
            for p in all {
                (a, b) = ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)));
            }
            rect(a.0, a.1, b.0 - a.0, b.1 - a.1)
        };
        Some(match self {
            Op::Clear(_) | Op::Soft(..) | Op::Unclip | Op::Unlayer | Op::Scene | Op::Unscene => return None,
            Op::Box(r, ..) | Op::Picture(_, r, ..) | Op::Clip(r) | Op::Layer(r, ..) => *r,
            Op::Edge(r, _, width, _) => r.inset(-width / 2.0),
            Op::Dot(x, y, r, _) => rect(x - r, y - r, 2.0 * r, 2.0 * r),
            Op::Line(a, b, width, _) => around(&mut [*a, *b].iter()).inset(-width / 2.0),
            Op::Lines(all, Ok(width), _) => around(&mut all.iter()).inset(-width / 2.0),
            Op::Lines(all, Err(to), _) => around(&mut all.iter().chain(&[(all[0].0, *to)])),
            Op::Blocks(all, pen, _) => around(&mut all.iter().flatten()).inset(-pen / 2.0),
            Op::Fill(_, r, ..) => *r,
            Op::Space(_, seen, ..) => seen.reach(),
            // (A pen that isn't round can have long corners.)
            Op::Draw(_, r, width, round, ..) => r.inset(-width * if *round { 0.5 } else { 5.0 }),
            Op::Words(l, at, ..) => l.ink()?.shift(at.0, at.1),
        })
    }
}

/// A box somewhere in the window, in pixels.
fn pixels(r: Rect, m: Matrix3x2, scale: f32) -> Rect {
    let at = |x: f32, y: f32| ((x * m.m11 + y * m.m21 + m.m31) * scale, (x * m.m12 + y * m.m22 + m.m32) * scale);
    let all = [at(r.x, r.y), at(r.right(), r.y), at(r.x, r.bottom()), at(r.right(), r.bottom())];
    let (mut a, mut b) = (all[0], all[0]);
    for p in &all[1..] {
        (a, b) = ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)));
    }
    let r = rect(a.0, a.1, b.0 - a.0, b.1 - a.1);
    // (Soft edges reach into the next pixel.)
    if [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) { r.inset(-1.0) } else { EVERYWHERE }
}

impl Piece {
    /// Where it can be seen at most, in pixels.
    pub fn seen(&self, scale: f32) -> Rect {
        self.op.reach().map_or(self.within, |r| pixels(r, self.m, scale).meet(&self.within))
    }
}

/// A frame, written down.
pub struct List {
    pub all: Vec<Piece>,
    /// What's open around the next piece: its key, and how far it lets things be seen.
    around: Vec<(u64, Rect)>,
    scale: f32,
}

impl List {
    pub fn new(scale: f32, mut spare: Vec<Piece>) -> List {
        spare.clear();
        List { all: spare, around: vec![], scale }
    }

    pub fn put(&mut self, op: Op, m: Matrix3x2) {
        let (outer, mut within) = self.around.last().copied().unwrap_or((self.scale.to_bits() as u64, EVERYWHERE));
        let mut h = DefaultHasher::new();
        outer.hash(&mut h);
        matrix(&mut h, m);
        op.hash(&mut h);
        let key = h.finish();
        match &op {
            Op::Clip(r) | Op::Layer(r, ..) => {
                within = pixels(*r, m, self.scale).meet(&within);
                self.around.push((key, within));
            }
            Op::Unclip | Op::Unlayer => { self.around.pop(); }
            _ => {}
        }
        self.all.push(Piece { op, m, key, within });
    }
}

/// Whole pixels: left, top, right, bottom.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Px(pub i32, pub i32, pub i32, pub i32);

impl Px {
    /// (In steps of 32 pixels: something that moves a little is in the same place in the next frame.)
    fn of(r: Rect, w: u32, h: u32) -> Option<Px> {
        if r.w <= 0.0 || r.h <= 0.0 {
            return None;
        }
        let (down, up) = (|v: f32| (v.floor() as i32).div_euclid(32) * 32, |v: f32| (v.ceil() as i32 + 31).div_euclid(32) * 32);
        let p = Px(down(r.x).max(0), down(r.y).max(0), up(r.right()).min(w as i32), up(r.bottom()).min(h as i32));
        (p.0 < p.2 && p.1 < p.3).then_some(p)
    }

    fn with(self, o: Px) -> Px {
        Px(self.0.min(o.0), self.1.min(o.1), self.2.max(o.2), self.3.max(o.3))
    }

    fn size(self) -> i64 {
        (self.2 - self.0) as i64 * (self.3 - self.1) as i64
    }

    /// Large enough for all of an icon, and for all of the words that fade out: where Direct2D cuts through those, a pixel or
    /// two at the cut come out a little different.
    pub fn around(self, all: &[Piece], seen: &[Rect]) -> Px {
        let mut me = self;
        let small = |r: &Rect| r.w < 160.0 && r.h < 160.0;
        let whole = |p: &Piece, r: &Rect| match p.op {
            Op::Words(_, _, Paint::Fade(..), _) => true,
            Op::Fill(..) | Op::Draw(..) | Op::Blocks(..) | Op::Dot(..) | Op::Line(..) | Op::Lines(..) | Op::Box(..) | Op::Edge(..) => small(r),
            _ => false,
        };
        loop {
            let was = me;
            for (p, r) in all.iter().zip(seen) {
                if whole(p, r) && me.meets(r) {
                    me = me.with(Px((r.x.floor() as i32).max(0), (r.y.floor() as i32).max(0), r.right().ceil() as i32, r.bottom().ceil() as i32));
                }
            }
            if me == was {
                return me;
            }
        }
    }

    pub fn meets(self, r: &Rect) -> bool {
        r.w > 0.0 && r.h > 0.0 && r.x < self.2 as f32 && r.right() > self.0 as f32 && r.y < self.3 as f32 && r.bottom() > self.1 as f32
    }
}

/// What has to be drawn again.
#[derive(Clone, PartialEq, Debug)]
pub enum Changed {
    All,
    Only(Vec<Px>),
}

/// Fewer places than this are drawn one by one.
const PLACES: usize = 6;

impl Changed {
    /// Places next to each other are drawn as one.
    fn add(all: &mut Vec<Px>, mut p: Px) {
        while let Some(i) = all.iter().position(|o| o.with(p).size() <= o.size() + p.size() + 6000) {
            p = p.with(all.swap_remove(i));
        }
        all.push(p);
        if all.len() > PLACES {
            let grows = |a: usize, b: usize| all[a].with(all[b]).size() - all[a].size() - all[b].size();
            let (a, b) = (0..all.len()).flat_map(|b| (0..b).map(move |a| (a, b))).min_by_key(|(a, b)| grows(*a, *b)).unwrap_or((0, 1));
            let (b, a) = (all.swap_remove(b), all.swap_remove(a));
            Changed::add(all, a.with(b));
        }
    }

    /// As far around it as blurred glass shows it, and only in the window.
    pub fn spread(&self, far: i32, w: u32, h: u32) -> Changed {
        let Changed::Only(places) = self else { return Changed::All };
        let mut all = vec![];
        for p in places {
            Changed::add(&mut all, Px((p.0 - far).max(0), (p.1 - far).max(0), (p.2 + far).min(w as i32), (p.3 + far).min(h as i32)));
        }
        Changed::Only(all).or_all(w, h)
    }

    /// If it's most of the window, all of it is quicker.
    fn or_all(self, w: u32, h: u32) -> Changed {
        match self {
            Changed::Only(all) if all.iter().map(|p| p.size()).sum::<i64>() <= w as i64 * h as i64 * 6 / 10 => Changed::Only(all),
            _ => Changed::All,
        }
    }

    pub fn and(&self, o: &Changed) -> Changed {
        let (Changed::Only(a), Changed::Only(b)) = (self, o) else { return Changed::All };
        let mut all = a.clone();
        b.iter().for_each(|p| Changed::add(&mut all, *p));
        Changed::Only(all)
    }
}

/// Where the scene ends, in a frame where something floats over it.
pub fn floating(all: &[Piece]) -> Option<usize> {
    all.first().filter(|p| matches!(p.op, Op::Scene)).and_then(|_| all.iter().position(|p| matches!(p.op, Op::Unscene)))
}

/// What's different between two frames of a window this large.
pub fn changed(old: &[Piece], new: &[Piece], scale: f32, w: u32, h: u32) -> Changed {
    // (It has to begin with a clean sheet, or what was there before would shine through.)
    let clean = |all: &[Piece]| matches!(all.first(), Some(Piece { op: Op::Clear(_) | Op::Unscene, .. }));
    if !clean(old) || !clean(new) {
        return Changed::All;
    }
    let other = differ(old, new, |a, b| a.key == b.key);
    // Nearly everything moves (a page that's scrolled): that's quicker as a whole.
    if other.0.len() + other.1.len() > (old.len() + new.len()) / 4 + 12 {
        return Changed::All;
    }
    let mut all = vec![];
    for p in other.0.iter().map(|i| &old[*i]).chain(other.1.iter().map(|i| &new[*i])) {
        // (A clip alone paints nothing: what's in it has another key if it's another one.)
        if !matches!(p.op, Op::Clip(_) | Op::Unclip) {
            if let Some(p) = Px::of(p.seen(scale), w, h) {
                Changed::add(&mut all, p);
            }
        }
    }
    Changed::Only(all).or_all(w, h)
}

/// Goes through both side by side, and says which of the first and which of the second have no partner. What does have one
/// stands in the same order in both.
fn differ<T>(old: &[T], new: &[T], same: impl Fn(&T, &T) -> bool) -> (Vec<usize>, Vec<usize>) {
    const FAR: usize = 48;
    let (mut i, mut j) = (0, 0);
    let (mut gone, mut came) = (vec![], vec![]);
    while i < old.len() && j < new.len() {
        if same(&old[i], &new[j]) {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        // Another one in its place, or are there more or fewer now?
        let next = i + 1 < old.len() && j + 1 < new.len() && same(&old[i + 1], &new[j + 1]);
        let step = if next { None } else {
            (1..FAR).find_map(|k| {
                if j + k < new.len() && same(&old[i], &new[j + k]) { Some((0, k)) } else if i + k < old.len() && same(&old[i + k], &new[j]) { Some((k, 0)) } else { None }
            })
        };
        let (a, b) = step.unwrap_or((1, 1));
        gone.extend(i..i + a);
        came.extend(j..j + b);
        (i, j) = (i + a, j + b);
    }
    gone.extend(i..old.len());
    came.extend(j..new.len());
    (gone, came)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_no_partner() {
        let at = |a: &str, b: &str| {
            let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            let (gone, came) = differ(&a, &b, |a, b| a == b);
            (gone.iter().map(|i| a[*i]).collect::<String>(), came.iter().map(|i| b[*i]).collect::<String>())
        };
        let say = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(at("abcdef", "abcdef"), say("", ""));
        assert_eq!(at("abcdef", "abXdef"), say("c", "X"));
        assert_eq!(at("abcdef", "abXYcdef"), say("", "XY"));
        assert_eq!(at("abcdef", "abef"), say("cd", ""));
        assert_eq!(at("abcdef", "abcdefgh"), say("", "gh"));
        assert_eq!(at("", "ab"), say("", "ab"));
    }

    fn list(ops: &[(Op, Matrix3x2)]) -> List {
        let mut l = List::new(1.0, vec![]);
        ops.iter().for_each(|(o, m)| l.put(o.clone(), *m));
        l
    }

    fn frame(x: f32, shade: f32) -> List {
        let c = Color::rgb(1.0, 0.0, 0.0);
        list(&[
            (Op::Clear(Color::default()), IDENTITY),
            (Op::Box(rect(10.0, 10.0, 50.0, 50.0), 4.0, Paint::Plain(c)), IDENTITY),
            (Op::Layer(rect(200.0, 200.0, 300.0, 100.0), Mask::None, shade, None), IDENTITY),
            (Op::Dot(x, 250.0, 5.0, c), IDENTITY),
            (Op::Box(rect(400.0, 220.0, 400.0, 20.0), 0.0, Paint::Plain(c)), IDENTITY),
            (Op::Unlayer, IDENTITY),
        ])
    }

    #[test]
    fn only_what_changed() {
        let changed = |old: &[Piece], new: &List| changed(old, &new.all, 1.0, 1000, 800);
        assert_eq!(changed(&[], &frame(230.0, 1.0)), Changed::All, "nothing to compare with");
        assert_eq!(changed(&frame(230.0, 1.0).all, &frame(230.0, 1.0)), Changed::Only(vec![]));
        // The dot moved: where it was, and where it is.
        assert_eq!(changed(&frame(230.0, 1.0).all, &frame(240.0, 1.0)), Changed::Only(vec![Px(224, 224, 256, 256)]));
        // Out of what it's in, it can't be seen.
        assert_eq!(changed(&frame(120.0, 1.0).all, &frame(110.0, 1.0)), Changed::Only(vec![]));
        // What's around it is another one: so is everything in it.
        let Changed::Only(p) = changed(&frame(230.0, 1.0).all, &frame(230.0, 0.5)) else { panic!("not all of it") };
        assert_eq!(p, [Px(192, 192, 512, 320)]);
        assert_eq!(changed(&frame(230.0, 1.0).all, &list(&[(Op::Clear(Color::rgb(1.0, 1.0, 1.0)), IDENTITY)])), Changed::All);
    }

    #[test]
    fn under_glass() {
        let glass = |x: f32| {
            let mut l = List::new(1.0, vec![]);
            l.put(Op::Scene, IDENTITY);
            frame(x, 1.0).all.iter().for_each(|p| l.put(p.op.clone(), p.m));
            l.put(Op::Unscene, IDENTITY);
            l.put(Op::Box(rect(600.0, 600.0, 90.0, 90.0), 0.0, Paint::Plain(Color::default())), IDENTITY);
            l.all
        };
        let (a, b) = (glass(230.0), glass(240.0));
        let end = floating(&a).unwrap();
        assert_eq!((end, floating(&b), floating(&a[1..])), (7, Some(7), None));
        let under = changed(&a[1..end], &b[1..end], 1.0, 1000, 800);
        assert_eq!(under, Changed::Only(vec![Px(224, 224, 256, 256)]));
        assert_eq!(under.spread(70, 1000, 280), Changed::Only(vec![Px(154, 154, 326, 280)]), "it shows a little further through the glass");
        assert_eq!(changed(&a[end..], &b[end..], 1.0, 1000, 800), Changed::Only(vec![]), "what floats is the same");
        assert_eq!(changed(&a, &b, 1.0, 1000, 800), Changed::All);
    }

    #[test]
    fn places_become_one() {
        let mut all = vec![];
        for i in 0..40 {
            Changed::add(&mut all, Px(i * 20, 5, i * 20 + 30, 40));
        }
        assert_eq!(all, [Px(0, 5, 810, 40)], "next to each other");
        let mut all = vec![];
        for i in 0..40 {
            Changed::add(&mut all, Px(i * 200 % 1700, i * 90, i * 200 % 1700 + 30, i * 90 + 30));
        }
        assert!(all.len() <= PLACES);
        for i in 0..40 {
            let p = Px(i * 200 % 1700, i * 90, i * 200 % 1700 + 30, i * 90 + 30);
            assert!(all.iter().any(|a| a.with(p) == *a), "none is forgotten");
        }
    }
}
