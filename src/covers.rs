// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The covers Yield draws itself: mixes and YouTube's own playlists as dots in one color, and the cards of moods and
//! genres with a picture of each. Only the dots are made here, as big as they're shown; the mark and the letters go
//! over them when they're drawn (screens.rs), so they're always sharp.

use crate::gfx::{Color, Pixels, decode};
use crate::look;
use std::f32::consts::PI;
#[cfg(all(windows, not(feature = "skia")))]
use windows::core::Result;

#[cfg(any(not(windows), feature = "skia"))]
type Result<T> = std::result::Result<T, String>;

/// Dots per side of a cover.
const DOTS: usize = 36;
const COLUMNS: usize = 48;
const ROWS: usize = 30;
/// How much finer a genre's picture is drawn than its dots.
const FINE: usize = 8;

/// A picture boiled down to one brightness per dot, and its main hue.
pub struct Picture {
    light: Vec<f32>,
    pub hue: Option<f32>,
}

impl Picture {
    /// None if it's one flat color: nothing to draw.
    pub fn from(bytes: &[u8]) -> Option<Picture> {
        let p = decode(bytes, (DOTS * 6) as u32)?;
        let (w, h) = (p.w as usize, p.h as usize);
        let side = w.min(h);
        // The middle, a little above center in a tall photo: that's where faces are.
        let (x0, y0) = ((w - side) / 2, (h - side) / 4);
        let mut light = Vec::with_capacity(DOTS * DOTS);
        for y in 0..DOTS {
            for x in 0..DOTS {
                let (ax, ay) = (x0 + x * side / DOTS, y0 + y * side / DOTS);
                let (bx, by) = ((x0 + (x + 1) * side / DOTS).max(ax + 1), (y0 + (y + 1) * side / DOTS).max(ay + 1));
                let mut sum = 0.0;
                for j in ay..by {
                    for i in ax..bx {
                        let k = (j * w + i) * 4;
                        sum += 0.114 * p.data[k] as f32 + 0.587 * p.data[k + 1] as f32 + 0.299 * p.data[k + 2] as f32;
                    }
                }
                light.push(sum / ((bx - ax) * (by - ay)) as f32 / 255.0);
            }
        }
        let mut sorted = light.clone();
        sorted.sort_by(f32::total_cmp);
        let (lo, hi) = (sorted[sorted.len() * 3 / 100], sorted[sorted.len() * 97 / 100]);
        if hi - lo < 0.05 {
            return None;
        }
        light.iter_mut().for_each(|l| *l = ((*l - lo) / (hi - lo)).clamp(0.0, 1.0));
        Some(Picture { light, hue: look::main_color(&p).filter(|c| c.1 > 0.3).map(|c| look::to_hsl(c.0).0) })
    }

    fn glow() -> Picture {
        Self::made(|u, v| 0.85 - 1.7 * ((u - 0.5).powi(2) + (v - 0.4).powi(2)).sqrt())
    }

    fn made(f: impl Fn(f32, f32) -> f32) -> Picture {
        let at = |i: usize| ((i % DOTS) as f32 + 0.5, (i / DOTS) as f32 + 0.5);
        Picture { light: (0..DOTS * DOTS).map(at).map(|(x, y)| f(x / DOTS as f32, y / DOTS as f32).clamp(0.04, 1.0)).collect(), hue: None }
    }

