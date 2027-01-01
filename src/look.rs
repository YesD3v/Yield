// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The two looks, each dark or light. Liquid glass: see-through panels over the cover's own colors. Halftone: flat,
//! with one accent color. And the colors taken from covers.

use crate::gfx::{Color, Pixels};

#[derive(Clone, Copy)]
pub struct Palette {
    pub glass: bool,
    pub light: bool,
    pub accent: Color,
    pub accent_hover: Color,
    pub play: Color,
    pub window: Color,
    pub text: Color,
    pub subtle: Color,
    pub faint: Color,
    pub inactive: Color,
    pub ghost: Color,
    pub warn: Color,
    pub error: Color,
    pub on_accent: Color,
    pub panel: Color,
    pub main: Color,
    pub bar: Color,
    pub raised: Color,
    pub hover: Color,
    pub selected: Color,
    pub chip: Color,
    pub divider: Color,
    pub rail: Color,
    pub knob: Color,
    pub switch: Color,
    pub scroll: Color,
    pub sheet: Color,
    pub menu: Color,
    pub floor: Color,
    pub toast: Color,
    pub card: Color,
    pub group: Color,
    pub tab: Color,
}

pub fn palette(halftone: bool, light: bool, accent: Color) -> Palette {
    let pick = |glass_dark: u32, glass_light: u32, flat_dark: u32, flat_light: u32| {
        Color::hex(match (halftone, light) {
            (false, false) => glass_dark,
            (false, true) => glass_light,
            (true, false) => flat_dark,
            (true, true) => flat_light,
        })
    };
    let accent = if halftone { accent } else if light { Color::hex(0xFF17171B) } else { Color::hex(0xFFFFFFFF) };
    let toward = if light { Color::rgb(0.0, 0.0, 0.0) } else { Color::rgb(1.0, 1.0, 1.0) };
    Palette {
        glass: !halftone,
        light,
        accent,
        accent_hover: if halftone { accent.mix(toward, if light { 0.22 } else { 0.35 }) } else { accent.alpha(if light { 0.84 } else { 0.9 }) },
        play: if halftone || light { accent } else { accent.alpha(0.95) },
        window: pick(0xFF0A0A0C, 0xFFF1F1F4, 0xFF070807, 0xFFEDEEEA),
        text: pick(0xFFF2F2F5, 0xFF17171B, 0xFFF2F2F5, 0xFF171816),
        subtle: pick(0xB3FFFFFF, 0xA6000000, 0x9EFFFFFF, 0x9E000000),
        faint: pick(0x80FFFFFF, 0x78000000, 0x70FFFFFF, 0x75000000),
        inactive: pick(0x73FFFFFF, 0x80000000, 0x8CFFFFFF, 0x80000000),
        ghost: pick(0x1FFFFFFF, 0x17000000, 0x12FFFFFF, 0x12000000),
        warn: pick(0xFFFFC46B, 0xFF9C5B00, 0xFFFFC46B, 0xFF9C5B00),
        error: pick(0xFFFF9A8A, 0xFFC5221F, 0xFFFF9A8A, 0xFFC5221F),
        on_accent: pick(0xFF0A0A0C, 0xFFFFFFFF, 0xFF0A0A0C, 0xFFFFFFFF),
        panel: pick(0x4D06070C, 0x70FFFFFF, 0xFF0D0E0D, 0xFFF7F8F5),
        main: pick(0x2606070C, 0x57FFFFFF, 0xFF0C0D0C, 0xFFFBFBF9),
        bar: pick(0x5906070C, 0x80FFFFFF, 0xFF0D0E0D, 0xFFF7F8F5),
        raised: pick(0x17FFFFFF, 0x14000000, 0x17FFFFFF, 0x12000000),
        hover: pick(0x29FFFFFF, 0x1C000000, 0x26FFFFFF, 0x19000000),
        selected: if halftone { accent.alpha(if light { 0.15 } else { 0.19 }) } else { pick(0x38FFFFFF, 0x24000000, 0, 0) },
        chip: pick(0x17FFFFFF, 0x80FFFFFF, 0x1AFFFFFF, 0x10000000),
        divider: pick(0x1AFFFFFF, 0x17000000, 0x14FFFFFF, 0x14000000),
        rail: pick(0x5AFFFFFF, 0x2E000000, 0x5AFFFFFF, 0x2B000000),
        knob: pick(0xFFFFFFFF, 0xFF17171B, 0xFFFFFFFF, 0xFF171816),
        switch: pick(0x33FFFFFF, 0x2E000000, 0x33FFFFFF, 0x2B000000),
        scroll: pick(0x2EFFFFFF, 0x33000000, 0x2EFFFFFF, 0x33000000),
        sheet: pick(0x80141418, 0xB0F7F7FA, 0xFF131413, 0xFFF4F5F2),
        menu: pick(0x8C16161C, 0xB8F9F9FB, 0xFF1A1B1A, 0xFFFDFDFB),
        floor: pick(0xFF131317, 0xFFF6F6F9, 0xFF131317, 0xFFF4F5F2),
        toast: pick(0x99101016, 0xF2FFFFFF, 0xFF1C1D1C, 0xFFFFFFFF),
        card: pick(0x17FFFFFF, 0x8CFFFFFF, 0xFF1C1D1C, 0xFFFFFFFF),
        group: pick(0x17FFFFFF, 0x0E000000, 0x0AFFFFFF, 0x0B000000),
        tab: pick(0x38FFFFFF, 0xD9FFFFFF, 0x21FFFFFF, 0xFFFFFFFF),
    }
}

