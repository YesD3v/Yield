// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Reads icons out of SVG files: paths and plain shapes, with their lines and colors, fitted into the 24 by 24 box Yield's
//! own icons are in. Words, pictures, masks and effects are left out, and a gradient becomes the color in its middle.

use crate::basics::{Color, IDENTITY, Matrix3x2, moved, times, turned};
use std::collections::HashMap;

/// A shape that was found: filled, or with a `pen` the line along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: String,
    pub pen: f32,
    pub round: bool,
    pub winding: bool,
    /// None takes the color it's drawn in.
    pub color: Option<Color>,
    pub solid: f32,
}

/// How big what's drawn is in the box of 24.
const INK: f32 = 19.0;
/// More than an icon has.
const MOST: usize = 60_000;

/// What's drawn in an SVG file. None if there's nothing Yield can draw.
pub fn read(text: &str) -> Option<Vec<Found>> {
    let root = tree(text)?;
    let svg = find(&root, &|n| n.name == "svg")?;
    let mut rules = vec![];
    styles(&root, &mut rules);
    let mut ids = HashMap::new();
    named(&root, &mut ids);
    let mut r = Reader { rules, ids, out: vec![], steps: 0 };
    r.walk(svg, &State::default(), 0);
    // A white page behind the icon isn't a part of it.
    if let (Some(first), Some(page)) = (r.out.first(), page(svg)) {
        let white = first.color.is_some_and(|c| c.r.min(c.g).min(c.b) > 0.94);
        let (a, b) = bounds(&r.out[..1]);
        if r.out.len() > 1 && white && first.pen == 0.0 && first.segs.len() <= 6 && (b.0 - a.0) >= page.0 * 0.99 && (b.1 - a.1) >= page.1 * 0.99 {
            r.out.remove(0);
        }
    }
    fit(&r.out)
}

fn tone(c: &Color) -> f32 {
    0.3 * c.r + 0.59 * c.g + 0.11 * c.b
}

/// Which parts are holes when it's all in one color: the ones that are a lot lighter or darker than what's at the bottom.
/// A white star on a black circle is a circle with a star cut out.
pub fn cuts(parts: &[Found]) -> Vec<bool> {
    let ground = parts.iter().find_map(|p| p.color.as_ref().map(tone));
    parts.iter().map(|p| matches!((ground, &p.color), (Some(g), Some(c)) if (tone(c) - g).abs() > 0.3)).collect()
}

/// Whether it's more than one color on nothing: in one color, it wouldn't be the same picture any more, or it has a color
/// that's worth keeping.
pub fn colorful(parts: &[Found]) -> bool {
    let all: Vec<Color> = parts.iter().filter_map(|p| p.color).collect();
    let (low, high) = all.iter().map(tone).fold((1.0f32, 0.0f32), |(l, h), t| (l.min(t), h.max(t)));
    high - low > 0.35 || all.iter().any(|c| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) > 0.12)
}

// ---------------------------------------------------------------- the file

#[derive(Default, Debug)]
struct Node {
    name: String,
    given: Vec<(String, String)>,
    kids: Vec<Node>,
    text: String,
}

impl Node {
    fn get(&self, name: &str) -> Option<&str> {
        self.given.iter().find(|g| g.0 == name).map(|g| g.1.as_str())
    }
    fn number(&self, name: &str) -> f32 {
        self.get(name).and_then(number).unwrap_or(0.0)
    }
}

/// The tags in each other. (Without what's in front of their names: "svg:path" is a path.)
fn tree(src: &str) -> Option<Node> {
    let plain = |s: &str| s.rsplit(':').next().unwrap_or(s).to_string();
    let mut open = vec![Node::default()];
    let mut rest = src;
    let mut count = 0;
    while let Some(at) = rest.find('<') {
        open.last_mut()?.text.push_str(&rest[..at]);
        rest = &rest[at..];
        let past = |end: &str| rest.find(end).map_or("", |e| &rest[e + end.len()..]);
        if rest.starts_with("<!--") {
            rest = past("-->");
        } else if let Some(words) = rest.strip_prefix("<![CDATA[") {
            open.last_mut()?.text.push_str(&words[..words.find("]]>").unwrap_or(words.len())]);
            rest = past("]]>");
        } else if rest.starts_with("<?") {
            rest = past("?>");
        } else if rest.starts_with("<!") {
            let (end, list) = (rest.find('>')?, rest.find('['));
            rest = if list.is_some_and(|l| l < end) { past("]>") } else { &rest[end + 1..] };
        } else if rest.starts_with("</") {
            rest = past(">");
            if open.len() > 1 {
                let done = open.pop()?;
                open.last_mut()?.kids.push(done);
            }
        } else {
            count += 1;
            if count > 4000 || open.len() > 60 {
                return None;
            }
            let end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
            let mut n = Node { name: plain(&rest[1..end]), ..Default::default() };
            rest = &rest[end..];
            let closed = loop {
                rest = rest.trim_start();
                if let Some(r) = rest.strip_prefix("/>") {
                    rest = r;
                    break true;
                }
                if let Some(r) = rest.strip_prefix('>') {
                    rest = r;
                    break false;
                }
                let Some(eq) = rest.find('=').filter(|e| rest.find('>').is_none_or(|g| *e < g)) else {
                    rest = &rest[rest.find('>')?..]; // (something without a value)
                    continue;
                };
                let name = plain(rest[..eq].trim());
                let value = rest[eq + 1..].trim_start();
                let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                let value = &value[1..];
                let close = value.find(quote)?;
                n.given.push((name, value[..close].to_string()));
                rest = &value[close + 1..];
            };
            if closed { open.last_mut()?.kids.push(n) } else { open.push(n) }
        }
    }
    while open.len() > 1 {
        let done = open.pop()?;
        open.last_mut()?.kids.push(done);
    }
    open.pop()
}