    /// Something abstract, the same every time for the same seed.
    fn pattern(kind: u8, seed: &[u8; 20]) -> Picture {
        let s = |i: usize| seed[i % 20] as f32 / 255.0;
        let (cx, cy, turn) = (0.25 + 0.5 * s(4), 0.18 + 0.3 * s(5), s(6) * 2.0 * PI);
        let away = move |x: f32, y: f32| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        match kind {
            // rings spreading from a point
            0 => Self::made(|x, y| (0.5 + 0.5 * (away(x, y) * (20.0 + 14.0 * s(7)) - turn).sin()) * (1.05 - 0.6 * away(x, y))),
            // rolling waves
            1 => Self::made(|x, y| 0.5 + 0.5 * (y * (13.0 + 8.0 * s(7)) + (x * (4.0 + 4.0 * s(8)) + turn).sin() * 1.7).sin()),
            // a sun behind bands that get wider on the way down
            2 => Self::made(|x, y| {
                if away(x, y) >= 0.24 + 0.08 * s(7) {
                    0.22 - 0.2 * y
                } else if y > cy && (y * y * 150.0).sin() > 0.35 {
                    0.16
                } else {
                    1.0 - 0.55 * (y - cy + 0.3)
                }
            }),
            // a spiral
            3 => Self::made(|x, y| 0.5 + 0.5 * ((y - cy).atan2(x - cx) * (2 + seed[7] % 3) as f32 + away(x, y) * 15.0 + turn).sin()),
            // drops melting into each other
            4 => Self::made(|x, y| {
                let sum: f32 = (0..5).map(|i| 0.013 / ((x - s(8 + 2 * i)).powi(2) + (y - 0.8 * s(9 + 2 * i)).powi(2) + 0.004)).sum();
                if sum < 0.55 { sum * 0.35 } else { 0.35 + 0.4 * sum.min(1.6) }
            }),
            // hills under a moon
            5 => Self::made(|x, y| {
                if away(x, y) < 0.13 {
                    return 1.0;
                }
                let above = (0..3).find(|i| y <= 0.42 + 0.14 * *i as f32 + 0.09 * (x * (5.0 + 3.0 * s(7 + i)) + 6.0 * s(10 + i)).sin());
                match above {
                    Some(0) => 0.10,
                    Some(i) => 0.30 + 0.2 * i as f32,
                    None => 0.9,
                }
            }),
            // a chart: bars
            _ => Self::made(|x, y| {
                let bar = (x * 7.0) as usize;
                let tall = 0.25 + 0.09 * bar as f32 + 0.2 * s(8 + bar);
                if x * 7.0 - bar as f32 > 0.78 { 0.06 } else if 1.0 - y < tall + 0.15 { 0.55 + 0.45 * (1.0 - y) } else { 0.10 }
            }),
        }
    }
}

/// The background and its dots, pixel by pixel. `dim` fades the dots and `shade` darkens everything, by where.
#[allow(clippy::too_many_arguments)]
fn dots(light: &[f32], columns: usize, rows: usize, width: usize, hue: f32, dim: impl Fn(f32, f32) -> f32, shade: impl Fn(f32, f32) -> f32) -> Pixels {
    let grey = hue < 0.0;
    let tone = |s: f32, l: f32| look::from_hsl(hue.max(0.0), if grey { 0.0 } else { s }, l);
    let cell = width as f32 / columns as f32;
    let height = (cell * rows as f32).round() as usize;
    let cells: Vec<(f32, f32, f32, Color)> = (0..rows * columns).map(|i| {
        let lum = light[i];
        let (u, v) = (((i % columns) as f32 + 0.5) / columns as f32, ((i / columns) as f32 + 0.5) / rows as f32);
        let color = tone(0.62 + 0.2 * lum, if grey { 0.28 + 0.42 * lum } else { 0.30 + 0.35 * lum });
        (cell * 0.5 * (0.30 + 0.64 * lum.sqrt()), dim(u, v) * (0.45 + 0.55 * lum), shade(u, v), color)
    }).collect();
    let (top, bottom, deep) = (tone(0.72, if grey { 0.16 } else { 0.22 }), tone(0.78, if grey { 0.07 } else { 0.12 }), tone(0.8, 0.06));
    let mut data = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let back = top.mix(bottom, (y as f32 + 0.5) / height as f32);
        let row = ((y as f32 / cell) as usize).min(rows - 1);
        let dy = y as f32 + 0.5 - (row as f32 + 0.5) * cell;
        for x in 0..width {
            let column = ((x as f32 / cell) as usize).min(columns - 1);
            let dx = x as f32 + 0.5 - (column as f32 + 0.5) * cell;
            let (radius, alpha, dark, color) = cells[row * columns + column];
            let on = alpha * (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let c = back.mix(color, on).mix(deep, dark);
            data.extend([c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8));
        }
    }
    Pixels { data, w: width as u32, h: height as u32 }
}

/// A mix's cover: a picture as dots. The dots step back behind the letters, and it's a little deeper under them.
pub fn mix(picture: Option<&Picture>, hue: f32, size: u32) -> Pixels {
    let glow;
    let p = match picture {
        Some(p) => p,
        None => {
            glow = Picture::glow();
            &glow
        }
    };
    dots(&p.light, DOTS, DOTS, size.max(252) as usize, hue, |_, v| 1.0 - 0.62 * ((v - 0.6) / 0.25).clamp(0.0, 1.0), |_, v| 0.55 * ((v - 0.5) / 0.5).clamp(0.0, 1.0))
}