impl Palette {
    /// This one on its way to another: every color as far along as `t` says (0..1).
    pub fn toward(&self, to: &Palette, t: f32) -> Palette {
        macro_rules! mixed {
            ($($name:ident)*) => { Palette { glass: if t >= 0.5 { to.glass } else { self.glass }, light: to.light, $($name: self.$name.mix(to.$name, t)),* } };
        }
        match t {
            t if t <= 0.0 => *self,
            t if t >= 1.0 => *to,
            _ => mixed!(accent accent_hover play window text subtle faint inactive ghost warn error on_accent panel main bar raised hover selected chip divider rail knob switch scroll sheet menu floor toast card group tab),
        }
    }

    pub fn default_soft() -> Color {
        Color::hex(0xCCFFFFFF)
    }

    /// The edge of a pane: lit from the top in glass, hardly there in Halftone.
    pub fn edge(&self) -> Vec<(f32, Color)> {
        let w = |a: u32| Color::hex(a << 24 | 0xFFFFFF);
        match (self.glass, self.light) {
            (true, false) => vec![(0.0, w(0x38)), (0.35, w(0x0F)), (1.0, w(0x0A))],
            (true, true) => vec![(0.0, w(0xD9)), (1.0, w(0x59))],
            (false, true) => vec![(0.0, Color::hex(0x12000000)), (1.0, Color::hex(0x12000000))],
            (false, false) => vec![],
        }
    }

    /// Liked Songs' tile.
    pub fn liked(&self) -> [Color; 2] {
        match (self.glass, self.light) {
            (true, false) => [Color::hex(0x99FFFFFF), Color::hex(0x2BFFFFFF)],
            (true, true) => [Color::hex(0xFF8A8A96), Color::hex(0xFF4A4A55)],
            (false, true) => [self.accent.mix(Color::rgb(1.0, 1.0, 1.0), 0.3), self.accent.mix(Color::rgb(0.0, 0.0, 0.0), 0.25)],
            (false, false) => [self.accent.mix(Color::rgb(0.0, 0.0, 0.0), 0.25), self.accent.mix(Color::rgb(0.0, 0.0, 0.0), 0.8)],
        }
    }
}

// ---------------------------------------------------------------- hue, saturation, lightness

/// Hue in degrees, the others 0..1.
pub fn to_hsl(c: Color) -> (f32, f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let (l, d) = ((max + min) / 2.0, max - min);
    if d <= 0.0 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == c.r { (c.g - c.b) / d + if c.g < c.b { 6.0 } else { 0.0 } } else if max == c.g { (c.b - c.r) / d + 2.0 } else { (c.r - c.g) / d + 4.0 };
    (h * 60.0, s, l)
}

pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    Color::rgb(f(0.0), f(8.0), f(4.0))
}

/// Hue in degrees, strength and brightness 0..1.
pub fn to_hsv(c: Color) -> [f32; 3] {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let span = max - min;
    let hue = if span <= 0.0 { 0.0 } else if max == c.r { (c.g - c.b) / span + 6.0 } else if max == c.g { (c.b - c.r) / span + 2.0 } else { (c.r - c.g) / span + 4.0 };
    [hue * 60.0 % 360.0, if max > 0.0 { span / max } else { 0.0 }, max]
}

pub fn from_hsv([h, s, v]: [f32; 3]) -> Color {
    let part = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Color::rgb(part(5.0), part(3.0), part(1.0))
}

pub fn parse_color(s: &str) -> Option<Color> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    (h.len() == 6).then(|| Color::hex(0xFF000000 | v))
}

pub fn hex_of(c: Color) -> String {
    let b = |v: f32| (v * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c.r), b(c.g), b(c.b))
}

/// A cover's main color as an accent: light enough to read on black (or deep enough on white), soft, not neon.
/// The less a cover is about color, the closer it gets to the soft white (or ink) of a black and white one.
pub fn accent_from_cover(main: Option<(Color, f32)>, light: bool) -> Color {
    let plain = Color::hex(if light { 0xFF2C2D2B } else { 0xFFECECE8 });
    main.map_or(plain, |(c, much)| plain.mix(readable(c, light), much))
}