fn find<'a>(n: &'a Node, is: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    if is(n) { Some(n) } else { n.kids.iter().find_map(|k| find(k, is)) }
}

fn named<'a>(n: &'a Node, ids: &mut HashMap<&'a str, &'a Node>) {
    if let Some(i) = n.get("id") {
        ids.entry(i).or_insert(n);
    }
    n.kids.iter().for_each(|k| named(k, ids));
}

/// What a style sheet in the file says about ".a", "#b" and "path". Anything finer is left out.
fn styles(n: &Node, rules: &mut Vec<(String, Vec<(String, String)>)>) {
    if n.name == "style" {
        for rule in n.text.split('}') {
            if let Some((who, what)) = rule.split_once('{') {
                let what = declared(what);
                rules.extend(who.split(',').map(|w| (w.trim().to_string(), what.clone())));
            }
        }
    }
    n.kids.iter().for_each(|k| styles(k, rules));
}

fn declared(s: &str) -> Vec<(String, String)> {
    s.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().trim_end_matches("!important").trim().to_string())).collect()
}

/// How big the page is.
fn page(svg: &Node) -> Option<(f32, f32)> {
    let view: Vec<f32> = svg.get("viewBox").map(|v| v.split([' ', ',']).filter_map(number).collect()).unwrap_or_default();
    match view[..] {
        [_, _, w, h] => Some((w, h)),
        _ => Some((number(svg.get("width")?)?, number(svg.get("height")?)?)),
    }
}

/// The number something starts with: "2px" is 2.
fn number(s: &str) -> Option<f32> {
    let mut c = Scan(s.trim());
    c.number().filter(|_| !c.0.starts_with('%'))
}

// ---------------------------------------------------------------- how it's drawn

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    None,
    Same,
    Color(Color),
}

#[derive(Clone)]
struct State {
    m: Matrix3x2,
    fill: Ink,
    stroke: Ink,
    width: f32,
    round: bool,
    winding: bool,
    solid: f32,
    fill_solid: f32,
    stroke_solid: f32,
}

impl Default for State {
    fn default() -> Self {
        State { m: IDENTITY, fill: Ink::Color(Color::rgb(0.0, 0.0, 0.0)), stroke: Ink::None, width: 1.0, round: false, winding: true, solid: 1.0, fill_solid: 1.0, stroke_solid: 1.0 }
    }
}

#[derive(Clone, Copy, Debug)]
enum Seg {
    Move((f32, f32)),
    Line((f32, f32)),
    Curve((f32, f32), (f32, f32), (f32, f32)),
    Close,
}

struct Drawn {
    segs: Vec<Seg>,
    pen: f32,
    round: bool,
    winding: bool,
    color: Option<Color>,
    solid: f32,
}

struct Reader<'a> {
    rules: Vec<(String, Vec<(String, String)>)>,
    ids: HashMap<&'a str, &'a Node>,
    out: Vec<Drawn>,
    /// How many tags it has been through: copies of copies could go on forever.
    steps: usize,
}