/// Any picture as dots in one color: `f` is how bright it is where.
pub fn dotted(f: impl Fn(f32, f32) -> f32, hue: f32, size: u32) -> Pixels {
    mix(Some(&Picture::made(f)), hue, size)
}

/// A cover for a playlist made by YouTube itself: a pattern of its own, always the same one.
pub fn list(id: &str, chart: bool, size: u32) -> Pixels {
    let seed = sha1(id.as_bytes());
    let hue = ((seed[2] as u32 * 256 + seed[3] as u32) % 360) as f32;
    mix(Some(&Picture::pattern(if chart { 6 } else { seed[1] % 6 }, &seed)), hue, size)
}

/// The hues for pictures without a color of their own, and when two would look the same.
const HUES: [f32; 12] = [198.0, 52.0, 232.0, 342.0, 152.0, 28.0, 276.0, 8.0, 96.0, 310.0, 176.0, 72.0];

/// The picture's own hue if nothing near it is taken yet, else the next free one. Below 0 is grey.
pub fn pick_hue(p: Option<&Picture>, used: &mut Vec<f32>) -> f32 {
    let free = |h: f32, used: &[f32]| used.iter().all(|u| *u < 0.0 || ((h - u + 540.0).rem_euclid(360.0) - 180.0).abs() >= 24.0);
    let own = p.and_then(|p| p.hue);
    let pick = match own {
        Some(h) if free(h, used) => h,
        None if p.is_some() && !used.contains(&-1.0) => -1.0, // one black and white cover per page
        _ => HUES.into_iter().find(|h| free(*h, used)).unwrap_or(HUES[used.len() % HUES.len()]),
    };
    used.push(pick);
    pick
}

// ---------------------------------------------------------------- moods and genres

/// Words a name may contain, its picture, and its hue (below 0 is grey). The first match wins.
const GENRES: &[(&[&str], &str, f32)] = &[
    (&["chill", "relax"], "\u{1F30A}", 180.0),
    (&["christmas", "holiday"], "\u{1F384}", 135.0),
    (&["commute", "travel", "road trip", "drive"], "\u{1F697}", 208.0),
    (&["energize", "energy", "boost"], "\u{26A1}", 48.0),
    (&["feel good", "happy"], "\u{1F31E}", 24.0),
    (&["focus", "study"], "\u{1F3AF}", 190.0),
    (&["gaming", "game"], "\u{1F3AE}", 268.0),
    (&["halloween"], "\u{1F383}", 30.0),
    (&["hanukkah"], "\u{1F54E}", 222.0),
    (&["party"], "\u{1FAA9}", 312.0),
    (&["romance", "love", "valentine"], "\u{2764}", 345.0),
    (&["sad", "rainy"], "\u{1F327}", 214.0),
    (&["sleep", "bedtime"], "\u{1F319}", 246.0),
    (&["workout", "fitness"], "\u{1F3CB}", 8.0),
    (&["summer", "beach"], "\u{1F3D6}", 42.0),
    (&["pride"], "\u{1F308}", 300.0),
    (&["new year"], "\u{1F386}", 265.0),
    (&["thanksgiving"], "\u{1F983}", 26.0),
    (&["african", "afro"], "\u{1FA98}", 32.0),
    (&["arabic"], "star", 162.0),
    (&["bollywood", "indian", "desi"], "\u{1FAB7}", 328.0),
    (&["blues"], "\u{1F3B8}", 226.0),
    (&["brazil", "samba"], "\u{1F99C}", 112.0),
    (&["christian", "gospel"], "\u{1F54A}", 204.0),
    (&["classical"], "\u{1F3BB}", 36.0),
    (&["country", "americana"], "\u{1F40E}", 20.0),
    (&["dance", "electronic", "edm", "house"], "\u{1F39B}", 286.0),
    (&["decades", "0s"], "\u{1F4FC}", 302.0),
    (&["family", "kids", "children"], "\u{1F9F8}", 40.0),
    (&["folk", "acoustic"], "\u{1FA95}", 84.0),
    (&["franco", "french"], "\u{1F5FC}", 232.0),
    (&["hip-hop", "hip hop", "rap"], "\u{1F3A4}", 14.0),
    (&["indie", "alternative"], "\u{1F4FB}", 172.0),
    (&["j-pop", "japan", "anime"], "\u{1F338}", 338.0),
    (&["k-pop", "korea"], "\u{1FAF0}", 290.0),
    (&["jazz"], "\u{1F3B7}", 256.0),
    (&["latin", "reggaeton", "salsa"], "\u{1FA87}", 4.0),
    (&["mando", "canto", "c-pop"], "\u{1F3EE}", 0.0),
    (&["metal"], "\u{1F480}", -1.0),
    (&["r&b", "soul"], "\u{1F399}", 274.0),
    (&["reggae", "caribbean"], "\u{1F334}", 122.0),
    (&["rock", "punk"], "\u{1F918}", 356.0),
    (&["songwriter", "producer"], "\u{1F3B9}", 196.0),
    (&["soundtrack", "musical", "film"], "\u{1F3AD}", 50.0),
    (&["pop"], "\u{1F388}", 320.0),
    (&["new release"], "\u{1F680}", 200.0),
    (&["chart"], "\u{1F451}", 46.0),
    (&["podcast"], "\u{1F399}", 150.0),
];