/// A color of a cover, light or deep enough to read.
fn readable(c: Color, light: bool) -> Color {
    let ((h, s, _), take) = (to_hsl(c), taking());
    let strong = |s: f32| (s * take.colorful).min(1.0);
    if light { from_hsl(h, strong((s * 1.15).clamp(0.45, 0.8)), if h > 40.0 && h < 190.0 { 0.29 } else { 0.4 } + 0.09 * take.bright) } else { from_hsl(h, strong((s * 1.2).clamp(0.45, 0.88)), 0.81 + 0.1 * take.bright) }
}

/// What's taken from a cover: which of its colors, and how colorful and bright they get.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Taking {
    pub which: Which,
    /// 0..2, and 1 is as it is.
    pub colorful: f32,
    /// -1..1, and 0 is as it is.
    pub bright: f32,
}

impl Taking {
    pub const AS_IT_IS: Taking = Taking { which: Which::Most, colorful: 1.0, bright: 0.0 };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    /// What there's most of.
    Most,
    Vivid,
    Bright,
    Deep,
}

static TAKING: std::sync::RwLock<Taking> = std::sync::RwLock::new(Taking::AS_IT_IS);

pub fn taking() -> Taking {
    *TAKING.read().unwrap()
}

/// From now on it's this. (Covers that were looked at before are looked at again: see `App::mood`.)
pub fn take(which: &str, colorful: f64, bright: f64) {
    let which = match which {
        "vivid" => Which::Vivid,
        "bright" => Which::Bright,
        "deep" => Which::Deep,
        _ => Which::Most,
    };
    let new = Taking { which, colorful: (colorful / 100.0).clamp(0.0, 2.0) as f32, bright: (bright / 100.0).clamp(-1.0, 1.0) as f32 };
    if taking() != new {
        *TAKING.write().unwrap() = new;
    }
}

/// The hue covers are drawn in to go along with a picture. Below 0 is grey, for a black and white one: black has a hue of 0
/// too, and that's red.
pub fn hue_of(main: Option<(Color, f32)>) -> f32 {
    main.filter(|m| m.1 > 0.3).map_or(-1.0, |m| to_hsl(m.0).0.round())
}

/// A picked color, unless it can't be read on this ground.
pub fn accent_from_choice(c: Color, light: bool) -> Color {
    let (h, s, l) = to_hsl(c);
    if !light {
        return if l >= 0.62 { c } else { from_hsl(h, s, 0.62) };
    }
    let deepest = if h > 40.0 && h < 190.0 { 0.3 } else { 0.42 };
    if l <= deepest { c } else if s < 0.12 { Color::hex(0xFF3A3B39) } else { from_hsl(h, s.clamp(0.4, 0.82), deepest) }
}

// ---------------------------------------------------------------- what a cover gives the background

pub struct Mood {
    /// Tiny and blurred: stretched over the window it reads as a blur.
    pub blur: Pixels,
    pub a: Color,
    pub b: Color,
    pub c: Color,
    pub main: Option<(Color, f32)>,
    pub second: Second,
    /// Its brightness, with the contrast stretched (0..1).
    pub grey: Vec<f32>,
    pub side: (usize, usize),
    /// How its colors were taken.
    pub taken: Taking,
}

fn px(p: &Pixels, i: usize) -> Color {
    let d = &p.data[i * 4..i * 4 + 4];
    Color::rgb(d[2] as f32 / 255.0, d[1] as f32 / 255.0, d[0] as f32 / 255.0)
}

/// The average, more vivid, and dark enough for white words on it. Covers without much color stay neutral.
fn tune(sum: [f32; 4], much: f32, take: Taking) -> Color {
    let c = Color::rgb(sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]);
    let (h, s, l) = to_hsl(c);
    let chroma = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
    let tint = ((chroma - 0.03) / 0.12).clamp(0.0, 1.0);
    // (A plain cover with a little color on it stays plain.)
    let (s, l) = ((s * 1.65 * tint).min(1.0) * (0.12 + 0.88 * much), l.clamp(0.10 + 0.16 * tint, 0.48));
    from_hsl(h, (s * take.colorful).min(1.0), (l * (1.0 + 0.6 * take.bright)).min(0.7))
}