impl<'a> Reader<'a> {
    fn walk(&mut self, n: &'a Node, up: &State, depth: usize) {
        self.steps += 1;
        if depth > 40 || self.out.len() > 400 || self.steps > 20_000 {
            return;
        }
        let Some(s) = self.state(n, up) else { return };
        let v = |name: &str| n.number(name);
        let mut segs = vec![];
        match n.name.as_str() {
            "svg" | "g" | "a" | "switch" => return n.kids.iter().for_each(|k| self.walk(k, &s, depth + 1)),
            "use" => {
                let Some(what) = n.get("href").and_then(|h| h.strip_prefix('#')).and_then(|h| self.ids.get(h).copied()) else { return };
                let s = State { m: times(moved(v("x"), v("y")), s.m), ..s };
                if what.name == "symbol" {
                    let Some(s) = self.state(what, &s) else { return };
                    return what.kids.iter().for_each(|k| self.walk(k, &s, depth + 1));
                }
                return self.walk(what, &s, depth + 1);
            }
            "path" => segs = path(n.get("d").unwrap_or("")),
            "rect" => {
                let (x, y, w, h) = (v("x"), v("y"), v("width"), v("height"));
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                let (rx, ry) = (n.get("rx").and_then(number), n.get("ry").and_then(number));
                let (rx, ry) = (rx.or(ry).unwrap_or(0.0).clamp(0.0, w / 2.0), ry.or(rx).unwrap_or(0.0).clamp(0.0, h / 2.0));
                segs = if rx > 0.0 && ry > 0.0 {
                    path(&format!("M{} {y}H{}A{rx} {ry} 0 0 1 {} {}V{}A{rx} {ry} 0 0 1 {} {}H{}A{rx} {ry} 0 0 1 {x} {}V{}A{rx} {ry} 0 0 1 {} {y}Z", x + rx, x + w - rx, x + w, y + ry, y + h - ry, x + w - rx, y + h, x + rx, y + h - ry, y + ry, x + rx))
                } else {
                    path(&format!("M{x} {y}H{}V{}H{x}Z", x + w, y + h))
                };
            }
            "circle" | "ellipse" => {
                let (cx, cy) = (v("cx"), v("cy"));
                let (rx, ry) = if n.name == "circle" { (v("r"), v("r")) } else { (v("rx"), v("ry")) };
                if rx > 0.0 && ry > 0.0 {
                    segs = path(&format!("M{} {cy}A{rx} {ry} 0 1 0 {} {cy}A{rx} {ry} 0 1 0 {} {cy}Z", cx - rx, cx + rx, cx - rx));
                }
            }
            "line" => segs = vec![Seg::Move((v("x1"), v("y1"))), Seg::Line((v("x2"), v("y2")))],
            "polyline" | "polygon" => {
                let mut c = Scan(n.get("points").unwrap_or(""));
                while let (Some(x), Some(y)) = (c.number(), c.number()) {
                    segs.push(if segs.is_empty() { Seg::Move((x, y)) } else { Seg::Line((x, y)) });
                }
                if n.name == "polygon" {
                    segs.push(Seg::Close);
                }
            }
            _ => return,
        }
        if segs.len() < 2 {
            return;
        }
        let at = |p: (f32, f32)| (p.0 * s.m.m11 + p.1 * s.m.m21 + s.m.m31, p.0 * s.m.m12 + p.1 * s.m.m22 + s.m.m32);
        let segs: Vec<Seg> = segs.into_iter().map(|g| match g {
            Seg::Move(p) => Seg::Move(at(p)),
            Seg::Line(p) => Seg::Line(at(p)),
            Seg::Curve(a, b, p) => Seg::Curve(at(a), at(b), at(p)),
            Seg::Close => Seg::Close,
        }).collect();
        let color = |i: Ink| if let Ink::Color(c) = i { Some(c.alpha(1.0)) } else { None };
        let clear = |i: Ink| if let Ink::Color(c) = i { c.a } else { 1.0 };
        let mut add = |segs: Vec<Seg>, pen: f32, ink: Ink, solid: f32| {
            let solid = (solid * s.solid * clear(ink)).clamp(0.0, 1.0);
            if ink != Ink::None && solid > 0.01 {
                self.out.push(Drawn { segs, pen, round: s.round, winding: s.winding, color: color(ink), solid });
            }
        };
        if n.name != "line" {
            add(segs.clone(), 0.0, s.fill, s.fill_solid);
        }
        let pen = s.width * (s.m.m11 * s.m.m22 - s.m.m12 * s.m.m21).abs().sqrt();
        if pen > 0.0 {
            add(segs, pen, s.stroke, s.stroke_solid);
        }
    }

