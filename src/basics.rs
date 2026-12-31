// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What drawing is told in, whatever does it: colors, boxes, how words look, how things are moved, and the paths that
//! icons are made of.

use std::collections::HashMap;

#[cfg(windows)]
pub use windows_numerics::Matrix3x2;

/// Moves, turns and stretches: x' = x * m11 + y * m21 + m31, y' = x * m12 + y * m22 + m32.
#[cfg(not(windows))]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Matrix3x2 {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub m31: f32,
    pub m32: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// From 0xAARRGGBB.
    pub const fn hex(v: u32) -> Color {
        Color { a: (v >> 24) as f32 / 255.0, r: (v >> 16 & 255) as f32 / 255.0, g: (v >> 8 & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0 }
    }
    pub const fn rgb(r: f32, g: f32, b: f32) -> Color {
        Color { r, g, b, a: 1.0 }
    }
    pub fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn fade(self, by: f32) -> Color {
        Color { a: self.a * by, ..self }
    }
    pub fn mix(self, to: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, to.r), g: m(self.g, to.g), b: m(self.b, to.b), a: m(self.a, to.a) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    /// Smaller by this much on every side (larger if it's negative).
    pub fn inset(&self, d: f32) -> Rect {
        rect(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn meet(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn center(&self, w: f32, h: f32) -> Rect {
        rect(self.x + (self.w - w) / 2.0, self.y + (self.h - h) / 2.0, w, h)
    }
    pub fn shift(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
}

/// How words look.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Font {
    pub size: f32,
    pub weight: u16,
    /// The display face, for big words.
    pub display: bool,
    /// Wider letters, for headings.
    pub stretch: f32,
    pub wrap: bool,
    /// The most lines, when it wraps (0: as many as it takes).
    pub lines: u8,
    pub line: f32,
    /// 0 left, 1 in the middle, 2 right.
    pub align: u8,
    /// Windows' icon font (only there).
    pub icons: bool,
    /// What it's for: people can give each kind of text a font of its own.
    pub kind: Text,
}

/// The kinds of text there are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Text {
    /// Everything that's none of the others.
    #[default]
    All,
    Titles,
    Sidebar,
    Songs,
    Details,
    Player,
    Lyrics,
    Covers,
    Mini,
    /// Yield's own name: that stays as it is.
    Fixed,
}

/// How many of them can be changed.
pub const TEXTS: usize = 9;

/// The files of a font, one for each weight if it isn't all of them in one.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Family {
    pub id: String,
    /// Another one as soon as it has other files.
    pub key: u64,
    pub files: Vec<(std::path::PathBuf, u16, bool)>,
    /// How much larger its letters have to be to look as large as the others.
    pub fit: f32,
}

/// What one kind of text is written in.
#[derive(Clone, Debug)]
pub struct Worn {
    /// None is Yield's.
    pub font: Option<std::rc::Rc<Family>>,
    pub size: f32,
    pub weight: f32,
    /// Tells two of them apart; 0 is just how it comes.
    pub key: u64,
}

impl Default for Worn {
    fn default() -> Self {
        Worn { font: None, size: 1.0, weight: 1.0, key: 0 }
    }
}

/// The same for all kinds.
#[derive(Clone, Debug, Default)]
pub struct Dress {
    pub kinds: [Worn; TEXTS],
    pub key: u64,
}

impl Dress {
    /// What this is written in, unless that's just how it comes.
    pub fn of(&self, f: &Font) -> Option<&Worn> {
        let kind = if f.kind == Text::All && f.display { Text::Titles } else { f.kind };
        self.kinds.get(kind as usize).filter(|w| w.key != 0 && !f.icons)
    }

    /// How much wider the letters are drawn: only Yield's own are.
    pub fn wide(&self, f: &Font) -> f32 {
        if self.of(f).is_some_and(|w| w.font.is_some()) { 1.0 } else { f.stretch }
    }
}

/// How high a line of Yield's font is, and where its letters stand, for each point of its size: other fonts keep to that, so
/// everything stays in its place.
pub const LINE: f32 = 1.33;
pub const BASE: f32 = 1.079;

impl Font {
    pub const fn new(size: f32, weight: u16) -> Font {
        Font { size, weight, display: false, stretch: 1.0, wrap: false, lines: 0, line: 0.0, align: 0, icons: false, kind: Text::All }
    }
    pub const fn heading(size: f32) -> Font {
        Font { size, weight: 700, display: true, stretch: 1.16, wrap: false, lines: 0, line: 0.0, align: 0, icons: false, kind: Text::All }
    }
    pub const fn of(self, kind: Text) -> Font {
        Font { kind, ..self }
    }
    pub const fn center(self) -> Font {
        Font { align: 1, ..self }
    }
    pub const fn right(self) -> Font {
        Font { align: 2, ..self }
    }
    pub const fn wrap(self, lines: u8) -> Font {
        Font { wrap: true, lines, ..self }
    }
}

/// Which way a letter runs: right to left, left to right, or neither when it has no way of its own (a mark, a number).
pub fn way(c: char) -> Option<bool> {
    match c {
        '\u{202E}' | '\u{2067}' => Some(true),
        '\u{202D}' | '\u{2066}' => Some(false),
        _ if matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x1E900..=0x1E95F) => Some(true),
        _ if c.is_alphabetic() => Some(false),
        _ => None,
    }
}