/// 0 up to `a`, 1 from `b` on, and soft in between.
fn soft(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a picture is made of: how much there is of each hue (36 of them), and of what's plain.
struct Hues {
    bins: [[f32; 6]; 36],
    plain: f32,
    /// How bright what's plain is, going by its brightest parts.
    bright: f32,
    n: f32,
}

impl Hues {
    fn of(p: &Pixels) -> Hues {
        let mut bins = [[0f32; 6]; 36];
        let n = (p.w * p.h) as usize;
        let (mut plain, mut lit, mut much) = (0.0, 0.0, 0.0);
        for i in 0..n {
            let c = px(p, i);
            let chroma = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            let on = soft(chroma, 0.05, 0.17);
            let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
            plain += (1.0 - on) * lum.powf(1.5);
            let w = (1.0 - on) * lum.powi(4);
            (lit, much) = (lit + w * lum, much + w);
            if on > 0.0 {
                // How much it fills picks the hue (vivid counts a little more); its most vivid parts say how it looks.
                let w = on * chroma * chroma;
                let b = &mut bins[(to_hsl(c).0 / 10.0) as usize % 36];
                [c.r * w, c.g * w, c.b * w, w, on * (0.2 + 0.8 * chroma), on].iter().zip(b).for_each(|(v, b)| *b += v);
            }
        }
        Hues { bins, plain, bright: if much > 0.0 { lit / much } else { 0.0 }, n: n as f32 }
    }

    fn around(&self, k: usize, reach: usize, c: usize) -> f32 {
        (36 - reach..=36 + reach).map(|d| self.bins[(k + d) % 36][c]).sum()
    }

    fn color(&self, k: usize) -> Option<Color> {
        let total = self.around(k, 1, 3);
        (total > 0.0).then(|| Color::rgb(self.around(k, 1, 0) / total, self.around(k, 1, 1) / total, self.around(k, 1, 2) / total))
    }

    /// The hue there's most of, its color, and how much it dominates.
    fn main(&self) -> Option<(usize, Color, f32)> {
        let best = (0..36).max_by(|a, b| self.around(*a, 1, 4).total_cmp(&self.around(*b, 1, 4)))?;
        let fills = self.around(best, 2, 5);
        let c = self.color(best).filter(|_| fills / self.n > 0.004)?;
        Some((best, c, soft(fills / (fills + self.plain), 0.3, 0.62)))
    }

    /// The one that was asked for: the most vivid of its colors, the brightest or the deepest, as long as there's enough of
    /// it to be seen. If there isn't, it's what there's most of.
    fn wanted(&self, which: Which) -> Option<(usize, Color, f32)> {
        let main = self.main();
        let least = if which == Which::Vivid { 0.012 } else { 0.03 };
        let lum = |c: Color| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        let worth = |c: Color| match which {
            Which::Most => 0.0,
            Which::Vivid => c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b),
            Which::Bright => lum(c),
            Which::Deep => 1.0 - lum(c),
        };
        if which == Which::Most {
            return main;
        }
        let all = (0..36).filter(|k| self.around(*k, 1, 5) / self.n > least).filter_map(|k| Some((k, self.color(k)?)));
        all.max_by(|a, b| worth(a.1).total_cmp(&worth(b.1))).map(|(k, c)| (k, c, main.map_or(0.0, |m| m.2).max(0.9))).or(main)
    }

    /// What there's most of next to that. Nothing that isn't in the picture: a red and white one has red and white.
    fn second(&self) -> Second {
        const LEAST: f32 = 0.03; // of the picture
        let Some((first, c, much)) = self.main() else { return Second::None };
        if much < 0.5 {
            // It's more of a white one, so the color comes second.
            return if self.around(first, 2, 5) / self.n > LEAST { Second::Color(c) } else { Second::None };
        }
        let apart = |k: usize| { let d = (k + 36 - first) % 36; d.min(36 - d) };
        // (The further from the first one, the more it's a color of its own.)
        let worth = |k: usize| self.around(k, 1, 4) * (0.5 + 0.5 * (apart(k) as f32 / 9.0).min(1.0));
        let other = (0..36).filter(|k| apart(*k) >= 4).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(first);
        let fills = (34..=38).map(|d| (other + d) % 36).filter(|k| apart(*k) >= 3).map(|k| self.bins[k][5]).sum::<f32>() / self.n;
        let plain = 0.7 * self.plain / self.n;
        match self.color(other) {
            Some(c) if fills > LEAST && fills >= plain => Second::Color(c),
            _ if plain > LEAST => Second::Plain(self.bright),
            _ => Second::None,
        }
    }
}

/// A cover's second color.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Second {
    Color(Color),
    /// White or a gray, and how bright.
    Plain(f32),
    /// It has only one.
    None,
}

/// A picture's dominant color, and how much it dominates (0..1). It's the range of hues that fills most of it, set
/// against everything white and grey around it: Yeezus is a white cover, whatever the red on it and the shimmer of its
/// disc. (What's black hardly counts: on a black cover the little there is to see gives it its color.) None if it's black
/// and white.
pub fn main_color(p: &Pixels) -> Option<(Color, f32)> {
    Hues::of(p).main().map(|(_, c, much)| (c, much))
}