    /// How things in `n` are drawn. None if they aren't.
    fn state(&self, n: &Node, up: &State) -> Option<State> {
        let mut s = up.clone();
        let mut solid = 1.0;
        let classes: Vec<String> = n.get("class").unwrap_or("").split_whitespace().map(|c| format!(".{c}")).collect();
        let id = n.get("id").map(|i| format!("#{i}"));
        let sheet = self.rules.iter().filter(|(who, _)| *who == n.name || classes.contains(who) || Some(who) == id.as_ref()).flat_map(|r| &r.1);
        let own = declared(n.get("style").unwrap_or(""));
        let (mut cap, mut join) = (None, None);
        for (k, v) in n.given.iter().chain(sheet).chain(&own) {
            let part = || number(v).map(|n| if v.ends_with('%') { n / 100.0 } else { n });
            match k.as_str() {
                "fill" => s.fill = self.ink(v).unwrap_or(s.fill),
                "stroke" => s.stroke = self.ink(v).unwrap_or(s.stroke),
                "stroke-width" => s.width = number(v).unwrap_or(s.width),
                "stroke-linecap" => cap = Some(v == "round"),
                "stroke-linejoin" => join = Some(v == "round"),
                "fill-rule" => s.winding = v != "evenodd",
                "opacity" => solid = part().unwrap_or(1.0),
                "fill-opacity" => s.fill_solid = part().unwrap_or(1.0),
                "stroke-opacity" => s.stroke_solid = part().unwrap_or(1.0),
                "display" if v == "none" => return None,
                "visibility" if v == "hidden" => return None,
                "transform" => s.m = transform(v, s.m),
                _ => {}
            }
        }
        if cap.is_some() || join.is_some() {
            s.round = cap == Some(true) || join == Some(true);
        }
        s.solid *= solid;
        Some(s)
    }

    /// None for what isn't understood, which changes nothing.
    fn ink(&self, v: &str) -> Option<Ink> {
        let v = v.trim();
        if let Some(name) = v.strip_prefix("url(") {
            let name = name.split(')').next()?.trim_matches(|c| matches!(c, '"' | '\'' | '#' | ' '));
            return Some(self.middle(name, 0).map_or(Ink::Same, Ink::Color));
        }
        match v {
            "none" | "transparent" => Some(Ink::None),
            "currentColor" | "currentcolor" | "context-fill" | "context-stroke" => Some(Ink::Same),
            _ => color(v).map(Ink::Color),
        }
    }

    /// The color in the middle of a gradient.
    fn middle(&self, name: &str, depth: usize) -> Option<Color> {
        let g = self.ids.get(name).filter(|_| depth < 5)?;
        let stops: Vec<Color> = g.kids.iter().filter(|k| k.name == "stop").filter_map(|k| {
            let own = declared(k.get("style").unwrap_or(""));
            color(own.iter().find(|o| o.0 == "stop-color").map(|o| o.1.as_str()).or(k.get("stop-color")).unwrap_or("black"))
        }).collect();
        match stops.len() {
            0 => self.middle(g.get("href")?.strip_prefix('#')?, depth + 1),
            n => Some(stops[(n - 1) / 2].mix(stops[n / 2], 0.5)),
        }
    }
}

fn color(v: &str) -> Option<Color> {
    const NAMES: [(&str, u32); 30] = [
        ("black", 0x000000), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF), ("yellow", 0xFFFF00), ("orange", 0xFFA500), ("purple", 0x800080), ("pink", 0xFFC0CB), ("gray", 0x808080),
        ("grey", 0x808080), ("silver", 0xC0C0C0), ("maroon", 0x800000), ("navy", 0x000080), ("teal", 0x008080), ("lime", 0x00FF00), ("aqua", 0x00FFFF), ("cyan", 0x00FFFF), ("fuchsia", 0xFF00FF), ("magenta", 0xFF00FF),
        ("olive", 0x808000), ("gold", 0xFFD700), ("brown", 0xA52A2A), ("coral", 0xFF7F50), ("tomato", 0xFF6347), ("crimson", 0xDC143C), ("indigo", 0x4B0082), ("violet", 0xEE82EE), ("skyblue", 0x87CEEB), ("salmon", 0xFA8072),
    ];
    let v = v.trim().to_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        let twice = |n: u32| n * 17;
        return Some(match h.len() {
            3 => Color::hex(0xFF000000 | twice(n >> 8 & 15) << 16 | twice(n >> 4 & 15) << 8 | twice(n & 15)),
            4 => Color::hex(twice(n & 15) << 24 | twice(n >> 12 & 15) << 16 | twice(n >> 8 & 15) << 8 | twice(n >> 4 & 15)),
            6 => Color::hex(0xFF000000 | n),
            8 => Color::hex(n << 24 | n >> 8),
            _ => return None,
        });
    }
    if let Some(list) = v.strip_prefix("rgb").map(|r| r.trim_start_matches('a')).and_then(|r| r.strip_prefix('(')) {
        let mut all = list.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty()).map(|p| {
            let n = Scan(p).number().unwrap_or(0.0);
            (n, p.ends_with('%'))
        });
        let mut one = || all.next().map(|(n, part)| if part { n / 100.0 } else { n / 255.0 }.clamp(0.0, 1.0));
        let c = Color::rgb(one()?, one()?, one()?);
        return Some(c.alpha(all.next().map_or(1.0, |(n, part)| if part { n / 100.0 } else { n }.clamp(0.0, 1.0))));
    }
    NAMES.iter().find(|n| n.0 == v).map(|n| Color::hex(0xFF000000 | n.1))
}