/// `dotted`: drawn in dots, else in plain colors. `icons`: with a picture of the genre. `own`: this hue instead of the genre's.
pub fn genre(title: &str, width: u32, dotted: bool, icons: bool, own: Option<f32>) -> Option<Pixels> {
    let name = title.to_lowercase();
    let (picture, hue) = GENRES.iter().find(|g| g.0.iter().any(|w| name.contains(w))).map_or_else(
        // One it doesn't know: a record, in a color of its own.
        || ("\u{1F4BF}", (name.encode_utf16().fold(17u32, |h, c| (h * 31 + c as u32) & 0xFFFF) % 360) as f32),
        |g| (g.1, g.2),
    );
    let hue = own.unwrap_or(hue);
    if !dotted {
        return plain(if icons { Some(picture_lines(picture).ok()?) } else { None }, width.max(336) as usize, hue);
    }
    let light = if icons { picture_light(picture).ok()? } else { vec![0.0; COLUMNS * ROWS] };
    let part = |v: f32, from: f32, over: f32| ((v - from) / over).clamp(0.0, 1.0);
    // The dots step back behind the letters, less so under the picture on the right.
    Some(dots(&light, COLUMNS, ROWS, width.max(336) as usize, hue, |u, v| 1.0 - 0.5 * part(v, 0.5, 0.3) * (1.0 - 0.65 * part(u, 0.5, 0.3)), |u, v| 0.6 * part(v, 0.4, 0.6) * (1.0 - 0.45 * part(u, 0.45, 0.4))))
}