pub fn greys(p: &Pixels) -> Vec<f32> {
    let mut lum: Vec<f32> = (0..(p.w * p.h) as usize).map(|i| px(p, i)).map(|c| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b).collect();
    let mut sorted = lum.clone();
    sorted.sort_by(f32::total_cmp);
    let (lo, hi) = (sorted[sorted.len() * 3 / 100], sorted[sorted.len() * 97 / 100]);
    if hi - lo >= 0.05 {
        lum.iter_mut().for_each(|l| *l = ((*l - lo) / (hi - lo)).clamp(0.0, 1.0));
    }
    lum
}

pub fn mood(p: Pixels) -> Mood {
    mood_as(p, taking())
}

fn mood_as(mut p: Pixels, take: Taking) -> Mood {
    let (w, h) = (p.w as usize, p.h as usize);
    let hues = Hues::of(&p);
    let (main, second) = (hues.wanted(take.which).map(|(_, c, much)| (c, much)), hues.second());
    let much = main.map_or(0.0, |m| m.1);
    let (mut a, mut b, mut all) = ([0f32; 4], [0f32; 4], [0f32; 4]);
    for y in 0..h {
        for x in 0..w {
            let c = px(&p, y * w + x);
            let chroma = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            let weight = 0.15 + chroma * chroma * (0.1 + 0.9 * much); // (a little color on a plain cover doesn't tint it all)
            let v = [c.r * weight, c.g * weight, c.b * weight, weight];
            let half = if x * h + y * w < w * h { &mut a } else { &mut b };
            for i in 0..4 {
                half[i] += v[i];
                all[i] += v[i];
            }
        }
    }
    let grey = greys(&p);
    if let Some((c, _)) = main.filter(|_| take.which != Which::Most) {
        // The rest goes along with the color that was picked.
        let light = (0.299 * c.r + 0.587 * c.g + 0.114 * c.b).max(0.08);
        for sum in [&mut a, &mut b, &mut all] {
            let n = sum[3];
            let own = Color::rgb(sum[0] / n, sum[1] / n, sum[2] / n).mix(c, 0.72);
            *sum = [own.r * n, own.g * n, own.b * n, n];
        }
        for d in p.data.chunks_exact_mut(4) {
            let lum = (0.114 * d[0] as f32 + 0.587 * d[1] as f32 + 0.299 * d[2] as f32) / 255.0;
            for (d, c) in d.iter_mut().zip([c.b, c.g, c.r]) {
                *d = (*d as f32 * 0.4 + 153.0 * (c * lum / light).min(1.0)) as u8;
            }
        }
    }
    if (take.colorful, take.bright) != (1.0, 0.0) {
        for d in p.data.chunks_exact_mut(4) {
            let lum = 0.114 * d[0] as f32 + 0.587 * d[1] as f32 + 0.299 * d[2] as f32;
            d[..3].iter_mut().for_each(|v| *v = ((lum + (*v as f32 - lum) * take.colorful) * (1.0 + 0.5 * take.bright)).clamp(0.0, 255.0) as u8);
        }
    }
    for _ in 0..3 {
        for sideways in [true, false] {
            let from = p.data.clone();
            for y in 0..h {
                for x in 0..w {
                    for c in 0..4 {
                        let at = |d: i32| {
                            let (x, y) = if sideways { ((x as i32 + d).clamp(0, w as i32 - 1) as usize, y) } else { (x, (y as i32 + d).clamp(0, h as i32 - 1) as usize) };
                            from[(y * w + x) * 4 + c] as u32
                        };
                        p.data[(y * w + x) * 4 + c] = ((at(-1) + at(0) + at(1)) / 3) as u8;
                    }
                }
            }
        }
    }
    Mood { blur: p, a: tune(a, much, take), b: tune(b, much, take), c: tune(all, much, take), main, second, grey, side: (w, h), taken: take }
}

/// Which of the cover's colors was picked: 1 and 2 for "dynamic1" and "dynamic2", 0 for none of them.
pub fn from_cover(v: &str) -> usize {
    if v.starts_with("dynamic2") { 2 } else { usize::from(v.starts_with("dynamic")) }
}

/// The color of their own in what somebody picked: "#FF8800", also when it only waits behind one of the cover's
/// ("dynamic1#FF8800").
pub fn own_color(v: &str) -> Option<&str> {
    v.find('#').map(|at| &v[at..])
}

/// Whether nothing was picked, so it's the one it comes with.
pub fn untouched(v: &str) -> bool {
    from_cover(v) == 0 && own_color(v).is_none()
}

/// A color somebody picked: "" is `auto`, and the cover's two are in `cover`.
pub fn picked(v: &str, auto: Color, cover: &[Color]) -> Color {
    match from_cover(v) {
        0 => own_color(v).and_then(parse_color).unwrap_or(auto),
        n => cover[n - 1],
    }
}