/// Moved, turned and stretched as it says, inside of what `m` does already.
fn transform(v: &str, mut m: Matrix3x2) -> Matrix3x2 {
    for part in v.split(')') {
        let Some((name, list)) = part.split_once('(') else { continue };
        let (mut c, mut a) = (Scan(list), vec![]);
        while let Some(n) = c.number() {
            a.push(n);
        }
        let g = |i: usize| a.get(i).copied();
        let one = |m11, m12, m21, m22| Matrix3x2 { m11, m12, m21, m22, m31: 0.0, m32: 0.0 };
        let by = match name.trim_matches(|c: char| c.is_whitespace() || c == ',') {
            "matrix" if a.len() == 6 => Matrix3x2 { m11: a[0], m12: a[1], m21: a[2], m22: a[3], m31: a[4], m32: a[5] },
            "translate" => moved(g(0).unwrap_or(0.0), g(1).unwrap_or(0.0)),
            "scale" => one(g(0).unwrap_or(1.0), 0.0, 0.0, g(1).or(g(0)).unwrap_or(1.0)),
            "rotate" => turned(g(0).unwrap_or(0.0), g(1).unwrap_or(0.0), g(2).unwrap_or(0.0)),
            "skewX" => one(1.0, 0.0, g(0).unwrap_or(0.0).to_radians().tan(), 1.0),
            "skewY" => one(1.0, g(0).unwrap_or(0.0).to_radians().tan(), 0.0, 1.0),
            _ => continue,
        };
        m = times(by, m);
    }
    m
}

// ---------------------------------------------------------------- paths

/// Reads numbers the way paths have them: "10-5.5.5" is three.
struct Scan<'a>(&'a str);

impl Scan<'_> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let b = self.0.as_bytes();
        let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
        let (mut dot, mut digits) = (false, false);
        while let Some(c) = b.get(i) {
            match c {
                b'0'..=b'9' => digits = true,
                b'.' if !dot => dot = true,
                b'e' | b'E' if digits => {
                    let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
                    if !b.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
                        break;
                    }
                    i += 1 + sign;
                    while b.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    break;
                }
                _ => break,
            }
            i += 1;
        }
        let n = self.0[..i].parse().ok().filter(|n: &f32| digits && n.is_finite())?;
        self.0 = &self.0[i..];
        Some(n)
    }

    /// One of an arc's two yes or no: they may stand right next to what follows.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = self.0.chars().next().filter(|c| matches!(c, '0' | '1'))?;
        self.0 = &self.0[1..];
        Some(c == '1')
    }
}

/// A path as any program may write it, up to where it stops making sense.
fn path(d: &str) -> Vec<Seg> {
    let mut out = vec![];
    let _ = path_into(d, &mut out);
    out
}