/// Which way a word runs, from its first letter that has a way. A word with neither runs left to right.
pub fn runs_right(text: &str) -> bool {
    text.chars().find_map(way).unwrap_or(false)
}

/// Pixels on their way there (blue, green, red, alpha; alpha multiplied in).
#[derive(Default)]
pub struct Pixels {
    pub data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

pub const IDENTITY: Matrix3x2 = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 };

pub fn times(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        m11: a.m11 * b.m11 + a.m12 * b.m21,
        m12: a.m11 * b.m12 + a.m12 * b.m22,
        m21: a.m21 * b.m11 + a.m22 * b.m21,
        m22: a.m21 * b.m12 + a.m22 * b.m22,
        m31: a.m31 * b.m11 + a.m32 * b.m21 + b.m31,
        m32: a.m31 * b.m12 + a.m32 * b.m22 + b.m32,
    }
}

/// Grows or shrinks around a point.
pub fn scaled(s: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: x - s * x, m32: y - s * y }
}

/// Turned by some degrees around a point.
pub fn turned(deg: f32, x: f32, y: f32) -> Matrix3x2 {
    let (s, c) = deg.to_radians().sin_cos();
    Matrix3x2 { m11: c, m12: s, m21: -s, m22: c, m31: x - c * x + s * y, m32: y - s * x - c * y }
}

pub fn moved(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { m31: x, m32: y, ..IDENTITY }
}

/// Words that are too long for their place, while they're pointed at: they travel right to left until all of them have been
/// seen, come round again, and rest for a moment.
struct Ticker {
    since: f64,
    live: bool,
    off: f32,
    used: u64,
}

/// The words that travel, and the time as they know it.
#[derive(Default)]
pub struct Tickers {
    all: HashMap<u64, Ticker>,
    now: f64,
    dt: f32,
    frame: u64,
    /// Some are on the move, or will be after this many seconds.
    pub moving: bool,
    pub wake: Option<f64>,
}

impl Tickers {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// A new frame.
    pub fn tick(&mut self, now: f64, dt: f32, frame: u64) {
        (self.now, self.dt, self.frame, self.moving, self.wake) = (now, dt, frame, false, None);
        self.all.retain(|_, t| t.used + 1 >= frame);
    }

