// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The toolkit the screens are made of. Every frame is drawn from scratch: whatever is drawn also says what can be
//! clicked, and the next click goes to what's on top there. Frames are only drawn when something moves or changes.

use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::lang::t;
use crate::look::{Palette, palette};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

/// How wide the mark of a lossless song is.
pub const LOSSLESS: f32 = 18.0;

pub type Id = u64;

pub fn id(parts: impl Hash) -> Id {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Click,
    Scroll,
    /// Nothing under this can be reached.
    Wall,
}

struct Move {
    from: f32,
    to: f32,
    start: f64,
    ms: f32,
}

/// One highlight for a whole group of rows, tiles or buttons: it slides from what the pointer was on to what it's on
/// now. A second one sits on what's picked.
#[derive(Default)]
struct Slide {
    item: Option<Id>,
    /// What the group's items said while they were drawn: the highlight is drawn before them, so in the next frame.
    told: Option<(Id, Rect, f32, Color)>,
    from: Rect,
    to: Rect,
    start: f64,
    shown: (f32, f32, f64, f32),
    radius: f32,
    color: Color,
    used: u64,
}

impl Slide {
    fn visible(&self, now: f64) -> f32 {
        let (from, to, start, ms) = self.shown;
        from + (to - from) * ease_out(((now - start) * 1000.0) as f32 / ms.max(1.0))
    }
    fn place(&self, now: f64, ms: f32) -> Rect {
        let t = ease_out(((now - self.start) * 1000.0) as f32 / ms);
        let m = |a: f32, b: f32| a + (b - a) * t;
        rect(m(self.from.x, self.to.x), m(self.from.y, self.to.y), m(self.from.w, self.to.w), m(self.from.h, self.to.h))
    }
}

struct Group {
    id: Id,
    at: (f32, f32),
    fill: Color,
    /// Its buttons are items too (a toolbar), rather than buttons of their own in a row.
    buttons: bool,
    clips: usize,
}

impl Move {
    fn at(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * ease_out(((now - self.start) * 1000.0) as f32 / self.ms.max(1.0))
    }
}

#[derive(Default, Clone, Copy)]
pub struct Scroll {
    pub at: f32,
    pub to: f32,
    pub max: f32,
    pub used: u64,
    /// How quickly it closes in, when that isn't the usual (16 a second).
    pub rate: f32,
}