fn path_into(d: &str, out: &mut Vec<Seg>) -> Option<()> {
    let mut c = Scan(d);
    let (mut at, mut start) = ((0f32, 0f32), (0f32, 0f32));
    // Where the last curve came from, for the ones that go on smoothly.
    let (mut cubic, mut quad): (Option<(f32, f32)>, Option<(f32, f32)>) = (None, None);
    let mut command = 'M';
    let mut closed = false;
    loop {
        c.skip();
        let Some(next) = c.0.chars().next() else { return Some(()) };
        if next.is_ascii_alphabetic() {
            command = next;
            c.0 = &c.0[1..];
        } else if matches!(command, 'Z' | 'z') || out.is_empty() && !matches!(command, 'M' | 'm') {
            return None;
        }
        if out.len() > 20_000 {
            return None;
        }
        let from = if command.is_ascii_lowercase() { at } else { (0.0, 0.0) };
        let kind = command.to_ascii_uppercase();
        if closed && !matches!(kind, 'M' | 'Z') {
            out.push(Seg::Move(at)); // it goes on from where the last shape began
        }
        closed = false;
        let mut point = |c: &mut Scan| Some((from.0 + c.number()?, from.1 + c.number()?));
        let (was_cubic, was_quad) = (cubic.take(), quad.take());
        let mirror = |p: Option<(f32, f32)>| p.map_or(at, |p| (2.0 * at.0 - p.0, 2.0 * at.1 - p.1));
        let bend = |q: (f32, f32), to: (f32, f32)| {
            let near = |p: (f32, f32)| (p.0 + (q.0 - p.0) * 2.0 / 3.0, p.1 + (q.1 - p.1) * 2.0 / 3.0);
            Seg::Curve(near(at), near(to), to)
        };
        match kind {
            'M' => {
                at = point(&mut c)?;
                start = at;
                out.push(Seg::Move(at));
                command = if command == 'm' { 'l' } else { 'L' };
            }
            'L' => {
                at = point(&mut c)?;
                out.push(Seg::Line(at));
            }
            'H' => {
                at.0 = from.0 + c.number()?;
                out.push(Seg::Line(at));
            }
            'V' => {
                at.1 = from.1 + c.number()?;
                out.push(Seg::Line(at));
            }
            'C' | 'S' => {
                let a = if kind == 'C' { point(&mut c)? } else { mirror(was_cubic) };
                let (b, to) = (point(&mut c)?, point(&mut c)?);
                out.push(Seg::Curve(a, b, to));
                (cubic, at) = (Some(b), to);
            }
            'Q' | 'T' => {
                let q = if kind == 'Q' { point(&mut c)? } else { mirror(was_quad) };
                let to = point(&mut c)?;
                out.push(bend(q, to));
                (quad, at) = (Some(q), to);
            }
            'A' => {
                let (rx, ry, turn, large, sweep) = (c.number()?, c.number()?, c.number()?, c.flag()?, c.flag()?);
                let to = point(&mut c)?;
                arc(at, (rx.abs(), ry.abs()), turn, large, sweep, to, out);
                at = to;
            }
            'Z' => {
                out.push(Seg::Close);
                (at, closed) = (start, true);
            }
            _ => return None,
        }
    }
}