    /// How far these words have travelled, of the way `long` after which they're back where they were.
    pub fn travelled(&mut self, key: u64, live: bool, long: f32) -> f32 {
        const SPEED: f32 = 42.0; // points a second
        const SOFT: f32 = 0.5; // seconds to get going, and to stop
        const WAIT: f64 = 0.45;
        const REST: f64 = 1.2;
        if !live && !self.all.contains_key(&key) {
            return 0.0;
        }
        let (now, dt, frame) = (self.now, self.dt, self.frame);
        let t = self.all.entry(key).or_insert(Ticker { since: now, live: false, off: 0.0, used: frame });
        t.used = frame;
        if live != t.live {
            (t.live, t.since) = (live, now);
        }
        let at = now - t.since - WAIT;
        if !live || at <= 0.0 {
            // Back to the start, whichever way is shorter.
            let left = if t.off > long / 2.0 { t.off - long } else { t.off } * (-dt * 11.0).exp();
            if left.abs() < 0.4 {
                t.off = 0.0;
                if live {
                    self.wake = Some(self.wake.map_or(-at, |w| w.min(-at)));
                } else {
                    self.all.remove(&key);
                }
                return 0.0;
            }
            t.off = if left < 0.0 { long + left } else { left };
            self.moving = true;
            return t.off;
        }
        let whole = (long / SPEED + SOFT) as f64;
        let p = at % (whole + REST);
        if p >= whole {
            t.off = 0.0;
            let w = whole + REST - p;
            self.wake = Some(self.wake.map_or(w, |v| v.min(w)));
            return 0.0;
        }
        let (p, end) = (p as f32, whole as f32);
        let soft = |s: f32| SPEED * s * s / (2.0 * SOFT);
        t.off = if p < SOFT { soft(p) } else if p > end - SOFT { long - soft(end - p) } else { SPEED * (p - SOFT / 2.0) };
        self.moving = true;
        t.off
    }
}

/// What a path is drawn into.
pub trait Pen {
    fn begin(&mut self, at: (f32, f32));
    fn line(&mut self, to: (f32, f32));
    fn curve(&mut self, a: (f32, f32), b: (f32, f32), to: (f32, f32));
    fn arc(&mut self, radii: (f32, f32), turn: f32, large: bool, clockwise: bool, to: (f32, f32));
    fn end(&mut self, closed: bool);
}

/// Reads a path: M, L, H, V, C, Q, A and Z, with absolute places.
pub fn parse(path: &str, pen: &mut impl Pen) {
    let mut tokens: Vec<String> = Vec::new();
    for c in path.chars() {
        match c {
            'A'..='Z' => tokens.extend([c.to_string(), String::new()]),
            ' ' | ',' => tokens.push(String::new()),
            '-' if tokens.last().is_some_and(|t| !t.is_empty()) => tokens.push("-".into()),
            c => match tokens.last_mut() {
                Some(t) => t.push(c),
                None => tokens.push(c.into()),
            },
        }
    }
    tokens.retain(|t| !t.is_empty());
    let mut it = tokens.into_iter().peekable();
    let (mut at, mut start, mut open, mut command) = ((0f32, 0f32), (0f32, 0f32), false, 'M');
    while let Some(t) = it.peek() {
        if let Some(c) = t.chars().next().filter(|c| c.is_ascii_uppercase()) {
            command = c;
            it.next();
        }
        let mut n = || it.next().and_then(|t| t.parse::<f32>().ok()).unwrap_or(0.0);
        match command {
            'M' => {
                if open {
                    pen.end(false);
                }
                at = (n(), n());
                start = at;
                pen.begin(at);
                open = true;
                command = 'L';
                continue;
            }
            'L' => at = (n(), n()),
            'H' => at.0 = n(),
            'V' => at.1 = n(),
            'C' => {
                let (a, b) = ((n(), n()), (n(), n()));
                at = (n(), n());
                pen.curve(a, b, at);
                continue;
            }
            'Q' => {
                // (As the other kind of curve that's the same.)
                let (q, from) = ((n(), n()), at);
                at = (n(), n());
                let near = |p: (f32, f32)| (p.0 + (q.0 - p.0) * 2.0 / 3.0, p.1 + (q.1 - p.1) * 2.0 / 3.0);
                pen.curve(near(from), near(at), at);
                continue;
            }
            'A' => {
                let (rx, ry, turn, large, sweep) = (n(), n(), n(), n(), n());
                at = (n(), n());
                pen.arc((rx, ry), turn, large > 0.5, sweep > 0.5, at);
                continue;
            }
            'Z' => {
                if open {
                    pen.end(true);
                }
                (open, at) = (false, start);
                if it.peek().is_none_or(|t| !t.starts_with(|c: char| c.is_ascii_uppercase())) {
                    break;
                }
                continue;
            }
            _ => break,
        }
        pen.line(at);
    }
    if open {
        pen.end(false);
    }
}