/// A row that's being dragged sideways: which one, where it was, and where the pointer has been lately.
struct Drag {
    row: Id,
    from: f32,
    on: bool,
    trail: Vec<(f64, f32)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Char(char),
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Tab,
    F(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// What happened to something since the last frame.
#[derive(Clone, Copy, Default)]
pub struct Got {
    pub hover: bool,
    pub down: bool,
    pub clicked: bool,
    pub double: bool,
    pub right: bool,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Text,
    Sideways,
    /// Nothing at all: the mouse rests in cinema.
    Hidden,
}

#[derive(Default)]
pub struct Edit {
    pub text: String,
    at: usize,
    all: bool,
    blink: f64,
}

impl Edit {
    pub fn set(&mut self, s: &str) {
        self.text = s.into();
        self.at = s.chars().count();
        self.all = false;
    }
    pub fn select_all(&mut self) {
        self.all = !self.text.is_empty();
    }
}

pub struct Ui {
    pub g: Card,
    pub p: Palette,
    /// How Liquid Glass is set, and what's behind it.
    pub glass: crate::glass::Glass,
    /// The dark palette, for what stays dark in the light theme.
    /// What small things that float are made of: the look's own color, dark or light enough to read on.
    pub tint: Color,
    pub dark: Palette,
    /// The cover's two colors (see `look::dynamic`), and the three a colorful logo comes with. Like the accent, they glide
    /// from one cover's to the next.
    pub cover: [Color; 2],
    pub three: [Color; 3],
    pub w: f32,
    pub h: f32,
    pub mouse: (f32, f32),
    pub now: f64,
    pub dt: f32,
    started: Instant,
    frame: u64,
    hits: Vec<(Id, Rect, Hit)>,
    before: Vec<(Id, Rect, Hit)>,
    clips: Vec<Rect>,
    hot: Option<Id>,
    active: Option<Id>,
    clicked: Option<Id>,
    double: Option<Id>,
    right: Option<Id>,
    pub is_down: bool,
    pub down_at: (f32, f32),
    drag: Option<Drag>,
    /// A press that no row has looked at yet.
    pressed: bool,
    moves: HashMap<Id, (Move, u64)>,
    slides: HashMap<Id, Slide>,
    groups: Vec<Group>,
    /// Where the mouse was when it last really moved, and when that was.
    rested: ((f32, f32), f64),
    pub scrolls: HashMap<Id, Scroll>,
    /// Something is moving: another frame is needed.
    pub busy: bool,
    /// Or one after this many seconds.
    pub soon: Option<f64>,
    wheel: (f32, f32),
    rolled: f32,
    pub keys: Vec<Press>,
    pub focus: Option<Id>,
    pub cursor: Cursor,
    tip: Option<(Id, String, Rect)>,
    tip_since: Option<(Id, f64)>,
    pub clipboard: Option<String>,
    pub wants_paste: bool,
    /// What's drawn now can't be used (a setting that another one rules out).
    pub off: bool,
    bare: bool,
    /// The box that's typed in is made of what the quiet buttons next to it are.
    plated: bool,
    /// How high things were the last time they were drawn.
    pub sizes: HashMap<Id, f32>,
    /// Whether something was on, and since when.
    turns: HashMap<Id, (bool, f64, u64)>,
    opened: HashMap<Id, (u64, f64, u64, bool)>,
    /// The button that was clicked once and asks "Sure?", and since when.
    asking: Option<(Id, f64)>,
    /// Icons that can turn into others: what each was, what it is, since when, and when it was last drawn.
    icons: HashMap<Id, (Icon, Icon, f64, u64)>,
    fades: Vec<bool>,
}

impl Ui {
    pub fn new(g: impl Into<Card>) -> Ui {
        let p = palette(false, false, Color::default());
        Ui {
            g: g.into(),
            p,
            glass: Default::default(),
            tint: Color::hex(0xFF1A1A1E),
            dark: p,
            cover: [p.accent; 2],
            three: [p.accent; 3],
            w: 0.0,
            h: 0.0,
            mouse: (-1.0, -1.0),
            now: 0.0,
            dt: 0.0,
            started: Instant::now(),
            frame: 0,
            hits: vec![],
            before: vec![],
            clips: vec![],
            hot: None,
            active: None,
            clicked: None,
            double: None,
            right: None,
            is_down: false,
            down_at: (0.0, 0.0),
            drag: None,
            pressed: false,
            moves: HashMap::new(),
            slides: HashMap::new(),
            groups: vec![],
            rested: ((-1.0, -1.0), 0.0),
            scrolls: HashMap::new(),
            busy: false,
            soon: None,
            wheel: (0.0, 0.0),
            rolled: 0.0,
            keys: vec![],
            focus: None,
            cursor: Cursor::Arrow,
            tip: None,
            tip_since: None,
            clipboard: None,
            wants_paste: false,
            off: false,
            bare: false,
            plated: false,
            sizes: HashMap::new(),
            asking: None,
            turns: HashMap::new(),
            opened: HashMap::new(),
            icons: HashMap::new(),
            fades: vec![],
        }
    }

    // ---------------------------------------------------------------- what comes in from the window

    fn over(&self, kinds: &[Hit]) -> Option<Id> {
        for (id, r, kind) in self.before.iter().rev() {
            if r.has(self.mouse.0, self.mouse.1) {
                if *kind == Hit::Wall {
                    return None;
                }
                if kinds.contains(kind) {
                    return Some(*id);
                }
            }
        }
        None
    }

    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        // (Windows also tells of moves that are none, when something is drawn under the pointer.)
        if (x - self.rested.0.0).abs() + (y - self.rested.0.1).abs() >= 2.0 {
            self.rested = ((x, y), self.started.elapsed().as_secs_f64());
        }
    }

    /// Counts the pictures drawn.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// For how long the mouse has been still.
    pub fn rest(&self) -> f64 {
        (self.now - self.rested.1).max(0.0)
    }

    pub fn stir(&mut self) {
        self.rested.1 = self.now;
    }

    pub fn mouse_down(&mut self, double: bool) {
        self.is_down = true;
        self.down_at = self.mouse;
        (self.drag, self.pressed) = (None, true);
        self.active = self.over(&[Hit::Click]);
        self.focus = None;
        if double {
            self.double = self.active;
        }
    }

    pub fn mouse_up(&mut self) {
        self.is_down = false;
        if self.active.is_some() && self.over(&[Hit::Click]) == self.active {
            self.clicked = self.active;
        }
        self.active = None;
    }

    /// Nothing is held any more, and nothing was clicked.
    pub fn let_go(&mut self) {
        self.is_down = false;
        self.active = None;
    }

    pub fn right_click(&mut self) {
        self.right = self.over(&[Hit::Click]);
    }

    /// How far the wheel turned since the last frame.
    pub fn wheel_now(&self) -> f32 {
        self.rolled
    }

    pub fn turn_wheel(&mut self, dx: f32, dy: f32) {
        self.wheel.0 += dx;
        self.wheel.1 += dy;
    }

    /// Whether the pointer is on something that can be clicked (for the title bar: it's not for dragging, then).
    pub fn on_control(&self) -> bool {
        self.before.iter().rev().any(|(_, r, k)| *k != Hit::Scroll && r.has(self.mouse.0, self.mouse.1))
    }

    // ---------------------------------------------------------------- frames

    pub fn begin(&mut self, w: f32, h: f32) {
        (self.w, self.h) = (w, h);
        let now = self.started.elapsed().as_secs_f64();
        self.dt = ((now - self.now) as f32).clamp(0.0, 0.1);
        self.now = now;
        self.frame += 1;
        self.busy = false;
        self.soon = None;
        self.cursor = Cursor::Arrow;
        self.hot = if self.active.is_some() { self.active.filter(|a| self.over(&[Hit::Click]) == Some(*a)) } else { self.over(&[Hit::Click]) };
        if self.drag.as_ref().is_some_and(|d| d.on) {
            self.hot = None; // what passes by under the pointer isn't pointed at
        }
        // Everything under the pointer down to the first wall: a row, and what's pointed at in it. (Not whole panels.)
        let dragging = self.drag.as_ref().is_some_and(|d| d.on);
        let (x, y) = self.mouse;
        let live = self.before.iter().rev().filter(|h| h.1.has(x, y)).take_while(|h| h.2 != Hit::Wall).filter(|h| !dragging && h.2 == Hit::Click && h.1.h < 260.0).map(|h| h.1).collect();
        self.g.tick(self.now, self.dt, live);
        self.hits.clear();
        self.groups.clear();
        self.fades.clear();
        self.clips = vec![rect(0.0, 0.0, w, h)];
        self.tip = None;
        self.rolled = self.wheel.1;
        if self.wheel != (0.0, 0.0) {
            // To the topmost thing that scrolls that way.
            for (id, r, kind) in self.before.iter().rev() {
                if !r.has(self.mouse.0, self.mouse.1) {
                    continue;
                }
                if *kind == Hit::Wall {
                    break;
                }
                if let (Hit::Scroll, Some(s)) = (kind, self.scrolls.get_mut(id)) {
                    let sideways = *id & 1 == 1;
                    let by = if sideways { self.wheel.0 } else { self.wheel.1 };
                    if by != 0.0 && s.max > 0.0 {
                        s.to = (s.to + by).clamp(0.0, s.max);
                        s.rate = 0.0;
                        break;
                    }
                }
            }
            self.wheel = (0.0, 0.0);
        }
    }

    pub fn end(&mut self) {
        while !self.groups.is_empty() {
            self.slide_end();
        }
        self.draw_tip();
        self.busy |= self.g.tickers.moving;
        if let Some(s) = self.g.tickers.wake {
            self.later(s + 0.002);
        }
        std::mem::swap(&mut self.before, &mut self.hits);
        // What was clicked may have changed something that's already drawn: once more, so it starts to move.
        self.busy |= self.clicked.is_some() || self.double.is_some() || self.right.is_some();
        (self.clicked, self.double, self.right) = (None, None, None);
        self.pressed = false;
        if !self.is_down {
            self.drag = None;
        }
        self.keys.clear();
        let now = self.frame;
        if now % 128 == 0 {
            self.moves.retain(|_, (_, used)| now - *used < 600);
            self.slides.retain(|_, s| now - s.used < 600);
            self.turns.retain(|_, t| now - t.2 < 600);
            self.icons.retain(|_, t| now - t.3 < 600);
        }
        // Something new may be under a resting pointer.
        if self.active.is_none() && self.over(&[Hit::Click]) != self.hot {
            self.busy = true;
        }
    }

    /// A value that glides to where it should be. The first time it's there at once.
    pub fn glide(&mut self, id: Id, to: f32, ms: f32) -> f32 {
        let (now, frame) = (self.now, self.frame);
        let (m, used) = self.moves.entry(id).or_insert((Move { from: to, to, start: now - 100.0, ms }, frame));
        if frame - *used > 4 && m.to != to {
            // It was out of sight: no gliding from a long time ago.
            *m = Move { from: to, to, start: now - 100.0, ms };
        }
        *used = frame;
        if m.to != to {
            *m = Move { from: m.at(now), to, start: now, ms };
        }
        let v = m.at(now);
        if (now - m.start) * 1000.0 < m.ms as f64 {
            self.busy = true;
        }
        v
    }

    /// For how many seconds `i` has shown `what`, counted from when it came up or changed, and whether it went on to a
    /// higher number by that.
    pub fn since(&mut self, i: Id, what: u64) -> (f64, bool) {
        let (now, frame) = (self.now, self.frame);
        let o = self.opened.entry(i).or_insert((what, now, frame, true));
        if o.0 != what || frame - o.2 > 4 {
            *o = (what, now, frame, frame - o.2 > 4 || what > o.0);
        }
        o.2 = frame;
        (now - o.1, o.3)
    }

    /// For how many seconds something has been on (or off) while it could be seen; very long if it was when it came up.
    pub fn turned(&mut self, id: Id, on: bool) -> f32 {
        let (now, frame) = (self.now, self.frame);
        let t = self.turns.entry(id).or_insert((on, now - 100.0, frame));
        if t.0 != on {
            *t = (on, if frame - t.2 > 4 { now - 100.0 } else { now }, frame);
        }
        t.2 = frame;
        (now - t.1) as f32
    }

    /// Starts a group with one highlight for all of it (see `Slide`), drawn here, behind what comes next. `at` is where
    /// the group is scrolled to, so the highlight stays on its row. Ends with `slide_end`.
    pub fn slide(&mut self, group: Id, at: (f32, f32), fill: Color, buttons: bool) {
        for (part, ms, come, go) in [(1, 260.0, 140.0, 160.0), (0, 190.0, 110.0, 200.0)] {
            let (now, frame) = (self.now, self.frame);
            let s = self.slides.entry(group ^ part).or_default();
            if frame - s.used > 4 {
                *s = Slide::default(); // it was out of sight: nothing to slide from
            }
            s.used = frame;
            let seen = s.visible(now);
            match s.told.take() {
                Some((item, r, radius, color)) => {
                    if s.item != Some(item) {
                        let there = seen > 0.05;
                        (s.from, s.start) = if there { (s.place(now, ms), now) } else { (r, now - 10.0) };
                        // What's picked is there at once when the group comes up.
                        s.shown = (if part == 1 && !there { 1.0 } else { seen }, 1.0, now, come);
                        s.item = Some(item);
                    }
                    (s.to, s.radius, s.color) = (r, radius, color);
                }
                None if s.item.is_some() => {
                    s.item = None;
                    s.shown = (seen, 0.0, now, go);
                }
                None => {}
            }
            let seen = s.visible(now);
            let moving = (now - s.start) * 1000.0 < ms as f64 || (now - s.shown.2) * 1000.0 < s.shown.3 as f64;
            let (r, radius, color) = (s.place(now, ms).shift(at.0, at.1), s.radius, s.color);
            if seen > 0.002 && r.w > 1.0 && r.h > 1.0 {
                self.busy |= moving;
                self.g.fill(r, radius.min(r.w.min(r.h) / 2.0), color.fade(seen));
            }
        }
        self.groups.push(Group { id: group, at, fill, buttons, clips: self.clips.len() });
    }

    pub fn slide_end(&mut self) {
        let Some(g) = self.groups.pop() else { return };
        for part in 0..2 {
            if self.slides.get(&(g.id ^ part)).is_some_and(|s| s.item != s.told.as_ref().map(|t| t.0)) {
                self.busy = true;
            }
        }
    }

    fn tell(&mut self, part: u64, item: Id, r: Rect, radius: f32, color: Color) {
        let Some(g) = self.groups.last() else { return };
        // In a list that scrolls inside the group: only as far as it can be seen.
        let r = self.clips[g.clips.min(self.clips.len())..].iter().fold(r, |r, c| r.meet(c)).shift(-g.at.0, -g.at.1);
        if r.w <= 1.0 || r.h <= 1.0 {
            return;
        }
        if let Some(s) = self.slides.get_mut(&(g.id ^ part)) {
            self.busy |= s.item != Some(item);
            s.told = Some((item, r, radius, color));
        }
    }

    /// Something that lights up under the pointer: the group's highlight goes there, or it lights up by itself.
    pub fn light(&mut self, item: Id, r: Rect, radius: f32, on: bool) {
        if let Some(fill) = self.groups.last().map(|g| g.fill) {
            if on {
                self.tell(0, item, r, radius, fill);
            }
        } else {
            let h = self.glide(id((item, "light")), if on { 1.0 } else { 0.0 }, if on { 110.0 } else { 200.0 });
            let c = self.p.raised;
            self.g.fill(r, radius, c.fade(h));
        }
    }

    /// The same for what's picked in a group.
    pub fn mark(&mut self, item: Id, r: Rect, radius: f32, color: Color, on: bool) {
        if self.groups.is_empty() {
            let h = self.glide(id((item, "mark")), if on { 1.0 } else { 0.0 }, 260.0);
            self.g.fill(r, radius, color.fade(h));
        } else if on {
            self.tell(1, item, r, radius, color);
        }
    }

    /// Like `glide`, starting as gently as it ends.
    pub fn drift(&mut self, id: Id, to: f32, ms: f32) -> f32 {
        let key = id ^ 0x3D;
        let aim = self.scrolls.entry(key).or_insert(Scroll { at: to, to, ..Default::default() });
        if aim.to != to {
            // From where it is now (kept in `at`), timed by a plain glide.
            (aim.at, aim.to) = (aim.at + (aim.to - aim.at) * (aim.max), to);
            self.launch(id, 0.0, 1.0, ms);
        }
        let start = self.moves.get(&id).map_or(-100.0, |m| m.0.start);
        if let Some(m) = self.moves.get_mut(&id) {
            m.1 = self.frame;
        }
        let t = (((self.now - start) * 1000.0) as f32 / ms).clamp(0.0, 1.0);
        let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
        self.busy |= t < 1.0;
        let aim = self.scrolls.get_mut(&key).unwrap();
        aim.max = e;
        aim.at + (aim.to - aim.at) * e
    }

    /// Starts over from `from`, gliding to `to`.
    pub fn launch(&mut self, id: Id, from: f32, to: f32, ms: f32) {
        self.moves.insert(id, (Move { from, to, start: self.now, ms }, self.frame));
        self.busy = true;
    }

    // ---------------------------------------------------------------- pointing and clicking

    pub fn clip(&mut self, r: Rect) {
        let r = self.clips.last().unwrap().meet(&r);
        self.clips.push(r);
        self.g.push_clip(r);
    }

    pub fn unclip(&mut self) {
        self.clips.pop();
        self.g.pop_clip();
    }

    pub fn sees(&self, r: &Rect) -> bool {
        let c = self.clips.last().unwrap().meet(r);
        c.w > 0.0 && c.h > 0.0
    }

    pub fn hit(&mut self, id: Id, r: Rect) -> Got {
        if self.off {
            return Got::default();
        }
        let r = self.clips.last().unwrap().meet(&r);
        if r.w > 0.0 && r.h > 0.0 {
            self.hits.push((id, r, Hit::Click));
        }
        let me = Some(id);
        Got { hover: self.hot == me, down: self.active == me, clicked: self.clicked == me, double: self.double == me, right: self.right == me }
    }

    /// Whether the mouse button went down on this, and still is.
    pub fn holds(&self, id: Id) -> bool {
        self.is_down && self.active == Some(id)
    }

    /// Moves something that scrolls on by a little, right away.
    pub fn nudge(&mut self, id: Id, by: f32) {
        if let Some(s) = self.scrolls.get_mut(&id) {
            s.to = (s.to + by).clamp(0.0, s.max);
            s.at = s.to;
        }
    }

    /// Like `hit`, with a hand for a pointer.
    pub fn press(&mut self, id: Id, r: Rect) -> Got {
        let g = self.hit(id, r);
        if g.hover {
            self.cursor = Cursor::Hand;
        }
        g
    }

    /// Another frame in this many seconds.
    pub fn later(&mut self, secs: f64) {
        self.soon = Some(self.soon.map_or(secs, |s| s.min(secs)));
    }

    pub fn wall(&mut self, r: Rect) {
        self.hits.push((0, r, Hit::Wall));
    }

    /// Whether the pointer is in here and nothing is on top.
    pub fn inside(&self, r: &Rect) -> bool {
        r.has(self.mouse.0, self.mouse.1) && self.clips.last().unwrap().has(self.mouse.0, self.mouse.1)
    }

    pub fn tip(&mut self, id: Id, r: Rect, text: &str) {
        self.tip = Some((id, text.into(), r));
    }

    fn draw_tip(&mut self) {
        let Some((id, text, r)) = self.tip.take().filter(|_| !self.is_down) else {
            self.tip_since = None;
            return;
        };
        let since = match self.tip_since {
            Some((i, at)) if i == id => at,
            _ => {
                self.tip_since = Some((id, self.now));
                self.now
            }
        };
        let shown = ((self.now - since - 0.55) / 0.14).clamp(0.0, 1.0) as f32;
        if shown < 1.0 {
            self.busy = true;
        }
        if shown <= 0.0 {
            return;
        }
        let f = Font::new(12.0, 600);
        let (w, h) = self.g.measure(&text, &f, 320.0);
        let (bw, bh) = (w + 20.0, h + 12.0);
        let x = (r.mid().0 - bw / 2.0).clamp(6.0, (self.w - bw - 6.0).max(6.0));
        let y = if r.bottom() + bh + 10.0 < self.h { r.bottom() + 7.0 } else { r.y - bh - 7.0 };
        let b = rect(x, y, bw, bh);
        let p = self.p;
        // Made of the look's own color, with a line like the quiet buttons'.
        self.g.shadow(b, 9.0, 12.0, 3.0, if p.light { 0.12 } else { 0.3 } * shown);
        self.g.fill(b, 9.0, self.tint.alpha(1.0).fade(shown));
        if p.glass {
            self.g.fill(b, 9.0, p.chip.fade(shown));
            crate::glass::bead(self, b, 9.0, shown);
        } else {
            self.g.edge(b, 9.0, 1.0, p.accent.fade(0.32 * shown));
        }
        self.g.text(&text, rect(x + 10.0, y + 6.0, w + 2.0, h), &f, p.text.fade(shown));
    }

    // ---------------------------------------------------------------- scrolling

    pub fn scroll_id(parts: impl Hash, sideways: bool) -> Id {
        id(parts) & !1 | u64::from(sideways)
    }

    /// How far down `content` is scrolled in `view`; call it before drawing what's inside.
    pub fn scroll(&mut self, id: Id, view: Rect, content: f32) -> f32 {
        let long = if id & 1 == 1 { view.w } else { view.h };
        let r = self.clips.last().unwrap().meet(&view);
        if !self.off {
            self.hits.push((id, r, Hit::Scroll));
        }
        let (dt, frame) = (self.dt, self.frame);
        let s = self.scrolls.entry(id).or_default();
        s.max = (content - long).max(0.0);
        s.to = s.to.clamp(0.0, s.max);
        s.used = frame;
        s.at += (s.to - s.at) * (1.0 - (-dt * if s.rate > 0.0 { s.rate } else { 16.0 }).exp());
        if (s.to - s.at).abs() < 0.25 {
            s.at = s.to;
        } else {
            self.busy = true;
        }
        s.at = s.at.clamp(0.0, s.max);
        let scale = self.g.scale;
        (self.scrolls[&id].at * scale).round() / scale
    }

    /// Whether nothing was ever moved under this name.
    pub fn is_new(&self, id: Id) -> bool {
        !self.moves.contains_key(&id)
    }

    /// Like `scroll_to`, closing in at its own rate (per second).
    pub fn glide_to(&mut self, id: Id, to: f32, rate: f32) {
        let s = self.scrolls.entry(id).or_default();
        (s.to, s.rate) = (to.clamp(0.0, s.max), rate);
        self.busy = true;
    }

    /// Lets a row that goes on sideways be dragged; call it after `scroll`. Let go of while it moves, it carries on at the
    /// speed it had and comes to rest on a whole tile (`step` wide). `not`: buttons over it. Returns whether it's held.
    pub fn drag(&mut self, row: Id, view: Rect, step: f32, not: &[Id]) -> bool {
        let Some(s) = self.scrolls.get(&row).copied() else { return false };
        let (x, y) = self.down_at;
        if std::mem::take(&mut self.pressed) {
            if self.is_down && s.max > 1.0 && self.inside(&view) && view.has(x, y) && self.clips.last().unwrap().has(x, y) && self.active.is_none_or(|a| !not.contains(&a)) {
                self.drag = Some(Drag { row, from: s.at, on: false, trail: vec![(self.now, x)] });
                if (s.to - s.at).abs() > 24.0 {
                    // Caught while it was moving: that stops it, and isn't a click on what was passing by.
                    self.scrolls.get_mut(&row).unwrap().to = s.at;
                    self.active = None;
                }
            } else {
                self.pressed = true; // it may be for another one
            }
        }
        let (mouse, now) = (self.mouse, self.now);
        let Some(d) = self.drag.as_mut().filter(|d| d.row == row) else { return false };
        if !self.is_down {
            if d.on {
                let (a, b) = (d.trail[0], d.trail[d.trail.len() - 1]);
                let speed = if b.0 - a.0 > 0.012 { (((a.1 - b.1) as f64 / (b.0 - a.0)) as f32).clamp(-5200.0, 5200.0) } else { 0.0 };
                if speed.abs() >= 90.0 {
                    let land = s.at + speed / 3.4;
                    let land = if step > 1.0 { if speed > 0.0 { (land / step).ceil() * step } else { (land / step).floor() * step } } else { land };
                    self.glide_to(row, land, (speed.abs() / (land - s.at).abs().max(1.0)).clamp(2.2, 9.0));
                }
            }
            self.drag = None;
            return false;
        }
        let across = (mouse.0 - x).abs();
        if !d.on && across >= 7.0 && across >= (mouse.1 - y).abs() {
            d.on = true;
            self.active = None; // letting go won't click what was pressed
        }
        if d.on {
            if d.trail.last().is_none_or(|t| t.1 != mouse.0 || now - t.0 > 0.03) {
                d.trail.push((now, mouse.0));
            }
            d.trail.retain(|t| now - t.0 <= 0.11);
            let at = (d.from - (mouse.0 - x)).clamp(0.0, s.max);
            let s = self.scrolls.get_mut(&row).unwrap();
            self.busy |= s.at != at;
            (s.at, s.to) = (at, at);
            self.cursor = Cursor::Hand;
            self.later(0.03); // (held still, its speed is gone)
        }
        self.drag.as_ref().is_some_and(|d| d.on)
    }

    pub fn scroll_to(&mut self, id: Id, to: f32, at_once: bool) {
        let s = self.scrolls.entry(id).or_default();
        s.to = to.max(0.0);
        if at_once {
            s.at = s.to;
            s.max = s.max.max(s.to);
        }
        self.busy = true;
    }

    /// What scrolls in `view` fades out where there's more of it; call it after `scroll`, and `unfade` once it's drawn.
    pub fn fade(&mut self, id: Id, view: Rect) {
        self.fade_by(id, view, 34.0);
    }

    pub fn fade_by(&mut self, id: Id, view: Rect, long: f32) {
        self.fade_ends(id, view, (long, long));
    }

    /// The same, as long at the top as the first says and at the bottom as the second.
    pub fn fade_ends(&mut self, id: Id, view: Rect, (top, bottom): (f32, f32)) {
        let s = self.scrolls.get(&id).copied().unwrap_or_default();
        let far = |long: f32, d: f32| long.min(view.h * 0.2) * (d / 40.0).clamp(0.0, 1.0);
        let (above, below) = (far(top, s.at), far(bottom, s.max - s.at));
        let on = above > 0.5 || below > 0.5;
        if on {
            self.g.push_fade(view, false, above, below);
        }
        self.fades.push(on);
    }

    pub fn unfade(&mut self) {
        if self.fades.pop() == Some(true) {
            self.g.pop_layer();
        }
    }

    pub fn scrollbar(&mut self, id: Id, view: Rect) {
        let Some(s) = self.scrolls.get(&id).copied().filter(|s| s.max > 1.0) else { return };
        let track = rect(view.right() - 10.0, view.y + 12.0, 10.0, view.h - 24.0);
        let long = (view.h / (view.h + s.max) * track.h).max(36.0);
        let y = track.y + (track.h - long) * (s.at / s.max);
        let bar = self::id((id, "bar"));
        let got = self.hit(bar, track);
        let wide = self.glide(bar, if got.hover || got.down { 1.0 } else { 0.0 }, 160.0);
        let shown = self.glide(bar ^ 1, if self.inside(&view) || got.down { 1.0 } else { 0.35 }, 260.0);
        if got.down {
            let part = ((self.mouse.1 - track.y - long / 2.0) / (track.h - long).max(1.0)).clamp(0.0, 1.0);
            let s = self.scrolls.get_mut(&id).unwrap();
            s.to = part * s.max;
            self.busy = true;
        }
        let w = 2.0 + 4.0 * wide;
        let c = self.p.scroll;
        self.g.fill(rect(track.right() - 5.5 - w / 2.0, y, w, long), w / 2.0, c.alpha(c.a * (1.0 + wide)).fade(shown));
    }

    // ---------------------------------------------------------------- controls

    fn give(&mut self, i: Id, got: &Got, r: Rect) -> bool {
        // Whatever is pressed gives in by a few pixels.
        let d = self.glide(i ^ 0x77, if got.down && got.hover { 1.0 } else { 0.0 }, if got.down { 90.0 } else { 320.0 });
        if d <= 0.001 {
            return false;
        }
        let s = 1.0 - (5.0 / r.w.max(r.h).max(1.0)).clamp(0.006, 0.1) * d;
        let (x, y) = r.mid();
        self.g.push_move(scaled(s, x, y));
        true
    }

    /// An icon that turns into the next one when it changes: the old one shrinks away while the new one grows out of it.
    /// Speakers and check marks do it in their own way.
    pub fn morph(&mut self, i: Id, icon: &Icon, r: Rect, size: f32, c: Color) {
        self.morph_of(i, icon, r, (size, 1.0), c);
    }

    /// The same with lines that are thicker, or thinner.
    pub fn morph_of(&mut self, i: Id, icon: &Icon, r: Rect, (size, thick): (f32, f32), c: Color) {
        if [icons::VOLUME, icons::VOLUME_LOW, icons::MUTED].contains(icon) {
            return crate::marks::speaker(self, i, r, size, if *icon == icons::MUTED { 0 } else if *icon == icons::VOLUME_LOW { 1 } else { 2 }, c);
        }
        const LONG: f64 = 0.34;
        let (now, frame) = (self.now, self.frame);
        let s = self.icons.entry(i).or_insert((*icon, *icon, now - 10.0, frame));
        if frame - s.3 > 4 {
            *s = (*icon, *icon, now - 10.0, frame); // it was out of sight
        }
        s.3 = frame;
        if s.1 != *icon {
            *s = (s.1, *icon, now, frame);
        }
        let (old, t) = (s.0, ((now - s.2) / LONG) as f32);
        if t >= 1.0 {
            return self.glyph(icon, r, size, c, thick);
        }
        self.busy = true;
        // An outline that fills up stays where it is.
        let same = !old.stroke.is_empty() && old.stroke == icon.fill || !old.fill.is_empty() && old.fill == icon.stroke;
        let (x, y) = r.mid();
        let gone = ease_out(t / 0.6);
        if gone < 1.0 {
            self.g.push_move(scaled(if same { 1.0 } else { 1.0 - 0.5 * gone }, x, y));
            self.g.push_move(turned(if same { 0.0 } else { 40.0 * gone }, x, y));
            self.glyph(&old, r, size, c.fade(1.0 - gone), thick);
            self.g.pop_move();
            self.g.pop_move();
        }
        if *icon == icons::CHECK {
            return crate::marks::check(&mut self.g, r, size, (t - 0.15) / 0.85, c);
        }
        let come = ((t - 0.2) / 0.8).clamp(0.0, 1.0);
        let (u, over) = (1.0 - come, 1.7);
        let back = 1.0 - u * u * ((over + 1.0) * u - over); // a little too far, and back
        self.g.push_move(scaled(if same { 1.0 } else { 0.5 + 0.5 * back }, x, y));
        self.g.push_move(turned(if same { 0.0 } else { -40.0 * (1.0 - ease_out(come)) }, x, y));
        self.glyph(icon, r, size, c.fade(ease_out(come)), thick);
        self.g.pop_move();
        self.g.pop_move();
    }

    fn glyph(&mut self, icon: &Icon, r: Rect, size: f32, c: Color, thick: f32) {
        if thick == 1.0 { self.g.icon(icon, r, size, c) } else { crate::icon_sets::yields(self, icon, r, size, c, 0.0, thick) }
    }

    /// How far the pointer is on something drawn before, for what goes on top of it.
    pub fn lit(&self, i: Id) -> f32 {
        self.moves.get(&i).map_or(0.0, |m| m.0.at(self.now))
    }

    /// An icon to click; `on` lights it up in the accent color.
    pub fn icon_button(&mut self, i: Id, icon: &Icon, r: Rect, size: f32, tip: &str, on: bool) -> bool {
        self.icon_button_in(i, icon, r, size, tip, if on { self.p.accent } else { self.p.subtle }, r.h / 2.0)
    }

    pub fn icon_button_in(&mut self, i: Id, icon: &Icon, r: Rect, size: f32, tip: &str, color: Color, radius: f32) -> bool {
        self.button_with(i, r, tip, radius, |ui, h| {
            let c = if color == ui.p.subtle { color.mix(ui.p.text, h) } else { color };
            ui.morph(i ^ 0x1C0, icon, r, size, c);
        })
    }

    /// A button with anything on it that moves along when it's pressed. `draw` gets how far the pointer is on it.
    pub fn button_with(&mut self, i: Id, r: Rect, tip: &str, radius: f32, draw: impl FnOnce(&mut Ui, f32)) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, if got.hover { 110.0 } else { 220.0 });
        let p = self.p;
        let moved = self.give(i, &got, r);
        if self.groups.last().is_some_and(|g| g.buttons) { self.light(i, r, radius, got.hover) } else { self.g.fill(r, radius, p.hover.fade(h)) }
        draw(self, h);
        if moved {
            self.g.pop_move();
        }
        if got.hover && !tip.is_empty() {
            self.tip(i, r, tip);
        }
        got.clicked
    }

    /// What quiet buttons are made of: glass with a little frost on it, lit from above, or in Halftone a clean plate with
    /// a thin line in the cover's color, which fills up under the pointer. `h` is how far the pointer is on it, `v` how
    /// much of it is there. Returns the color for what's on it.
    pub fn quiet(&mut self, r: Rect, radius: f32, h: f32, v: f32) -> Color {
        let p = self.p;
        if p.glass {
            let white = Color::rgb(1.0, 1.0, 1.0);
            let (top, low) = if p.light { (0.78, 0.5) } else { (0.23, 0.11) };
            self.g.fill_fade(r, radius, (0.0, r.y), (0.0, r.bottom()), &[(0.0, white.alpha(top * v)), (1.0, white.alpha(low * v))]);
            self.g.fill(r, radius, p.hover.fade(0.8 * h * v));
            if self.glass.set.is_some() {
                crate::glass::bead(self, r, radius, v);
                return p.text.fade(v);
            }
            let edge = if p.light { [(0.0, 0.95), (0.4, 0.6), (1.0, 0.45)] } else { [(0.0, 0.42), (0.4, 0.16), (1.0, 0.1)] };
            self.g.edge_fade(r, radius, &edge.map(|(at, a)| (at, white.alpha(a * v))));
            return p.text.fade(v);
        }
        self.g.fill(r, radius, p.main.mix(p.accent.alpha(1.0), 0.035).fade(v));
        self.g.fill(r, radius, p.accent.fade(h * v));
        self.g.edge(r, radius, 1.0, p.accent.fade(0.3 * (1.0 - h) * v));
        p.accent.mix(p.on_accent, h).fade(v)
    }

    /// Next to a setting's name: it takes more of the PC. `y` is the line's middle.
    pub fn heavy(&mut self, x: f32, y: f32, o: f32) {
        let (f, words) = (Font::new(11.0, 700), t("Heavy"));
        let r = rect(x, y - 9.0, self.g.measure(words, &f, 0.0).0 + 15.0, 18.0);
        let c = self.p.warn;
        self.g.fill(r, 6.0, c.alpha(0.15 * o));
        self.g.text_mid(words, rect(r.x + 7.5, r.y, r.w, r.h), &f, c.fade(o));
        if self.inside(&r) {
            self.tip(id("heavy"), r, t("Needs more of your processor and graphics card"));
        }
    }

    /// A few words about something, on a small plate of what quiet buttons are made of. Returns how wide it is.
    pub fn badge(&mut self, text: &str, icon: Option<&Icon>, x: f32, y: f32, o: f32) -> f32 {
        let f = Font::new(12.5, 600);
        let lead = if icon.is_some() { 20.0 } else { 0.0 };
        let r = rect(x, y, self.g.measure(text, &f, 0.0).0 + 23.0 + lead, 27.0);
        self.quiet(r, 10.0, 0.0, o);
        let p = self.p;
        if let Some(i) = icon {
            self.g.icon(i, rect(x + 11.0, y, 14.0, r.h), 11.0, p.accent.fade(o));
        }
        self.g.text_mid(text, rect(x + 11.0 + lead, y, r.w, r.h), &f, p.text.fade(o));
        r.w
    }

    /// A quiet button with an icon.
    pub fn glass_button(&mut self, i: Id, icon: &Icon, r: Rect, tip: &str, on: bool) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let p = self.p;
        let moved = self.give(i, &got, r);
        let ink = self.quiet(r, 12.0, h, 1.0);
        self.morph(i ^ 0x1C0, icon, r, 16.0, if on && p.glass { p.accent } else { ink });
        if moved {
            self.g.pop_move();
        }
        if got.hover && !tip.is_empty() {
            self.tip(i, r, tip);
        }
        got.clicked
    }

    /// An arrow that floats over a row of tiles, `v` of the way there.
    pub fn arrow(&mut self, i: Id, icon: &Icon, r: Rect, v: f32) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let p = self.p;
        let moved = self.give(i, &got, r);
        self.g.shadow(r, 12.0, 14.0, 4.0, if p.light { 0.16 } else { 0.42 } * v);
        self.g.fill(r, 12.0, self.tint.alpha(0.94).fade(v));
        if p.glass {
            self.g.fill(r, 12.0, p.chip.mix(p.hover, h).fade(v));
            let e: Vec<_> = p.edge().into_iter().map(|(at, c)| (at, c.fade(v))).collect();
            self.g.edge_fade(r, 12.0, &e);
            self.g.icon(icon, r, 14.0, p.text.fade(v));
        } else {
            self.g.fill(r, 12.0, p.accent.fade(h * v));
            self.g.edge(r, 12.0, 1.0, p.accent.fade(0.3 * (1.0 - h) * v));
            self.g.icon(icon, r, 14.0, p.accent.mix(p.on_accent, h).fade(v));
        }
        if moved {
            self.g.pop_move();
        }
        got.clicked
    }

    pub fn pane_edge(&mut self, r: Rect, radius: f32) {
        if self.p.glass && self.glass.set.is_some() {
            return crate::glass::bead(self, r, radius, 1.0);
        }
        let e = self.p.edge();
        if !e.is_empty() {
            self.g.edge_fade(r, radius, &e);
        }
    }

    /// Something with an edge: the color is inside of it.
    pub fn plate(&mut self, r: Rect, radius: f32, c: Color) {
        self.g.fill(r.inset(1.0), radius - 1.0, c);
        self.pane_edge(r, radius);
    }

    pub fn pill_width(&mut self, text: &str, icon: bool) -> f32 {
        self.g.measure(text, &Font::new(13.0, 600), 0.0).0 + 34.0 + if icon { 22.0 } else { 0.0 }
    }

    /// A button with words: filled with the accent color, or quiet.
    pub fn pill(&mut self, i: Id, text: &str, icon: Option<&Icon>, r: Rect, strong: bool) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let p = self.p;
        let moved = self.give(i, &got, r);
        let ink = if strong {
            self.g.fill(r, 12.0, p.accent.mix(p.accent_hover, h));
            p.on_accent
        } else {
            self.quiet(r, 12.0, h, 1.0)
        };
        let f = Font::new(if r.h >= 38.0 { 14.0 } else { 13.0 }, 600);
        let w = self.g.measure(text, &f, 0.0).0;
        let iw = if icon.is_some() { 24.0 } else { 0.0 };
        let x = r.x + (r.w - w - iw).max(0.0) / 2.0;
        if let Some(ic) = icon {
            self.g.icon(ic, rect(x, r.y + 0.5, 15.0, r.h), 12.5, ink);
        }
        self.g.text_mid(text, rect(x + iw, r.y, r.right() - x - iw, r.h), &f, ink);
        if moved {
            self.g.pop_move();
        }
        got.clicked
    }

    pub fn small_width(&mut self, text: &str, icon: bool) -> f32 {
        self.g.measure(text, &Font::new(13.0, 600), 0.0).0 + 30.0 + if icon { 23.0 } else { 0.0 }
    }

    /// A button in a setting. `arrow`: it opens a list.
    pub fn small(&mut self, i: Id, text: &str, icon: Option<&Icon>, r: Rect, strong: bool, arrow: bool) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let p = self.p;
        let moved = self.give(i, &got, r);
        let ink = if strong { p.on_accent } else { p.text };
        if strong {
            self.g.fill(r, 12.0, p.accent.mix(p.accent_hover, h));
        } else {
            self.g.fill(r, 12.0, p.raised);
            self.g.fill(r, 12.0, p.hover.fade(h));
        }
        let mut x = r.x + 15.0;
        if let Some(ic) = icon {
            self.g.icon(ic, rect(x - 1.0, r.y, 14.0, r.h), 12.5, ink);
            x += 23.0;
        }
        self.g.text_mid(text, rect(x, r.y, r.right() - x - if arrow { 30.0 } else { 6.0 }, r.h), &Font::new(13.0, 600), ink);
        if arrow {
            self.g.icon(&icons::DOWN, rect(r.right() - 27.0, r.y + 1.0, 12.0, r.h), 10.0, ink);
        }
        if moved {
            self.g.pop_move();
        }
        got.clicked
    }

    /// For something that can't be undone: the first click (`ask`) turns the button red and asks, the second one does it.
    /// It changes its mind when the pointer leaves, or after a few seconds.
    pub fn ask(&mut self, i: Id) {
        self.asking = Some((i, self.now));
        self.busy = true;
    }

    pub fn asks(&self, i: Id) -> bool {
        self.asking.is_some_and(|a| a.0 == i)
    }

    /// How wide the button is: it grows for the question, and back.
    pub fn ask_width(&mut self, i: Id, sure: &str, plain: f32) -> f32 {
        let to = if self.asks(i) { self.g.measure(sure, &Font::new(13.0, 600), 0.0).0 + 32.0 } else { plain };
        self.glide(id((i, "wide")), to, 240.0)
    }

    /// The red button. Returns whether it was clicked again.
    pub fn asking(&mut self, i: Id, sure: &str, r: Rect, plain: Rect) -> bool {
        let all = rect(r.x.min(plain.x), r.y, r.right().max(plain.right()) - r.x.min(plain.x), r.h);
        let got = self.press(i, all);
        self.g.fill(r, 12.0, if got.hover { Color::hex(0xFFE23E46) } else { Color::hex(0xFFD42F37) });
        self.clip(r);
        self.g.text_mid(sure, r, &Font::new(13.0, 600).center(), Color::rgb(1.0, 1.0, 1.0));
        self.unclip();
        let since = self.now - self.asking.map_or(0.0, |a| a.1);
        if got.clicked || since > 4.0 || !all.has(self.mouse.0, self.mouse.1) {
            self.asking = None;
            self.busy = true;
        } else {
            self.later(4.02 - since);
        }
        got.clicked
    }

    /// A button in a setting that asks first. `r` is where it is while it doesn't; it grows to the left (`right`) or the right.
    pub fn small_sure(&mut self, i: Id, text: &str, sure: &str, icon: Option<&Icon>, r: Rect, right: bool) -> bool {
        let w = self.ask_width(i, sure, r.w);
        let b = if right { rect(r.right() - w, r.y, w, r.h) } else { rect(r.x, r.y, w, r.h) };
        if self.asks(i) {
            return self.asking(i, sure, b, r);
        }
        self.clip(b);
        let hit = self.small(i, text, icon, b, false, false);
        self.unclip();
        if hit {
            self.ask(i);
        }
        false
    }

    /// A quiet icon with words, lit under the pointer.
    pub fn icon_words(&mut self, i: Id, icon: &Icon, text: &str, r: Rect) -> bool {
        let got = self.press(i, r);
        let h = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let c = self.p.subtle.mix(self.p.text, h);
        self.g.icon(icon, rect(r.x + 14.0, r.y, 14.0, r.h), 12.5, c);
        self.g.text_mid(text, rect(r.x + 36.0, r.y, r.w - 36.0, r.h), &Font::new(13.0, 600), c);
        got.clicked
    }

    /// One of a few choices. Returns how wide it is.
    pub fn chip(&mut self, i: Id, text: &str, x: f32, y: f32, h: f32, on: bool) -> (f32, bool) {
        let f = Font::new(if h > 33.0 { 13.0 } else { 12.5 }, 600);
        let w = self.g.measure(text, &f, 0.0).0 + if h > 33.0 { 32.0 } else { 28.0 };
        let r = rect(x, y, w, h);
        let got = self.press(i, r);
        let v = self.glide(i, if got.hover { 1.0 } else { 0.0 }, 160.0);
        let lit = self.glide(i ^ 5, if on { 1.0 } else { 0.0 }, 240.0);
        let p = self.p;
        let moved = self.give(i, &got, r);
        if self.groups.last().is_some_and(|g| g.buttons) {
            if lit < 1.0 {
                self.quiet(r, 12.0, 0.0, 1.0 - lit);
            }
            self.light(i, r, 12.0, got.hover && !on);
            self.mark(i, r, 12.0, p.accent_hover, on);
        } else {
            if lit < 1.0 {
                self.quiet(r, 12.0, if p.glass { v } else { 0.0 }, 1.0 - lit);
            }
            self.g.fill(r, 12.0, p.accent.fade(lit));
            self.g.fill(r, 12.0, p.hover.fade(if p.glass { 0.0 } else { v * (1.0 - lit) }));
        }
        self.g.text_mid(text, rect(x, y, w, h), &f.center(), p.text.mix(p.on_accent, lit));
        if moved {
            self.g.pop_move();
        }
        (w, got.clicked)
    }

    pub fn toggle(&mut self, i: Id, x: f32, y: f32, on: bool) -> bool {
        let r = rect(x, y, 40.0, 24.0);
        let got = self.press(i, r.inset(-4.0));
        let t = self.glide(i, if on { 1.0 } else { 0.0 }, 240.0);
        let p = self.p;
        self.g.fill(r, 12.0, p.switch.mix(p.accent, t));
        let knob = if p.light { Color::rgb(1.0, 1.0, 1.0) } else { Color::rgb(1.0, 1.0, 1.0).mix(Color::hex(0xFF101016), t) };
        let wide = self.glide(i ^ 9, if got.down { 20.0 } else { 16.0 }, 160.0);
        self.g.fill(rect(x + 4.0 + (32.0 - wide) * t, y + 4.0, wide, 16.0), 8.0, knob);
        got.clicked
    }

    /// A thin slider. Returns where it was dragged to (0..1), and whether it was let go of.
    pub fn slider(&mut self, i: Id, r: Rect, value: f32) -> (Option<f32>, bool) {
        self.slider_of(i, r, value, 4.0)
    }

    /// The same, this thick.
    pub fn slider_of(&mut self, i: Id, r: Rect, value: f32, thick: f32) -> (Option<f32>, bool) {
        let wide = rect(r.x - 4.0, r.y, r.w + 8.0, r.h);
        let got = self.press(i, wide);
        let was = self.scrolls.get(&i).copied();
        let mut out = None;
        if got.down {
            let v = ((self.mouse.0 - r.x) / r.w).clamp(0.0, 1.0);
            out = Some(v);
            self.scrolls.insert(i, Scroll { at: v, ..Default::default() });
        } else if was.is_some() {
            self.scrolls.remove(&i);
            out = was.map(|s| s.at);
        }
        let h = self.glide(i, if got.hover || got.down { 1.0 } else { 0.0 }, 160.0);
        let v = out.unwrap_or(value).clamp(0.0, 1.0);
        let p = self.p;
        let (y, knob, thick) = (r.mid().1, 6.5f32.max(thick / 2.0 + 2.5), thick + h);
        self.g.fill(rect(r.x, y - thick / 2.0, r.w, thick), thick / 2.0, p.rail);
        self.g.fill(rect(r.x, y - thick / 2.0, (r.w * v).max(0.0), thick), thick / 2.0, p.accent);
        if h > 0.01 {
            self.g.circle(r.x + r.w * v, y, knob * h, p.knob);
        }
        (out, !got.down && was.is_some())
    }

    /// Typing straight on what's behind it.
    pub fn input_bare(&mut self, i: Id, r: Rect, e: &mut Edit, hint: &str, size: f32) -> (bool, bool) {
        self.bare = true;
        let out = self.input(i, r, e, hint, size, None);
        self.bare = false;
        out
    }

    /// A box among quiet buttons, and made of the same.
    pub fn input_quiet(&mut self, i: Id, r: Rect, e: &mut Edit, hint: &str, size: f32, icon: Option<&Icon>) -> (bool, bool) {
        self.plated = true;
        let out = self.input(i, r, e, hint, size, icon);
        self.plated = false;
        out
    }

    /// A box for a link: its icon turns into a check mark if it's one that works, and into a cross if it isn't.
    pub fn input_link(&mut self, i: Id, r: Rect, e: &mut Edit, hint: &str, size: f32, good: Option<bool>) -> (bool, bool) {
        const NONE: Icon = Icon { stroke: "", fill: "", mirror: false, weight: 2.0 };
        let out = self.input(i, r, e, hint, size, Some(&NONE));
        let yes = self.glide(id((i, "yes")), if good == Some(true) { 1.0 } else { 0.0 }, if good == Some(true) { 420.0 } else { 160.0 });
        let no = self.glide(id((i, "no")), if good == Some(false) { 1.0 } else { 0.0 }, if good == Some(false) { 380.0 } else { 160.0 });
        let b = rect(r.x + 8.0, r.y, size * 2.0, r.h);
        let (lime, red) = if self.p.light { (Color::hex(0xFF4C9A0A), Color::hex(0xFFD92C3C)) } else { (Color::hex(0xFFB4F03C), Color::hex(0xFFFF4D5E)) };
        // The link folds up on itself, and the mark is written out of what's left of it.
        let left = 1.0 - (yes.max(no) * 1.8).min(1.0);
        if left > 0.01 {
            let (x, y) = b.mid();
            self.g.push_move(turned(70.0 * (1.0 - left), x, y));
            self.g.push_move(scaled(0.35 + 0.65 * left, x, y));
            self.g.icon(&crate::icons::LINK, b, size, self.p.subtle.fade(left));
            self.g.pop_move();
            self.g.pop_move();
        }
        crate::marks::check(&mut self.g, b, size, (yes - 0.25) / 0.75, lime);
        crate::marks::cross(&mut self.g, b, size, (no - 0.25) / 0.75, red);
        out
    }

    /// A box to type in. Returns whether the words changed, and whether Enter was pressed.
    pub fn input(&mut self, i: Id, r: Rect, e: &mut Edit, hint: &str, size: f32, icon: Option<&Icon>) -> (bool, bool) {
        let got = self.hit(i, r);
        if got.hover {
            self.cursor = Cursor::Text;
        }
        let f = Font::new(size, 500);
        let left = r.x + if self.bare { 2.0 } else if icon.is_some() { size * 2.0 + 10.0 } else { 14.0 };
        let f = if self.bare { Font::new(size, 600) } else { f };
        if got.down && self.is_down && self.focus != Some(i) {
            self.focus = Some(i);
            e.blink = self.now;
            let x = self.mouse.0 - left;
            let n = e.text.chars().count();
            e.at = (0..=n).min_by(|a, b| (self.g.caret(&e.text, &f, *a) - x).abs().total_cmp(&(self.g.caret(&e.text, &f, *b) - x).abs())).unwrap_or(n);
            e.all = false;
        }
        if got.double {
            e.select_all();
        }
        let on = self.focus == Some(i);
        let (mut changed, mut entered) = (false, false);
        if on {
            let n = e.text.chars().count();
            e.at = e.at.min(n);
            for k in std::mem::take(&mut self.keys) {
                e.blink = self.now;
                let mut chars: Vec<char> = e.text.chars().collect();
                let mut typed = |e: &mut Edit, s: &str| {
                    if std::mem::take(&mut e.all) {
                        chars.clear();
                        e.at = 0;
                    }
                    let new: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
                    let n = new.len();
                    chars.splice(e.at..e.at, new);
                    e.at += n;
                    e.text = chars.iter().collect();
                    true
                };
                match k.key {
                    Key::Char('a') if k.ctrl => e.select_all(),
                    Key::Char('c' | 'x') if k.ctrl => {
                        if e.all {
                            self.clipboard = Some(e.text.clone());
                            if k.key == Key::Char('x') {
                                changed = typed(e, "");
                            }
                        }
                    }
                    Key::Char('v') if k.ctrl => self.wants_paste = true,
                    Key::Char(c) if !k.ctrl || k.alt => changed |= typed(e, &c.to_string()),
                    Key::Backspace | Key::Delete if e.all => changed = typed(e, ""),
                    Key::Backspace if k.ctrl => {
                        while e.at > 0 && chars[e.at - 1] == ' ' {
                            e.at -= 1;
                            chars.remove(e.at);
                        }
                        while e.at > 0 && chars[e.at - 1] != ' ' {
                            e.at -= 1;
                            chars.remove(e.at);
                        }
                        e.text = chars.iter().collect();
                        changed = true;
                    }
                    Key::Backspace if e.at > 0 => {
                        e.at -= 1;
                        chars.remove(e.at);
                        e.text = chars.iter().collect();
                        changed = true;
                    }
                    Key::Delete if e.at < chars.len() => {
                        chars.remove(e.at);
                        e.text = chars.iter().collect();
                        changed = true;
                    }
                    Key::Left => (e.at, e.all) = (if e.all { 0 } else { e.at.saturating_sub(1) }, false),
                    Key::Right => (e.at, e.all) = (if e.all { chars.len() } else { (e.at + 1).min(chars.len()) }, false),
                    Key::Home => (e.at, e.all) = (0, false),
                    Key::End => (e.at, e.all) = (chars.len(), false),
                    Key::Enter => entered = true,
                    _ => self.keys.push(k),
                }
            }
        }
        let p = self.p;
        let lit = self.glide(i, if on { 1.0 } else if got.hover { 0.5 } else { 0.0 }, 180.0);
        if self.plated {
            self.quiet(r, 12.0, 0.0, 1.0);
            self.g.fill(r, 12.0, p.hover.fade(lit * 0.4));
            self.g.edge(r, 12.0, 1.0, p.accent.fade(0.7 * if on { lit } else { 0.0 }));
        } else if !self.bare {
            let r = r.inset(1.0);
            self.g.fill(r, 11.0, p.chip);
            self.g.fill(r, 12.0, p.hover.fade(lit * 0.4));
            if on {
                self.g.edge(r, 12.0, 1.0, p.accent.alpha(0.5 * lit));
            }
        }
        if let Some(ic) = icon {
            self.g.icon(ic, rect(r.x + 8.0, r.y, size * 2.0, r.h), size, p.subtle);
        }
        let room = rect(left, r.y, r.right() - left - 12.0, r.h);
        if e.text.is_empty() {
            self.g.text_mid(hint, room, &f, if self.plated { p.subtle } else { p.faint });
        }
        // Long words move so the caret stays in sight.
        let caret = self.g.caret(&e.text, &f, e.at);
        let off = (caret - room.w + 4.0).max(0.0);
        self.clip(rect(room.x - 1.0, r.y, room.w + 4.0, r.h));
        let (w, h) = self.g.measure(&e.text, &f, 0.0);
        if on && e.all {
            self.g.fill(rect(left - off, r.mid().1 - h / 2.0, w, h), 4.0, p.accent.alpha(0.3));
        }
        if !e.text.is_empty() {
            self.g.text_mid(&e.text, rect(left - off, r.y, w + 10.0, r.h), &f, p.text);
        }
        if on {
            self.busy = true; // the caret blinks
            if ((self.now - e.blink) % 1.06) < 0.53 && !e.all {
                self.g.fill(rect(left + caret - off, r.mid().1 - size * 0.62, 1.6, size * 1.24), 0.8, p.accent);
            }
        }
        self.unclip();
        (changed, entered)
    }

    pub fn paste(&mut self, e: &mut Edit, s: &str) {
        if std::mem::take(&mut e.all) {
            e.text.clear();
            e.at = 0;
        }
        let mut chars: Vec<char> = e.text.chars().collect();
        let new: Vec<char> = s.trim().chars().filter(|c| !c.is_control()).collect();
        let n = new.len();
        let at = e.at.min(chars.len());
        chars.splice(at..at, new);
        e.at = at + n;
        e.text = chars.iter().collect();
    }

    /// A placeholder with a shine going over it, while something loads.
    pub fn ghost(&mut self, r: Rect, radius: f32) {
        let c = self.p.raised;
        self.g.fill(r, radius, c);
        let x = ((self.now * 0.75).fract() as f32 * 2.0 - 0.5) * self.w;
        let shine = self.p.hover.fade(0.8);
        if x + 220.0 > r.x && x - 220.0 < r.right() {
            self.g.fill_fade(r, radius, (x - 200.0, 0.0), (x + 200.0, 0.0), &[(0.0, shine.alpha(0.0)), (0.5, shine), (1.0, shine.alpha(0.0))]);
        }
        self.busy = true;
    }

    pub fn spinner(&mut self, x: f32, y: f32, r: f32, c: Color) {
        self.busy = true;
        let turn = (self.now * 400.0 % 360.0) as f32;
        self.g.arc(x, y, r, turn, 250.0, (r * 0.28).max(1.6), c);
    }

    /// A pane things float on: frosted glass, or solid.
    pub fn pane(&mut self, r: Rect, radius: f32, tint: Color, shown: f32) {
        self.g.shadow(r, radius, 34.0, 10.0, 0.4 * shown);
        if self.p.glass {
            self.g.frost(r, radius, shown);
        }
        // (As dark as the other panes, and as milky.)
        let set = self.glass.set.filter(|_| self.p.glass);
        self.g.fill(r, radius, tint.fade(shown * set.map_or(1.0, |s| 0.55 + 0.9 * s.dark)));
        if let Some(s) = set {
            self.g.fill(r, radius, Color::rgb(1.0, 1.0, 1.0).alpha((s.frost - 0.35) * 0.14).fade(shown));
        }
        self.pane_edge(r, radius);
    }

    /// A rounded tile with an E cut out of it.
    pub fn explicit_mark(&mut self, x: f32, y: f32) {
        const E: Icon = Icon {
            stroke: "",
            fill: "M2.9,0 H9.6 A2.9,2.9 0 0 1 12.5,2.9 V9.6 A2.9,2.9 0 0 1 9.6,12.5 H2.9 A2.9,2.9 0 0 1 0,9.6 V2.9 A2.9,2.9 0 0 1 2.9,0 Z M4.1,3 H8.5 V4.45 H5.7 V5.55 H8.15 V6.95 H5.7 V8.05 H8.5 V9.5 H4.1 Z",
            mirror: false,
            weight: 1.0,
        };
        // (Icons are in a box of 24; this one is drawn at its own size.)
        let c = self.p.inactive;
        self.g.icon(&E, rect(x, y, 24.0, 24.0), 19.2, c);
    }

    /// The same with "AI" in it. Under the pointer it says who says so.
    pub fn ai_mark(&mut self, x: f32, y: f32, says: crate::ai::Says) {
        const AI: Icon = Icon {
            stroke: "",
            fill: "M2.9,0 H15.1 A2.9,2.9 0 0 1 18,2.9 V9.6 A2.9,2.9 0 0 1 15.1,12.5 H2.9 A2.9,2.9 0 0 1 0,9.6 V2.9 A2.9,2.9 0 0 1 2.9,0 Z M3,9.5 L5.7,3 H7.5 L10.2,9.5 H8.55 L8.05,8.2 H5.15 L4.65,9.5 Z M5.65,6.9 H7.55 L6.6,4.45 Z M11.7,3 H13.3 V9.5 H11.7 Z",
            mirror: false,
            weight: 1.0,
        };
        let c = self.p.inactive;
        self.g.icon(&AI, rect(x, y, 24.0, 24.0), 19.2, c);
        let b = rect(x - 2.0, y - 3.0, 22.0, 18.5);
        if self.inside(&b) {
            self.tip(id(("ai mark", x.to_bits(), y.to_bits())), b, says.why());
        }
    }

    /// Next to a song that plays from a lossless file. Under the pointer it says what's in it, and whether something changes it.
    /// Light goes across it when such a song begins (`song`: which one), and when it's pointed at.
    pub fn lossless_mark(&mut self, x: f32, y: f32, song: &str, what: &str, changed: bool) {
        let b = rect(x, y - 2.5, LOSSLESS, LOSSLESS);
        let c = self.p.accent;
        self.g.icon(&icons::LOSSLESS, b, LOSSLESS * 0.8, c);
        let (light, over) = (id("lossless light"), self.inside(&b.inset(-3.0)));
        let which = (id(song) % 9973) as f32;
        let new = self.glide(id("lossless song"), which, 1.0) != which;
        let came = self.glide(id("lossless over"), if over { 1.0 } else { 0.0 }, 1.0) < 1.0 && over;
        if new || came {
            self.launch(light, 1.0, 0.0, 900.0);
        }
        let v = self.glide(light, 0.0, 900.0);
        if v > 0.002 {
            let band = rect(b.x - 12.0 + (b.w + 14.0) * (1.0 - v), b.y, 12.0, b.h);
            self.g.push_fade(band, true, 6.0, 6.0);
            self.g.icon(&icons::LOSSLESS, b, LOSSLESS * 0.8, if self.p.light { c.mix(Color::rgb(1.0, 1.0, 1.0), 0.75) } else { Color::rgb(1.0, 1.0, 1.0) });
            self.g.pop_layer();
        }
        let around = b.inset(-3.0);
        if self.inside(&around) {
            let what = format!("{} · {what}", crate::lang::t("Lossless"));
            let tip = crate::lang::tf(if changed { "{0}. Your effects or equalizer change how it sounds" } else { "{0}. It plays exactly as it was recorded" }, &[&what]);
            self.tip(id(("lossless mark", x.to_bits())), around, &tip);
        }
    }

    /// Explicit, and made with AI: how much room their marks take behind a title, and the marks.
    pub fn marks(&self, s: &crate::model::Track) -> (f32, Option<crate::ai::Says>) {
        let ai = crate::ai::tag(s);
        (if s.is_explicit == Some(true) { 19.0 } else { 0.0 } + if ai.is_some() { 24.5 } else { 0.0 }, ai)
    }

    pub fn draw_marks(&mut self, s: &crate::model::Track, ai: Option<crate::ai::Says>, mut x: f32, y: f32) {
        if s.is_explicit == Some(true) {
            self.explicit_mark(x, y);
            x += 18.0;
        }
        if let Some(says) = ai {
            self.ai_mark(x, y, says);
        }
    }

    pub fn note(&mut self, r: Rect, radius: f32, size: f32) {
        // Only light and shadow of what's under it, so it fits any page's color.
        let ink = self.p.text;
        self.g.fill_fade(r, radius, (r.x, r.y), (r.right(), r.bottom()), &[(0.0, ink.alpha(0.13)), (1.0, ink.alpha(0.05))]);
        self.g.icon(&icons::TUNES, r, size * 1.12, ink.alpha(0.42));
    }
}