/// An arc as curves of a quarter turn at most: those can be stretched any way.
fn arc(from: (f32, f32), (mut rx, mut ry): (f32, f32), turn: f32, large: bool, sweep: bool, to: (f32, f32), out: &mut Vec<Seg>) {
    if rx < 1e-6 || ry < 1e-6 || from == to {
        return out.push(Seg::Line(to));
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Too small to reach: as large as it has to be.
    let far = (x * x) / (rx * rx) + (y * y) / (ry * ry);
    if far > 1.0 {
        (rx, ry) = (rx * far.sqrt(), ry * far.sqrt());
    }
    let (a, b) = (rx * rx * y * y + ry * ry * x * x, rx * rx * ry * ry);
    let k = ((b - a) / a).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = (cos * cx - sin * cy + (from.0 + to.0) / 2.0, sin * cx + cos * cy + (from.1 + to.1) / 2.0);
    let first = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut way = ((-y - cy) / ry).atan2((-x - cx) / rx) - first;
    let whole = std::f32::consts::TAU;
    if sweep && way < 0.0 {
        way += whole;
    } else if !sweep && way > 0.0 {
        way -= whole;
    }
    let n = (way.abs() / (whole / 4.0) - 1e-3).ceil().max(1.0);
    let step = way / n;
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    let place = |x: f32, y: f32| (mid.0 + cos * rx * x - sin * ry * y, mid.1 + sin * rx * x + cos * ry * y);
    for i in 0..n as usize {
        let (s0, c0) = (first + step * i as f32).sin_cos();
        let (s1, c1) = (first + step * (i + 1) as f32).sin_cos();
        let end = if i + 1 == n as usize { to } else { place(c1, s1) };
        out.push(Seg::Curve(place(c0 - reach * s0, s0 + reach * c0), place(c1 + reach * s1, s1 - reach * c1), end));
    }
}

// ---------------------------------------------------------------- its size

/// The corners of what's drawn, lines with their thickness.
fn bounds(parts: &[Drawn]) -> ((f32, f32), (f32, f32)) {
    let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for p in parts {
        let half = p.pen / 2.0;
        let mut see = |q: (f32, f32)| {
            a = (a.0.min(q.0 - half), a.1.min(q.1 - half));
            b = (b.0.max(q.0 + half), b.1.max(q.1 + half));
        };
        let mut at = (0.0, 0.0);
        for (i, s) in p.segs.iter().enumerate() {
            match *s {
                // (A move at the end draws nothing.)
                Seg::Move(q) => {
                    if !matches!(p.segs.get(i + 1), None | Some(Seg::Move(_) | Seg::Close)) {
                        see(q);
                    }
                    at = q;
                }
                Seg::Line(q) => {
                    see(q);
                    at = q;
                }
                Seg::Curve(c, d, q) => {
                    for t in (1..=16).map(|t| t as f32 / 16.0) {
                        let u = 1.0 - t;
                        let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        see((k0 * at.0 + k1 * c.0 + k2 * d.0 + k3 * q.0, k0 * at.1 + k1 * c.1 + k2 * d.1 + k3 * q.1));
                    }
                    at = q;
                }
                Seg::Close => {}
            }
        }
    }
    (a, b)
}

fn fit(parts: &[Drawn]) -> Option<Vec<Found>> {
    let (a, b) = bounds(parts);
    let long = (b.0 - a.0).max(b.1 - a.1);
    if parts.is_empty() || !long.is_finite() || long <= 1e-4 {
        return None;
    }
    let k = INK / long;
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let at = |p: (f32, f32)| format!("{:.2},{:.2}", 12.0 + (p.0 - mx) * k, 12.0 + (p.1 - my) * k);
    let mut length = 0;
    let out = parts.iter().map(|p| {
        let path = p.segs.iter().map(|s| match *s {
            Seg::Move(p) => format!("M{} ", at(p)),
            Seg::Line(p) => format!("L{} ", at(p)),
            Seg::Curve(a, b, p) => format!("C{} {} {} ", at(a), at(b), at(p)),
            Seg::Close => "Z ".into(),
        }).collect::<String>();
        length += path.len();
        Found { path: path.trim_end().into(), pen: p.pen * k, round: p.round, winding: p.winding, color: p.color, solid: p.solid }
    }).collect();
    (length < MOST).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(d: &str) -> Vec<(f32, f32)> {
        path(d).iter().filter_map(|s| match *s {
            Seg::Move(p) | Seg::Line(p) | Seg::Curve(_, _, p) => Some((p.0 * 100.0, p.1 * 100.0)),
            Seg::Close => None,
        }).map(|p| (p.0.round() / 100.0, p.1.round() / 100.0)).collect()
    }

    #[test]
    fn paths_as_programs_write_them() {
        // Numbers without anything between them, and arcs whose flags stick to what follows.
        assert_eq!(ends("M10-5.5.5 1"), vec![(10.0, -5.5), (0.5, 1.0)]);
        assert_eq!(ends("m1 1h2v2H1z"), vec![(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)]);
        assert_eq!(*ends("M0 5a5 5 0 1110 0").last().unwrap(), (10.0, 5.0));
        assert_eq!(*ends("M2 2a1 1 0 01.5.5").last().unwrap(), (2.5, 2.5));
        assert_eq!(ends("M1 1e1L2E-1 3"), vec![(1.0, 10.0), (0.2, 3.0)]);
        // After a shape is closed, the next one starts where it began.
        assert_eq!(ends("M5 5l1 0 0 1zl2 2"), vec![(5.0, 5.0), (6.0, 5.0), (6.0, 6.0), (5.0, 5.0), (7.0, 7.0)]);
        // Nonsense ends it, and what came before stays.
        assert_eq!(ends("M1 2L3 4L5 oops"), vec![(1.0, 2.0), (3.0, 4.0)]);
        assert!(ends("L3 4").len() <= 1 && ends("").is_empty());
    }

    #[test]
    fn arcs_go_round() {
        let c = Drawn { segs: path("M2 12A10 10 0 1 0 22 12A10 10 0 1 0 2 12Z"), pen: 0.0, round: false, winding: true, color: None, solid: 1.0 };
        let (a, b) = bounds(&[c]);
        for (is, should) in [(a.0, 2.0), (a.1, 2.0), (b.0, 22.0), (b.1, 22.0)] {
            assert!((is - should).abs() < 0.05, "{is} is not {should}");
        }
    }

    #[test]
    fn an_icon_fills_its_box() {
        let feather = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>"#;
        let p = read(feather).unwrap();
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|p| p.round && p.color.is_none() && p.pen > 1.8 && p.pen < 2.1));
        assert!(!colorful(&p));
        // A big one comes out as large as a small one.
        let big = read(r#"<svg viewBox="0 0 512 512"><path d="M0 0h512v512H0z" fill="none"/><path d="M100 100H400V400H100Z"/></svg>"#).unwrap();
        assert_eq!((big.len(), big[0].path.as_str()), (1, "M2.50,2.50 L21.50,2.50 L21.50,21.50 L2.50,21.50 Z"));
        assert!(!colorful(&big));
    }

    #[test]
    fn style_sheets_groups_and_copies() {
        let s = r##"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "b">]><svg viewBox="0 0 10 10"><!-- <path d="M0 0"/> --><style>.a, .b{fill:#f00;} .b{stroke:rgb(0, 0, 255);stroke-width:2px}</style>
            <defs><path id="p" d="M0 0H4V4Z"/><linearGradient id="g"><stop stop-color="#000"/><stop style="stop-color:#fff"/></linearGradient></defs>
            <g transform="translate(2 2) scale(2)"><path class="b" d="M0 0H1V1Z"/></g><use xlink:href="#p" x="3" fill="url(#g)"/><path style="display:none" d="M0 0H9V9Z"/></svg>"##;
        let p = read(s).unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].color, p[1].color), (Some(Color::hex(0xFFFF0000)), Some(Color::hex(0xFF0000FF))));
        assert!((p[2].color.unwrap().r - 0.5).abs() < 0.01);
        // The pen grew with its group: 2 times 2, in a box where 7 or so are 19.
        assert!(p[1].pen / p[0].pen.max(1.0) > 6.0, "{}", p[1].pen);
        assert!(colorful(&p));
    }

    #[test]
    fn a_white_page_is_left_out() {
        let p = read(r##"<svg viewBox="0 0 24 24"><rect width="24" height="24" fill="white"/><path d="M4 4H20V20Z" fill="#111"/></svg>"##).unwrap();
        assert_eq!(p.len(), 1);
        assert!(!colorful(&p));
        // But black on white in a circle is what it is.
        let p = read(r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="12"/><path d="M8 8H16V16Z" fill="#fff"/></svg>"##).unwrap();
        assert!(p.len() == 2 && colorful(&p));
        assert_eq!(cuts(&p), [false, true]);
    }

    /// Files come from anywhere: whatever is broken in one, reading it comes to an end without a crash.
    #[test]
    fn broken_files_do_no_harm() {
        let good = [
            r##"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "b">]><svg viewBox="0 0 24 24"><!-- x --><style>.a,.b{fill:#f00;stroke:rgb(0,0,255)}</style><defs><g id="q"><use href="#q"/><path id="p" d="M0 0H4V4Z"/></g><linearGradient id="g"><stop stop-color="#000"/></linearGradient></defs><use xlink:href="#q" x="3" fill="url(#g)"/></svg>"##,
            r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><g transform="translate(2 2) scale(2) rotate(45 1 1) matrix(1 0 0 1 2 3)"><circle cx="11" cy="11" r="8"/><rect x="1" y="2" width="9" height="8" rx="2"/><polygon points="1,2 3,4 5,6"/><path d="M15 21v-8a1 1 0 0 0-1-1h-4q1 2 3 4t5 5s1 2 3 4c1-1e2.5.5 3 3z"/></g></svg>"#,
        ];
        let odd = ["<", ">", "/", "\"", "'", "=", "#", "(", ")", "-", ".", "e", "0", "1e39", "-1e-39", "NaN", "\u{e9}", "\u{1F3B5}", "&", "<svg>", "</g>", "<g>", "<!--", "]]>", "<![CDATA[", "%", ";", "{", "}", " "];
        let mut n = 0x2545_F491_4F6C_DD1Du64;
        let mut dice = |most: usize| {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            (n % most.max(1) as u64) as usize
        };
        for i in 0..40_000 {
            let mut c: Vec<char> = good[i % 2].chars().collect();
            for _ in 0..=dice(6) {
                let (at, long) = (dice(c.len()), dice(12));
                let end = (at + long).min(c.len());
                match dice(3) {
                    0 => { c.drain(at..end); }
                    1 => { c.splice(at..at, odd[dice(odd.len())].chars()); }
                    _ => { let part: Vec<char> = c[at..end].to_vec(); let to = dice(c.len()); c.splice(to..to, part); }
                }
            }
            if let Some(found) = read(&c.iter().collect::<String>()) {
                assert!(found.iter().all(|p| p.pen.is_finite() && !p.path.contains(['N', 'i'])), "a place that's nowhere");
                let _ = (colorful(&found), cuts(&found));
            }
        }
    }

    #[test]
    fn what_isnt_an_icon() {
        for s in ["", "hello", "<svg></svg>", "<svg><text>Hi</text></svg>", "<html><p>no</p></html>", "<svg><path d=\"", "<svg><path d='M0 0'/></svg>", "<<<>>>", "<svg viewBox='0 0 1 1'><path d='M1 1L1 1'/></svg>"] {
            assert_eq!(read(s), None, "{s}");
        }
        // Endless circles of copies come to an end.
        let _ = read(r##"<svg><g id="a"><use href="#a"/><use href="#a"/><path d="M0 0H1V1Z"/></g></svg>"##);
        assert_eq!(read(r##"<svg><g id="a"><use href="#a"/><use href="#a"/></g></svg>"##), None);
    }
}