/// A cover's two colors: its main one, as strong as it can be read, and what there's most of next to that. Where there's
/// nothing else, it's a deeper shade of the first.
pub fn dynamic(m: Option<&Mood>, light: bool) -> [Color; 2] {
    let first = accent_from_cover(m.and_then(|m| m.main), light);
    let plain = |l: f32| {
        let l = if light { l.clamp(0.17, 0.62) } else { l.clamp(0.55, 0.925) };
        Color::rgb(l, l, l * 0.985)
    };
    let second = match m.map_or(Second::None, |m| m.second) {
        Second::Color(c) => readable(c, light),
        Second::Plain(l) => plain(l),
        Second::None => match to_hsl(first) {
            (h, s, _) if s >= 0.18 => from_hsl(h, s * 0.75, if light { 0.58 } else { 0.5 }),
            _ => plain(0.5),
        },
    };
    [first, second]
}

/// Halftone's wash behind a page: the cover in one color, fading out down the page.
pub fn wash(m: Option<&Mood>, accent: Color, light: bool) -> Pixels {
    const N: usize = 64;
    let (hue, sat, _) = to_hsl(accent);
    let take = taking();
    let sat = (sat * 0.4).clamp(0.0, 0.42) * (0.4 + 0.6 * take.colorful) + 0.18 * (take.colorful - 1.0).max(0.0) * sat;
    let mut data = Vec::with_capacity(N * N * 4);
    for i in 0..N * N {
        let (x, y) = ((i % N) as f32 / N as f32, (i / N) as f32 / N as f32);
        // Always some light from the top right, so a black cover doesn't leave the page black.
        let glow = (1.0 - 1.5 * ((x - 0.72).powi(2) + (y - 0.12).powi(2)).sqrt()).clamp(0.0, 1.0);
        let lum = m.map(|m| {
            let (w, h) = m.side;
            // Blurred here: the dots of a sharp picture would show.
            let k = (((y * h as f32) as usize).min(h - 1) * w + ((x * w as f32) as usize).min(w - 1)) * 4;
            let d = &m.blur.data[k..k + 3];
            let l = (0.114 * d[0] as f32 + 0.587 * d[1] as f32 + 0.299 * d[2] as f32) / 255.0;
            if light { 1.0 - l } else { l }
        });
        let lum = lum.map_or(0.8 * glow, |l| 0.75 * l + 0.25 * glow);
        let fade = 1.0 - ((i / N) as f32 / (N - 1) as f32 - 0.04).clamp(0.0, 0.62) / 0.62;
        let a = fade * fade * (3.0 - 2.0 * fade) * 0.88;
        let c = if light { from_hsl(hue, (sat * 1.7).min(1.0), 0.965 - 0.3 * lum) } else { from_hsl(hue, sat, 0.05 + 0.33 * lum * (1.0 + 0.6 * take.bright)) };
        data.extend([c.b * a, c.g * a, c.r * a, a].map(|v| (v * 255.0) as u8));
    }
    Pixels { data, w: N as u32, h: N as u32 }
}