/// A card in plain colors: its picture as bright lines over a softer inside.
fn plain(picture: Option<(Vec<f32>, Vec<bool>)>, width: usize, hue: f32) -> Option<Pixels> {
    const W: usize = COLUMNS * FINE;
    const H: usize = ROWS * FINE;
    let grey = hue < 0.0;
    let tone = |s: f32, l: f32| look::from_hsl(hue.max(0.0), if grey { 0.0 } else { s }, l);
    let (top, bottom, ink) = (tone(0.58, 0.34), tone(0.64, 0.17), tone(0.72, 0.84));
    let height = width * ROWS / COLUMNS;
    let mut data = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = ((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
            let mut c = top.mix(bottom, (0.35 * u + 0.65 * v).clamp(0.0, 1.0));
            if let Some((line, outside)) = &picture {
                // Between the four points around it, so it's smooth at any size.
                let (fx, fy) = ((u * W as f32 - 0.5).max(0.0), (v * H as f32 - 0.5).max(0.0));
                let (x0, y0) = ((fx as usize).min(W - 2), (fy as usize).min(H - 2));
                let (dx, dy) = ((fx - x0 as f32).min(1.0), (fy - y0 as f32).min(1.0));
                let at = |x: usize, y: usize| { let i = y * W + x; line[i].max(if outside[i] { 0.0 } else { 0.30 }) };
                let l = (at(x0, y0) * (1.0 - dx) + at(x0 + 1, y0) * dx) * (1.0 - dy) + (at(x0, y0 + 1) * (1.0 - dx) + at(x0 + 1, y0 + 1) * dx) * dy;
                let far = ((u - 0.71).powi(2) + ((v - 0.44) * 0.62).powi(2)) / 0.06;
                c = c.mix(ink, 0.10 * (-far).exp());
                // It steps back behind the name.
                c = c.mix(ink, 0.62 * l * (1.0 - 0.55 * ((v - 0.55) / 0.4).clamp(0.0, 1.0)));
            }
            data.extend([c.b, c.g, c.r, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    Some(Pixels { data, w: width as u32, h: height as u32 })
}

/// How bright each dot of a card is: the picture's lines bright, its inside half bright, with a soft glow behind it.
/// Drawn by the processor, on whichever thread asks: no second graphics device for a few small pictures.
fn picture_light(picture: &str) -> Result<Vec<f32>> {
    const W: usize = COLUMNS * FINE;
    let (at_x, at_y) = (0.71f32, 0.44f32);
    let (line, outside) = picture_lines(picture)?;
    Ok((0..ROWS * COLUMNS).map(|i| {
        let (x, y) = (i % COLUMNS, i / COLUMNS);
        let sum: f32 = (0..FINE * FINE).map(|k| (y * FINE + k / FINE) * W + x * FINE + k % FINE).map(|k| line[k].max(if outside[k] { 0.0 } else { 0.384 })).sum();
        let (dx, dy) = ((x as f32 + 0.5) / COLUMNS as f32 - at_x, ((y as f32 + 0.5) / ROWS as f32 - at_y) * 0.62);
        (0.03 + 0.17 * (-(dx * dx + dy * dy) / 0.09).exp() + sum / (FINE * FINE) as f32).clamp(0.0, 1.0)
    }).collect())
}

/// A genre's picture, small: how bright its lines are, and what lies outside of it.
fn picture_lines(picture: &str) -> Result<(Vec<f32>, Vec<bool>)> {
    const W: usize = COLUMNS * FINE;
    const H: usize = ROWS * FINE;
    let line = drawn(picture, W, H, (0.71, 0.44))?;
    // What can't be reached from the edge is inside the picture.
    let mut outside = vec![false; W * H];
    let mut next: Vec<usize> = (0..W).flat_map(|x| [x, (H - 1) * W + x]).chain((0..H).flat_map(|y| [y * W, y * W + W - 1])).collect();
    while let Some(i) = next.pop() {
        if outside[i] || line[i] > 0.5 {
            continue;
        }
        outside[i] = true;
        let (x, y) = (i % W, i / W);
        next.extend([(x > 0).then(|| i - 1), (x + 1 < W).then_some(i + 1), (y > 0).then(|| i - W), (y + 1 < H).then_some(i + W)].into_iter().flatten());
    }
    Ok((line, outside))
}

/// A genre's picture in white on black, turned a little, in its corner: how bright each of the `W` by `H` points is.
#[cfg(all(windows, not(feature = "skia")))]
#[allow(non_snake_case)]
fn drawn(picture: &str, W: usize, H: usize, (at_x, at_y): (f32, f32)) -> Result<Vec<f32>> {
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    use windows::core::w;
    use windows_numerics::{Matrix3x2, Vector2};
    let mut px = vec![0u8; W * H * 4];
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = wic.CreateBitmap(W as u32, H as u32, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)?;
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let target = factory.CreateWicBitmapRenderTarget(&bitmap, &props)?;
        let color = |v: f32| D2D1_COLOR_F { r: v, g: v, b: v, a: 1.0 };
        let white = target.CreateSolidColorBrush(&color(1.0), None)?;
        target.BeginDraw();
        target.Clear(Some(&color(0.0)));
        // Turned a little, in its corner, as big as fits.
        let place = |w: f32, h: f32, mx: f32, my: f32| {
            let k = (H as f32 * 0.82 / h).min(W as f32 * 0.56 / w);
            let (sin, cos) = (-7f32).to_radians().sin_cos();
            let (a, b, c, d) = (k * cos, k * sin, -k * sin, k * cos);
            Matrix3x2 { m11: a, m12: b, m21: c, m22: d, m31: W as f32 * at_x - mx * a - my * c, m32: H as f32 * at_y - mx * b - my * d }
        };
        if picture == "star" {
            let black = target.CreateSolidColorBrush(&color(0.0), None)?;
            let m = place(141.4, 141.4, 0.0, 0.0);
            let eighth = std::f32::consts::FRAC_1_SQRT_2;
            let turned = Matrix3x2 { m11: (m.m11 + m.m21) * eighth, m12: (m.m12 + m.m22) * eighth, m21: (m.m21 - m.m11) * eighth, m22: (m.m22 - m.m12) * eighth, ..m };
            for (r, brush) in [(50.0, &white), (41.0, &black), (26.0, &white), (19.0, &black)] {
                for m in [m, turned] {
                    target.SetTransform(&m);
                    target.FillRectangle(&D2D_RECT_F { left: -r, top: -r, right: r, bottom: r }, brush);
                }
            }
            target.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x: 0.0, y: 0.0 }, radiusX: 8.0, radiusY: 8.0 }, &white);
        } else {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let format = write.CreateTextFormat(w!("Segoe UI Emoji"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 100.0, w!("en-us"))?;
            let chars: Vec<u16> = picture.encode_utf16().collect();
            let layout = write.CreateTextLayout(&chars, &format, 1000.0, 1000.0)?;
            // The ink, not the box around it.
            let o = layout.GetOverhangMetrics()?;
            let (l, t, r, b) = (-o.left, -o.top, 1000.0 + o.right, 1000.0 + o.bottom);
            target.SetTransform(&place((r - l).max(1.0), (b - t).max(1.0), (l + r) / 2.0, (t + b) / 2.0));
            target.DrawTextLayout(Vector2 { x: 0.0, y: 0.0 }, &layout, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        target.EndDraw(None, None)?;
        bitmap.CopyPixels(std::ptr::null(), (W * 4) as u32, &mut px)?;
    }
    Ok(px.chunks_exact(4).map(|p| p[0] as f32 / 255.0).collect())
}

#[cfg(any(not(windows), feature = "skia"))]
fn drawn(picture: &str, w: usize, h: usize, at: (f32, f32)) -> Result<Vec<f32>> {
    crate::gfx::genre_picture(picture, w, h, at).ok_or_else(|| "no picture".into())
}

/// Breaks a title into lines, whichever way lets the letters be biggest.
pub fn break_lines(title: &str, most: usize, size: impl Fn(&[String]) -> f32) -> Vec<String> {
    let title = title.to_uppercase().replace("& ", "&\u{a0}");
    let words: Vec<&str> = title.split(' ').filter(|w| !w.is_empty()).take(7).collect();
    let mut best = (0.0, vec![words.join(" ")]);
    for breaks in 0..1u32 << words.len().saturating_sub(1) {
        let mut lines = vec![words.first().copied().unwrap_or("").to_string()];
        for (i, w) in words.iter().enumerate().skip(1) {
            if breaks >> (i - 1) & 1 == 1 { lines.push(w.to_string()) } else { *lines.last_mut().unwrap() += &format!(" {w}") }
        }
        if lines.len() <= most {
            let s = size(&lines);
            if s > best.0 + 0.5 {
                best = (s, lines);
            }
        }
    }
    best.1
}

pub fn longest(lines: &[String]) -> f32 {
    lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32
}

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut all = data.to_vec();
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend((data.len() as u64 * 8).to_be_bytes());
    for block in all.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => (b & c | !b & d, 0x5A827999),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => (b & c | b & d | c & d, 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    out.chunks_exact_mut(4).zip(h).for_each(|(o, h)| o.copy_from_slice(&h.to_be_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_is_sha1() {
        let hex = |d: &[u8]| sha1(d).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(&[b'a'; 119]), "ee971065aaa017e0632a8ca6c77bb3bf8b1dfc56");
    }

    #[test]
    fn hues_stay_apart() {
        let mut used = Vec::new();
        for _ in 0..9 {
            pick_hue(None, &mut used);
        }
        for (i, a) in used.iter().enumerate() {
            for b in &used[..i] {
                assert!(((a - b + 540.0f32).rem_euclid(360.0) - 180.0).abs() >= 20.0, "{used:?}");
            }
        }
    }

    #[test]
    fn genres_have_pictures() {
        for name in ["Chill", "Arabic", "Hip-Hop", "Something new"] {
            let light = picture_light(GENRES.iter().find(|g| g.0.iter().any(|w| name.to_lowercase().contains(w))).map_or("\u{1F4BF}", |g| g.1)).unwrap();
            let bright = light.iter().filter(|l| **l > 0.5).count();
            assert!(bright > 30 && bright < 900, "{name}: {bright} bright dots");
        }
    }

    #[test]
    fn titles_break_where_letters_are_biggest() {
        let size = |l: &[String]| (760.0 / longest(l)).min(420.0 / l.len() as f32).min(128.0);
        assert_eq!(break_lines("Today's Biggest Hits", 4, size), ["TODAY'S", "BIGGEST", "HITS"]);
    }
}