/// A mix's cover: a picture as dots, in one color.
pub fn dots(p: &Pixels, hue: Option<f32>) -> Pixels {
    const SIDE: usize = 400;
    const CELL: usize = 10;
    let (w, h) = (p.w as usize, p.h as usize);
    let grey = greys(p);
    let (hue, sat) = match (hue, main_color(p)) {
        (Some(h), _) => (h, 0.78),
        (None, Some((c, much))) => (to_hsl(c).0, 0.72 * much),
        _ => (0.0, 0.0),
    };
    let (ground, ink) = (from_hsl(hue, sat, 0.17), from_hsl(hue, sat, 0.62));
    let mut data = vec![0u8; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (cx, cy) = (x / CELL, y / CELL);
            let n = SIDE / CELL;
            let lum = grey[(cy * h / n) * w + cx * w / n];
            let (dx, dy) = ((x % CELL) as f32 + 0.5 - CELL as f32 / 2.0, (y % CELL) as f32 + 0.5 - CELL as f32 / 2.0);
            let radius = CELL as f32 * (0.12 + 0.41 * lum);
            let cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            // Darker towards the bottom, where the name is.
            let down = 1.0 - 0.55 * ((y as f32 / SIDE as f32 - 0.45) / 0.55).clamp(0.0, 1.0);
            let c = ground.mix(from_hsl(hue, sat, 0.3 + 0.36 * lum).mix(ink, 0.3), cover);
            let i = (y * SIDE + x) * 4;
            data[i..i + 4].copy_from_slice(&[c.b * down, c.g * down, c.r * down, 1.0].map(|v| (v * 255.0) as u8));
        }
    }
    Pixels { data, w: SIDE as u32, h: SIDE as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_without_color_stay_grey() {
        let plain = |c: [u8; 3]| mood(Pixels { data: [c[2], c[1], c[0], 255].repeat(24 * 24), w: 24, h: 24 }).main;
        for c in [[0, 0, 0], [6, 6, 6], [128, 128, 128], [255, 255, 255], [9, 7, 7]] {
            assert!(hue_of(plain(c)) < 0.0, "{c:?} became {}", hue_of(plain(c)));
        }
        assert_eq!(hue_of(None), -1.0); // nothing plays
        assert_eq!(hue_of(plain([200, 20, 20])), 0.0); // and red stays red
        assert!((hue_of(plain([30, 60, 200])) - 229.0).abs() < 3.0);
    }

    /// A cover that's mostly dark blue, with some light yellow and a little red.
    fn three() -> Pixels {
        let px = |i: usize| match i % 24 {
            0..=15 => [90u8, 40, 20, 255],
            16..=21 => [120, 220, 240, 255],
            _ => [20, 20, 235, 255],
        };
        Pixels { data: (0..24 * 24).flat_map(px).collect(), w: 24, h: 24 }
    }

    #[test]
    fn it_takes_the_color_thats_wanted() {
        let hue = |which| to_hsl(mood_as(three(), Taking { which, colorful: 1.0, bright: 0.0 }).main.unwrap().0).0;
        assert!((200.0..240.0).contains(&hue(Which::Deep)), "{}", hue(Which::Deep));
        assert!((40.0..60.0).contains(&hue(Which::Bright)), "{}", hue(Which::Bright));
        assert!(hue(Which::Vivid) < 10.0 || hue(Which::Vivid) > 350.0, "{}", hue(Which::Vivid));
        let as_it_is = mood_as(three(), Taking { which: Which::Most, colorful: 1.0, bright: 0.0 });
        let of = |colorful, bright| mood_as(three(), Taking { which: Which::Most, colorful, bright });
        let sat = |m: &Mood| to_hsl(m.c).1;
        let lum = |m: &Mood| to_hsl(m.c).2;
        assert!(sat(&of(1.8, 0.0)) > sat(&as_it_is) && sat(&of(0.2, 0.0)) < sat(&as_it_is) * 0.4);
        assert!(lum(&of(1.0, 0.8)) > lum(&as_it_is) * 1.2 && lum(&of(1.0, -0.8)) < lum(&as_it_is) * 0.7);
        assert_eq!(to_hsl(of(0.0, 0.0).c).1, 0.0);
    }

    #[test]
    fn hsv_there_and_back() {
        for c in ["#DFF5CB", "#FF7A6B", "#0A2410", "#000000", "#F2F2F0", "#1030F0"] {
            assert_eq!(hex_of(from_hsv(to_hsv(parse_color(c).unwrap()))), c);
        }
    }

    #[test]
    fn hsl_there_and_back() {
        for c in [0xFF3A2A8C, 0xFFFF0000, 0xFF10D080, 0xFF777777, 0xFFDFF5CB] {
            let c = Color::hex(c);
            let (h, s, l) = to_hsl(c);
            let d = from_hsl(h, s, l);
            assert!((c.r - d.r).abs() + (c.g - d.g).abs() + (c.b - d.b).abs() < 0.01, "{c:?} {d:?}");
        }
    }

    #[test]
    fn main_color_is_one_that_is_there() {
        // Red and blue average to a purple that isn't in the picture.
        let p = Pixels { data: (0..100).flat_map(|i| if i < 60 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect(), w: 10, h: 10 };
        let (c, much) = main_color(&p).unwrap();
        assert!(c.r > 0.9 && c.b < 0.1 && much > 0.99);
        assert!(main_color(&Pixels { data: [90, 90, 90, 255].repeat(100), w: 10, h: 10 }).is_none());
    }

    /// 60 by 60: one color, with bars of another across most of it.
    fn cover(ground: [u8; 3], bars: [u8; 3], rows: &[usize]) -> Pixels {
        let data = (0..3600).flat_map(|i| {
            let c = if rows.contains(&(i / 60)) && (8..52).contains(&(i % 60)) { bars } else { ground };
            [c[2], c[1], c[0], 255]
        }).collect();
        Pixels { data, w: 60, h: 60 }
    }

    #[test]
    fn a_picked_color_or_the_covers() {
        let (auto, own, cover) = (Color::rgb(0.5, 0.5, 0.5), Color::hex(0xFFFF8800), [Color::rgb(1.0, 0.0, 0.0), Color::rgb(0.0, 0.0, 1.0)]);
        let hex = |v: &str| hex_of(picked(v, auto, &cover));
        for (v, c) in [("", auto), ("junk", auto), ("#nonsense", auto), ("#FF8800", own), ("dynamic1", cover[0]), ("dynamic2", cover[1]), ("dynamic1#FF8800", cover[0]), ("dynamic2#FF8800", cover[1])] {
            assert_eq!(hex(v), hex_of(c), "{v}");
        }
        // The one of their own waits behind the cover's.
        assert_eq!((own_color("dynamic2#FF8800"), own_color("dynamic2"), own_color("#FF8800")), (Some("#FF8800"), None, Some("#FF8800")));
        assert!(untouched("") && !untouched("dynamic1") && !untouched("#FF8800"));
    }

    #[test]
    fn the_second_color_is_in_the_cover_too() {
        let (red, white, black, blue) = ([214, 30, 40], [255; 3], [6; 3], [40, 80, 220]);
        let is_red = |c: Color| { let h = to_hsl(c).0; c.r - c.g.max(c.b) > 0.2 && (h < 15.0 || h > 345.0) };
        let is_plain = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) < 0.06;
        let of = |ground, bars, rows: std::ops::Range<usize>| mood(cover(ground, bars, &rows.collect::<Vec<_>>()));
        for light in [false, true] {
            let two = |m: &Mood| dynamic(Some(m), light);
            // Red with white is red and white, whichever there's more of; it was red and yellow once.
            let [a, b] = two(&of(red, white, 20..40));
            assert!(is_red(a) && is_plain(b) && (light || b.g > 0.9), "{a:?} {b:?}");
            let [a, b] = two(&of(white, red, 20..40));
            assert!(is_plain(a) && is_red(b), "{a:?} {b:?}");
            // With blue, it's that. Black can't be seen on black: then it's a deeper red, as on one that's all red.
            assert!(to_hsl(two(&of(red, blue, 20..40))[1]).0 > 200.0);
            for m in [of(red, black, 20..40), of(red, red, 0..1)] {
                let [a, b] = two(&m);
                assert!(is_red(a) && is_red(b) && (to_hsl(a).2 - to_hsl(b).2).abs() > 0.1, "{a:?} {b:?}");
            }
            // And without any color it's two grays.
            for m in [None, Some(&of(white, black, 20..40))] {
                let [a, b] = dynamic(m, light);
                assert!(is_plain(a) && is_plain(b) && (a.r - b.r).abs() > 0.1, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_little_color_doesnt_make_a_cover() {
        let grey = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
        // White with three thin red stripes is a white cover.
        let white = mood(cover([255; 3], [214, 30, 40], &[22, 23, 29, 30, 36, 37]));
        assert!(white.main.unwrap().1 < 0.15, "{:?}", white.main);
        assert!(grey(accent_from_cover(white.main, false)) < 0.06 && grey(accent_from_cover(white.main, true)) < 0.12);
        // Mostly red is a red one; a bit less than half is only tinted.
        let red = mood(cover([255; 3], [214, 30, 40], &(5..55).collect::<Vec<_>>()));
        let less = main_color(&cover([255; 3], [214, 30, 40], &(10..45).collect::<Vec<_>>())).unwrap().1;
        assert!((0.1..0.6).contains(&less), "{less}");
        assert!(red.main.unwrap().1 > 0.95 && grey(accent_from_cover(red.main, false)) > 0.2);
        // On black, the little there is to see still shows a bit.
        let black = main_color(&cover([8; 3], [220, 30, 40], &[28, 29, 30, 31, 32, 33])).unwrap();
        assert!(black.1 > white.main.unwrap().1 + 0.2, "{black:?}");
        // Like Yeezus: a clear case on white, a disc with a pale rainbow on it, and a red square.
        let disc = |i: usize| {
            let (x, y) = ((i % 60) as f32 - 29.5, (i / 60) as f32 - 29.5);
            if x > 14.0 && x < 28.0 && y.abs() < 7.0 {
                Color::rgb(0.96, 0.11, 0.02)
            } else if x * x + y * y < 400.0 {
                from_hsl(y.atan2(x).to_degrees() + 180.0, 0.75, 0.82)
            } else {
                Color::rgb(0.98, 0.98, 0.98)
            }
        };
        let yeezus = mood(Pixels { data: (0..3600).map(disc).flat_map(|c| [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8)).collect(), w: 60, h: 60 });
        assert!(yeezus.main.is_none_or(|m| m.1 < 0.1), "{:?}", yeezus.main);
        assert!(grey(accent_from_cover(yeezus.main, false)) < 0.06 && grey(yeezus.c) < 0.08);
        // Pale pink all over is pink.
        let pink = main_color(&cover([232, 196, 210], [255; 3], &[10, 11])).unwrap();
        assert!(pink.1 > 0.7 && pink.0.r > pink.0.g, "{pink:?}");
        // A calm blue all over counts more than a loud red line.
        let blue = main_color(&cover([90, 120, 160], [240, 10, 20], &[30, 31])).unwrap().0;
        assert!(blue.b > blue.r, "{blue:?}");
    }
}
