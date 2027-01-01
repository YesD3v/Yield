// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Drawing without Direct2D: the same calls as in `gfx.rs`, done by Skia. On the graphics card where there's a window,
//! by the processor for test pictures. Sizes are in points (1/96 inch): the screen's scale is taken care of here.

#[path = "text.rs"]
mod text;

use crate::icons::{Icon, Part};
use crate::space::Seen;
use skia_safe::canvas::SaveLayerRec;
use skia_safe::gpu::{self, Budgeted, DirectContext, Mipmapped};
use skia_safe::gradient::{Colors, Gradient, Interpolation, shaders};
use skia_safe::{self as sk, AlphaType, BlendMode, Canvas, Color4f, ColorType, CubicResampler, FilterMode, ImageInfo, MipmapMode, Paint, PaintStyle, Path, PathBuilder, PathFillType, RRect, SamplingOptions, Shader, TileMode, image_filters};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

pub use crate::basics::*;
use text::Fonts;
pub use text::Laid;

type Result<T> = std::result::Result<T, String>;

/// A picture, on the graphics card if there is one.
#[derive(Clone)]
pub struct Image {
    image: sk::Image,
    pub w: f32,
    pub h: f32,
}

/// A shape made of closed lines.
pub struct Outline(Path);

/// How drawings get onto a window.
pub trait Screen {
    /// What to draw on, this large. None if the window can't be reached.
    fn target(&mut self, card: &Device, w: u32, h: u32) -> Option<sk::Surface>;
    /// Drawing is done: it's shown. False if the graphics card was lost.
    fn show(&mut self, card: &Device) -> bool;
}

/// What a window is drawn on.
pub struct Surface(Box<dyn Screen>);

#[cfg(windows)]
impl Surface {
    /// (Every frame is a whole one here.)
    pub fn forget(&mut self) {}
}

/// What does the drawing: the graphics card, or nothing (then it's the processor).
pub struct Device {
    pub card: Option<RefCell<DirectContext>>,
    /// Kept for as long as anything is drawn with it.
    _keep: Box<dyn std::any::Any>,
    number: usize,
}

thread_local! {
    /// How to get at the graphics card, once there's a window system to ask.
    static CARD: RefCell<Option<Box<dyn Fn() -> Option<(DirectContext, Box<dyn std::any::Any>)>>>> = const { RefCell::new(None) };
}

/// From here on, drawing is done by what `make` gives.
#[cfg_attr(windows, allow(dead_code))]
pub fn draw_with(make: impl Fn() -> Option<(DirectContext, Box<dyn std::any::Any>)> + 'static) {
    CARD.with(|c| *c.borrow_mut() = Some(Box::new(make)));
}

impl Device {
    fn new() -> Device {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match CARD.with(|c| c.borrow().as_ref().and_then(|make| make())) {
            Some((mut card, keep)) => {
                card.set_resource_cache_limit(48 << 20);
                Device { card: Some(RefCell::new(card)), _keep: keep, number }
            }
            None => Device { card: None, _keep: Box::new(()), number },
        }
    }

    /// Something to draw on that isn't a window.
    fn sheet(&self, w: u32, h: u32) -> Option<sk::Surface> {
        let info = ImageInfo::new((w.max(1) as i32, h.max(1) as i32), if self.card.is_some() { ColorType::RGBA8888 } else { ColorType::BGRA8888 }, AlphaType::Premul, None);
        match &self.card {
            Some(c) => gpu::surfaces::render_target(&mut c.borrow_mut(), Budgeted::Yes, &info, None, gpu::SurfaceOrigin::TopLeft, None, false, false),
            None => sk::surfaces::raster(&info, None, None),
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // (Everything drawn with it goes before the graphics card's own things do.)
        if let Some(c) = &mut self.card {
            c.get_mut().release_resources_and_abandon();
        }
    }
}

/// The graphics, or nothing while there's nothing to draw on: the graphics card's driver takes more memory than all the
/// rest of Yield.
pub struct Card(Option<Gfx>);

impl Card {
    /// False if the graphics card can't be reached right now.
    pub fn wake(&mut self) -> bool {
        if self.0.is_none() {
            self.0 = Gfx::new().ok();
        }
        self.0.is_some()
    }

    pub fn put_away(&mut self) {
        self.0 = None;
    }

    #[cfg(windows)]
    pub fn awake(&self) -> Option<&Gfx> {
        self.0.as_ref()
    }

    /// Nothing moves: what's only kept in case it's needed again goes.
    pub fn calm(&mut self) {
        if let Some(g) = &mut self.0 {
            g.calm();
        }
    }
}

impl From<Gfx> for Card {
    fn from(g: Gfx) -> Card {
        Card(Some(g))
    }
}

impl std::ops::Deref for Card {
    type Target = Gfx;
    fn deref(&self) -> &Gfx {
        self.0.as_ref().expect("graphics")
    }
}

impl std::ops::DerefMut for Card {
    fn deref_mut(&mut self) -> &mut Gfx {
        self.0.as_mut().expect("graphics")
    }
}

/// What has to happen when a part of the drawing is done.
struct Layer {
    /// How many times to go back.
    back: u8,
    /// Its edges fade: where, and how.
    fade: Option<(sk::Rect, Paint)>,
}

pub struct Gfx {
    // (In this order, so what's on the graphics card goes before the card does.)
    scene: Option<sk::Surface>,
    frosted: Option<sk::Image>,
    /// The last frame that needed those two. They're as large as the window: they go when nothing floats over it any more.
    floated: u64,
    behind: Option<sk::Surface>,
    target: RefCell<Option<sk::Surface>>,
    canvas: Cell<*const Canvas>,
    layers: RefCell<Vec<Layer>>,
    shapes: HashMap<*const u8, Path>,
    texts: HashMap<u64, (Rc<Laid>, u64)>,
    kept: HashMap<u64, (Image, Rect, u64)>,
    fonts: Rc<RefCell<Fonts>>,
    dress: Rc<Dress>,
    device: Rc<Device>,
    frame: u64,
    pub scale: f32,
    moves: Vec<Matrix3x2>,
    pub tickers: Tickers,
    /// What's under the pointer, or picked: long words in there travel.
    pub live: Vec<Rect>,
    /// Where drawing started from: `live` is told from there.
    base: (f32, f32),
}

fn matrix(m: &Matrix3x2) -> sk::Matrix {
    sk::Matrix::new_all(m.m11, m.m21, m.m31, m.m12, m.m22, m.m32, 0.0, 0.0, 1.0)
}

fn area(r: &Rect) -> sk::Rect {
    sk::Rect::from_xywh(r.x, r.y, r.w, r.h)
}

fn color(c: Color) -> Color4f {
    Color4f::new(c.r, c.g, c.b, c.a)
}

fn paint(c: Color) -> Paint {
    let mut p = Paint::new(color(c), None);
    p.set_anti_alias(true);
    p
}

/// A line, with round ends if `round`.
fn pen(c: Color, width: f32, round: bool) -> Paint {
    let mut p = paint(c);
    p.set_style(PaintStyle::Stroke).set_stroke_width(width);
    if round {
        p.set_stroke_cap(sk::PaintCap::Round).set_stroke_join(sk::PaintJoin::Round);
    }
    p
}

fn rounded(r: Rect, radius: f32) -> RRect {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    RRect::new_rect_xy(area(&r), radius, radius)
}

const SMOOTH: SamplingOptions = SamplingOptions { max_aniso: 0, use_cubic: false, cubic: CubicResampler { b: 0.0, c: 0.0 }, filter: FilterMode::Linear, mipmap: MipmapMode::None };
const PLAIN: SamplingOptions = SamplingOptions { filter: FilterMode::Nearest, ..SMOOTH };

impl Gfx {
    /// What draws, and whether that's only the processor. (What the card is called isn't asked here.)
    pub fn card(&self) -> (String, bool) {
        (String::new(), self.device.card.is_none())
    }

    pub fn new() -> Result<Gfx> {
        Ok(Self::on(Rc::new(Device::new()), Rc::new(RefCell::new(Fonts::new()))))
    }

    fn on(device: Rc<Device>, fonts: Rc<RefCell<Fonts>>) -> Gfx {
        Gfx {
            scene: None,
            frosted: None,
            floated: 0,
            behind: None,
            target: RefCell::new(None),
            canvas: Cell::new(std::ptr::null()),
            layers: RefCell::new(vec![]),
            shapes: HashMap::new(),
            texts: HashMap::new(),
            kept: HashMap::new(),
            fonts,
            dress: Rc::default(),
            device,
            frame: 0,
            scale: 1.0,
            moves: vec![IDENTITY],
            tickers: Tickers::default(),
            live: vec![],
            base: (0.0, 0.0),
        }
    }

    /// Which graphics device it draws with: pictures only show on their own.
    pub fn device_key(&self) -> usize {
        self.device.number
    }

    /// For another window: the same graphics device, with its own laid out words.
    pub fn twin(&self) -> Gfx {
        Gfx { dress: self.dress.clone(), ..Self::on(self.device.clone(), self.fonts.clone()) }
    }

    // ---------------------------------------------------------------- windows and pictures to draw on

    #[cfg(not(windows))]
    pub fn surface(&self, screen: Box<dyn Screen>) -> Surface {
        Surface(screen)
    }

    /// (With Skia on Windows there are only test pictures.)
    #[cfg(windows)]
    pub fn surface(&self, _: windows::Win32::Foundation::HWND, _: u32, _: u32) -> Result<Surface> {
        Err("no window with Skia on Windows".into())
    }

    #[cfg(windows)]
    pub fn clear_surface(&self, _: windows::Win32::Foundation::HWND, _: u32, _: u32) -> Result<Surface> {
        Err("no window with Skia on Windows".into())
    }

    fn canvas(&self) -> &Canvas {
        // (It lives as long as `target`, which is only ever replaced together with it.)
        unsafe { self.canvas.get().as_ref() }.expect("something to draw on")
    }

    /// Draws on this from here on. Returns what was drawn on before.
    fn draw_on(&self, mut to: sk::Surface) -> Option<sk::Surface> {
        self.canvas.set(to.canvas());
        self.target.borrow_mut().replace(to)
    }

    /// Drawing follows the last move, and the screen's scale.
    fn place(&self) {
        let m = matrix(self.moves.last().unwrap());
        self.canvas().set_matrix(&sk::M44::from(sk::Matrix::concat(&sk::Matrix::scale((self.scale, self.scale)), &m)));
    }

    fn straight(&self) {
        self.canvas().set_matrix(&sk::M44::from(sk::Matrix::new_identity()));
    }

    pub fn begin(&mut self, s: &mut Surface, w: u32, h: u32, scale: f32) -> Result<()> {
        self.scale = scale;
        let target = s.0.target(&self.device, w.max(1), h.max(1)).ok_or("the window can't be drawn on")?;
        self.start(target);
        Ok(())
    }

    fn start(&mut self, target: sk::Surface) {
        self.frame += 1;
        self.draw_on(target);
        self.canvas().restore_to_count(1);
        self.layers.borrow_mut().clear();
        self.moves = vec![IDENTITY];
        self.place();
    }

    /// False if the graphics card was lost: everything has to be made again.
    pub fn end(&mut self, s: &mut Surface) -> bool {
        self.canvas.set(std::ptr::null());
        self.target.borrow_mut().take();
        self.tidy();
        if let Some(c) = &self.device.card {
            let _ = c.borrow_mut().flush_and_submit();
        }
        s.0.show(&self.device)
    }

    fn tidy(&mut self) {
        let now = self.frame;
        if now % 32 == 0 {
            // A line that's laid out takes a few KB. Scrolling back finds them again, but not a thousand of them.
            let long = if self.texts.len() > 500 { 45 } else { 240 };
            self.texts.retain(|_, (_, used)| now - *used < long);
        }
        self.kept.retain(|_, (_, _, used)| now - *used < 90);
        if self.scene.is_some() && now - self.floated > 120 {
            self.scene_drop();
        }
    }

    /// Nothing much goes on: only what's on the screen now is kept, here and on the graphics card.
    fn calm(&mut self) {
        let now = self.frame;
        self.texts.retain(|_, (_, used)| now - *used < 2);
        self.kept.retain(|_, (_, _, used)| now - *used < 2);
        if let Some(c) = &self.device.card {
            c.borrow_mut().perform_deferred_cleanup(std::time::Duration::from_secs(2), None);
        }
    }

    /// Starts drawing on a picture instead of a window.
    pub fn shot_begin(&mut self, w: u32, h: u32, scale: f32) -> sk::Surface {
        self.scale = scale;
        let target = self.device.sheet(w, h).expect("a picture to draw on");
        self.start(target.clone());
        target
    }

    pub fn shot_end(&mut self, mut target: sk::Surface, w: u32, h: u32) -> Pixels {
        self.canvas.set(std::ptr::null());
        self.target.borrow_mut().take();
        self.tidy();
        let mut data = vec![0u8; (w * h * 4) as usize];
        let info = ImageInfo::new((w as i32, h as i32), ColorType::BGRA8888, AlphaType::Premul, None);
        assert!(target.read_pixels(&info, &mut data, w as usize * 4, (0, 0)), "the picture's pixels");
        Pixels { data, w, h }
    }

    // ---------------------------------------------------------------- glass

    /// What's drawn from here on can be shown blurred behind something on top of it.
    pub fn scene_begin(&mut self, w: f32, h: f32) {
        self.floated = self.frame;
        let (w, h) = ((w * self.scale).round().max(1.0) as i32, (h * self.scale).round().max(1.0) as i32);
        if self.scene.as_mut().is_none_or(|s| (s.width(), s.height()) != (w, h)) {
            self.scene = self.device.sheet(w as u32, h as u32);
        }
        if let Some(s) = self.scene.clone() {
            self.behind = self.draw_on(s);
            self.place();
        }
    }

    /// Back to the window, with the scene on it and its blurred copy ready.
    pub fn scene_end(&mut self) {
        let (Some(scene), Some(back)) = (&mut self.scene, self.behind.take()) else { return };
        let scene = scene.image_snapshot();
        // Blurred at a quarter of the size: the blur hides it, and it costs almost nothing.
        let (w, h) = (scene.width() as u32 / 4 + 1, scene.height() as u32 / 4 + 1);
        if let (Some(mut half), Some(mut small)) = (self.device.sheet(w, h), self.device.sheet(w, h)) {
            let mut p = Paint::default();
            p.set_blend_mode(BlendMode::Src);
            half.canvas().draw_image_rect_with_sampling_options(&scene, None, sk::Rect::from_wh(scene.width() as f32 / 4.0, scene.height() as f32 / 4.0), SMOOTH, &p);
            let half = half.image_snapshot();
            p.set_image_filter(image_filters::blur((4.5 * self.scale, 4.5 * self.scale), TileMode::Clamp, None, None));
            small.canvas().draw_image_with_sampling_options(&half, (0, 0), SMOOTH, Some(&p));
            self.frosted = Some(small.image_snapshot());
        }
        self.draw_on(back);
        self.straight();
        self.canvas().draw_image_with_sampling_options(&scene, (0, 0), PLAIN, None);
        self.place();
    }

    fn scene_drop(&mut self) {
        self.scene = None;
        self.frosted = None;
    }

    /// The scene, blurred, inside a rounded shape.
    pub fn frost(&mut self, r: Rect, radius: f32, opacity: f32) {
        let Some(small) = &self.frosted else { return };
        // The glass stays where it is on the screen, whatever moves on top of it.
        let m = *self.moves.last().unwrap();
        let k = 4.0 / self.scale;
        let back = Matrix3x2 { m11: k / m.m11, m12: 0.0, m21: 0.0, m22: k / m.m22, m31: -m.m31 / m.m11, m32: -m.m32 / m.m22 };
        self.picture(small, back, opacity, |c, p| { c.draw_rrect(rounded(r, radius), p); });
    }

    /// Draws something once, blurred, and keeps that picture for as long as it's asked for every frame.
    /// `area` is what it draws in; `key` has to change with how it looks.
    pub fn blurred(&mut self, key: u64, area: Rect, sigma: f32, opacity: f32, draw: impl FnOnce(&mut Gfx)) {
        let mut h = DefaultHasher::new();
        (key, (sigma * 4.0) as u32, area.w.to_bits(), area.h.to_bits(), self.scale.to_bits(), self.dress.key).hash(&mut h);
        let key = h.finish();
        if !self.kept.contains_key(&key) {
            let Some(img) = self.make_blurred(area, sigma, draw) else { return };
            let pad = sigma * 3.0;
            self.kept.insert(key, (img, rect(-pad, -pad, area.w + 2.0 * pad, area.h + 2.0 * pad), self.frame));
        }
        let now = self.frame;
        let Some((img, at, used)) = self.kept.get_mut(&key) else { return };
        *used = now;
        let (img, at) = (img.image.clone(), at.shift(area.x, area.y));
        self.canvas().draw_image_rect_with_sampling_options(&img, None, crate::gfx::area(&at), SMOOTH, &paint(Color::rgb(0.0, 0.0, 0.0).alpha(opacity)));
    }

    fn make_blurred(&mut self, area: Rect, sigma: f32, draw: impl FnOnce(&mut Gfx)) -> Option<Image> {
        let pad = sigma * 3.0;
        let (w, h) = (((area.w + 2.0 * pad) * self.scale).ceil() as u32, ((area.h + 2.0 * pad) * self.scale).ceil() as u32);
        if w > 8000 || h > 8000 {
            return None;
        }
        let mut sharp = self.device.sheet(w, h)?;
        sharp.canvas().clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
        let back = self.draw_on(sharp.clone());
        let moves = std::mem::replace(&mut self.moves, vec![moved(pad - area.x, pad - area.y)]);
        let layers = std::mem::take(&mut *self.layers.borrow_mut());
        let live = std::mem::take(&mut self.live); // (a picture stands still)
        self.place();
        draw(self);
        (self.live, self.moves) = (live, moves);
        *self.layers.borrow_mut() = layers;
        if let Some(b) = back {
            self.draw_on(b);
        }
        let mut image = sharp.image_snapshot();
        if sigma >= 0.1 {
            let mut soft = self.device.sheet(w, h)?;
            let mut p = Paint::default();
            p.set_image_filter(image_filters::blur((sigma * self.scale, sigma * self.scale), TileMode::Decal, None, None));
            soft.canvas().clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
            soft.canvas().draw_image_with_sampling_options(&image, (0, 0), SMOOTH, Some(&p));
            image = soft.image_snapshot();
        }
        Some(Image { image, w: w as f32 / self.scale, h: h as f32 / self.scale })
    }

    // ---------------------------------------------------------------- shapes

    pub fn clear(&self, c: Color) {
        self.canvas().clear(color(c));
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if radius <= 0.0 { self.canvas().draw_rect(area(&r), &paint(c)) } else { self.canvas().draw_rrect(rounded(r, radius), &paint(c)) };
    }

    /// An edge, inside the shape.
    pub fn edge(&self, r: Rect, radius: f32, width: f32, c: Color) {
        if c.a > 0.0 {
            self.canvas().draw_rrect(rounded(r.inset(width / 2.0), radius - width / 2.0), &pen(c, width, false));
        }
    }

    /// An edge that's lit from the top, like a pane of glass.
    pub fn edge_fade(&self, r: Rect, radius: f32, stops: &[(f32, Color)]) {
        if let Some(mut p) = self.gradient((0.0, r.y), (0.0, r.bottom()), stops) {
            p.set_style(PaintStyle::Stroke).set_stroke_width(1.0);
            self.canvas().draw_rrect(rounded(r.inset(0.5), radius - 0.5), &p);
        }
    }

    /// The same, this thick.
    pub fn edge_fade_of(&self, r: Rect, radius: f32, width: f32, stops: &[(f32, Color)]) {
        self.edge_across(r, radius, width, (0.0, r.y), (0.0, r.bottom()), stops);
    }

    /// An edge whose light goes from one point to another.
    pub fn edge_across(&self, r: Rect, radius: f32, width: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        if let Some(mut p) = self.gradient(from, to, stops) {
            p.set_style(PaintStyle::Stroke).set_stroke_width(width);
            self.canvas().draw_rrect(rounded(r.inset(width / 2.0), radius - width / 2.0), &p);
        }
    }

    /// Takes away what's outside of rounded corners.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn round_off(&self, r: Rect, radius: f32) {
        let mut p = paint(Color::rgb(0.0, 0.0, 0.0));
        p.set_blend_mode(sk::BlendMode::Clear);
        let all = sk::Rect::from_xywh(r.x, r.y, r.w, r.h);
        self.canvas().draw_drrect(sk::RRect::new_rect(all.with_outset((2.0, 2.0))), sk::RRect::new_rect_xy(all, radius, radius), &p);
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        self.canvas().draw_circle((x, y), r, &paint(c));
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        self.canvas().draw_line(a, b, &pen(c, width, true));
    }

    /// Part of a ring, in degrees from the top.
    pub fn arc(&self, x: f32, y: f32, r: f32, from: f32, sweep: f32, width: f32, c: Color) {
        let mut p = PathBuilder::new();
        p.add_arc(sk::Rect::from_xywh(x - r, y - r, 2.0 * r, 2.0 * r), from - 90.0, sweep);
        self.canvas().draw_path(&p.detach(), &pen(c, width, true));
    }

    pub fn polyline(&self, points: &[(f32, f32)], width: f32, c: Color, under: Option<(f32, Color)>) {
        if points.len() < 2 {
            return;
        }
        let mut p = PathBuilder::new();
        p.move_to(points[0]);
        points[1..].iter().for_each(|q| { p.line_to(*q); });
        let line = p.snapshot();
        if let Some((y, fill)) = under {
            p.line_to((points[points.len() - 1].0, y)).line_to((points[0].0, y)).close();
            self.canvas().draw_path(&p.detach(), &paint(fill));
        }
        self.canvas().draw_path(&line, &pen(c, width, true));
    }

    fn shade(stops: &[(f32, Color)], make: impl FnOnce(&Gradient) -> Option<Shader>) -> Option<Paint> {
        let colors: Vec<Color4f> = stops.iter().map(|s| color(s.1)).collect();
        let places: Vec<f32> = stops.iter().map(|s| s.0).collect();
        let shader = make(&Gradient::new(Colors::new(&colors, Some(&places), TileMode::Clamp, None), Interpolation::default()))?;
        let mut p = Paint::default();
        p.set_anti_alias(true).set_dither(true).set_shader(shader);
        Some(p)
    }

    fn gradient(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) -> Option<Paint> {
        if from == to {
            return stops.last().map(|s| paint(s.1));
        }
        Self::shade(stops, |g| shaders::linear_gradient((from, to), g, None))
    }

    pub fn fill_fade(&self, r: Rect, radius: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient(from, to, stops) {
            self.canvas().draw_rrect(rounded(r, radius), &p);
        }
    }

    pub fn glow(&self, x: f32, y: f32, rx: f32, ry: f32, r: Rect, c: Color) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let m = sk::Matrix::new_all(rx, 0.0, x, 0.0, ry, y, 0.0, 0.0, 1.0);
        if let Some(p) = Self::shade(&[(0.0, c), (1.0, c.alpha(0.0))], |g| shaders::radial_gradient(((0.0, 0.0), 1.0), g, &m)) {
            self.canvas().draw_rect(area(&r), &p);
        }
    }

    /// A soft shadow under a rounded shape.
    pub fn shadow(&mut self, r: Rect, radius: f32, size: f32, down: f32, strength: f32) {
        self.blurred((radius * 8.0) as u64 + 7, r.shift(0.0, down), size / 2.0, strength, |g| g.fill(r.shift(0.0, down), radius, Color::rgb(0.0, 0.0, 0.0)));
    }

    // ---------------------------------------------------------------- moving, clipping, fading

    pub fn push_move(&mut self, m: Matrix3x2) {
        let now = times(m, *self.moves.last().unwrap());
        self.moves.push(now);
        self.place();
    }

    pub fn pop_move(&mut self) {
        self.moves.pop();
        self.place();
    }

    pub fn push_clip(&self, r: Rect) {
        self.canvas().save();
        self.canvas().clip_rect(area(&r), None, true);
    }

    pub fn pop_clip(&self) {
        self.canvas().restore();
        self.place();
    }

    fn layer(&self, clip: impl FnOnce(&Canvas), r: Rect, opacity: f32, fade: Option<Paint>) {
        let c = self.canvas();
        c.save();
        clip(c);
        let bounds = area(&r);
        let mut back = 1;
        if fade.is_some() {
            c.save_layer(&SaveLayerRec::default().bounds(&bounds));
            back = 2;
        } else if opacity < 1.0 {
            c.save_layer_alpha_f(bounds, opacity.max(0.0));
            back = 2;
        }
        self.layers.borrow_mut().push(Layer { back, fade: fade.map(|p| (bounds, p)) });
    }

    pub fn push_round(&self, r: Rect, radius: f32, opacity: f32) {
        self.layer(|c| { c.clip_rrect(rounded(r, radius), None, true); }, r, opacity, None);
    }

    pub fn push_opacity(&self, r: Rect, opacity: f32) {
        self.layer(|c| { c.clip_rect(area(&r), None, true); }, r, opacity, None);
    }

    /// Fades out towards the edges (how far, at the start and the end of the rectangle).
    pub fn push_fade(&self, r: Rect, sideways: bool, start: f32, end: f32) {
        let long = if sideways { r.w } else { r.h }.max(1.0);
        let (on, off) = (Color::rgb(0.0, 0.0, 0.0), Color::default());
        let stops = [(0.0, if start > 0.0 { off } else { on }), ((start / long).min(0.5), on), (1.0 - (end / long).min(0.5), on), (1.0, if end > 0.0 { off } else { on })];
        let to = if sideways { (r.right(), r.y) } else { (r.x, r.bottom()) };
        let fade = if start > 0.0 || end > 0.0 { self.gradient((r.x, r.y), to, &stops) } else { None };
        self.layer(|c| { c.clip_rect(area(&r), None, true); }, r, 1.0, fade.map(|mut p| {
            p.set_blend_mode(BlendMode::DstIn);
            p
        }));
    }

    pub fn pop_layer(&self) {
        let Some(l) = self.layers.borrow_mut().pop() else { return };
        if let Some((r, p)) = l.fade {
            self.place();
            // (A little over its edges, or a thin line of what's there would stay.)
            self.canvas().draw_rect(r.with_outset((1.0, 1.0)), &p);
        }
        for _ in 0..l.back {
            self.canvas().restore();
        }
        self.place();
    }

    // ---------------------------------------------------------------- pictures

    pub fn upload(&self, p: &Pixels) -> Option<Image> {
        let info = ImageInfo::new((p.w as i32, p.h as i32), ColorType::BGRA8888, AlphaType::Premul, None);
        let image = sk::images::raster_from_data(&info, sk::Data::new_copy(&p.data), p.w as usize * 4)?;
        let image = match &self.device.card {
            Some(c) => gpu::images::texture_from_image(&mut c.borrow_mut(), &image, Mipmapped::No, Budgeted::Yes)?,
            None => image,
        };
        Some(Image { image, w: p.w as f32, h: p.h as f32 })
    }

    fn picture(&self, image: &sk::Image, m: Matrix3x2, opacity: f32, draw: impl FnOnce(&Canvas, &Paint)) {
        if let Some(s) = image.to_shader((TileMode::Clamp, TileMode::Clamp), SMOOTH, &matrix(&m)) {
            let mut p = paint(Color::rgb(0.0, 0.0, 0.0).alpha(opacity));
            p.set_shader(s);
            draw(self.canvas(), &p);
        }
    }

    /// Fills a rounded shape with a picture, cut to fit.
    pub fn image(&self, img: &Image, r: Rect, radius: f32, opacity: f32) {
        let s = (r.w / img.w).max(r.h / img.h);
        let m = Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + (r.w - img.w * s) / 2.0, m32: r.y + (r.h - img.h * s) / 2.0 };
        self.picture(&img.image, m, opacity, |c, p| { if radius > 0.0 { c.draw_rrect(rounded(r, radius), p) } else { c.draw_rect(area(&r), p) }; });
    }

    /// Fills a rounded shape with what a picture has there when it's spread over `over`.
    pub fn image_at(&self, img: &Image, r: Rect, radius: f32, over: Rect, opacity: f32) {
        let m = Matrix3x2 { m11: over.w / img.w, m12: 0.0, m21: 0.0, m22: over.h / img.h, m31: over.x, m32: over.y };
        self.picture(&img.image, m, opacity, |c, p| { if radius > 0.0 { c.draw_rrect(rounded(r, radius), p) } else { c.draw_rect(area(&r), p) }; });
    }

    /// The same along an outline, in a line this wide.
    pub fn image_along(&self, img: &Image, o: &Outline, width: f32, over: Rect, opacity: f32) {
        let m = Matrix3x2 { m11: over.w / img.w, m12: 0.0, m21: 0.0, m22: over.h / img.h, m31: over.x, m32: over.y };
        self.picture(&img.image, m, opacity, |c, p| {
            let mut p = p.clone();
            p.set_style(PaintStyle::Stroke).set_stroke_width(width);
            c.draw_path(&o.0, &p);
        });
    }

    /// Fills all of `r` with a picture, cut to fit, and as soft as `sigma` (in points of the window). `bars` is how much of
    /// its height is left out, at the top and at the bottom.
    pub fn image_blurred(&mut self, img: &Image, r: Rect, bars: f32, sigma: f32, opacity: f32) {
        let s = (r.w / img.w).max(r.h / (img.h * (1.0 - 2.0 * bars)));
        self.push_opacity(r, opacity);
        if sigma / s < 0.15 {
            self.image(img, rect(r.x + (r.w - img.w * s) / 2.0, r.y + (r.h - img.h * s) / 2.0, img.w * s, img.h * s), 0.0, 1.0);
            return self.pop_layer();
        }
        self.push_move(Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + (r.w - img.w * s) / 2.0, m32: r.y + (r.h - img.h * s) / 2.0 });
        let mut p = Paint::default();
        p.set_image_filter(image_filters::blur((sigma / s, sigma / s), TileMode::Clamp, None, None));
        self.canvas().draw_image_with_sampling_options(&img.image, (0.0, 0.0), SMOOTH, Some(&p));
        self.pop_move();
        self.pop_layer();
    }

    /// Stretched over everything, as smooth as can be (a tiny picture, as a background).
    pub fn image_smooth(&self, img: &Image, r: Rect, opacity: f32) {
        self.canvas().draw_image_rect_with_sampling_options(&img.image, None, area(&r), CubicResampler::mitchell(), &paint(Color::rgb(0.0, 0.0, 0.0).alpha(opacity)));
    }

    /// A tiny picture that hangs in space. (A soft one has nothing on it that would need more care.)
    pub fn image_in_space(&self, img: &Image, seen: &Seen, soft: bool, opacity: f32) {
        let (c, m, w, h) = (self.canvas(), &seen.0, img.w, img.h);
        let how: SamplingOptions = if soft { SMOOTH } else { CubicResampler::mitchell().into() };
        c.save();
        c.concat(&sk::Matrix::new_all(m[0] / w, m[1] / h, m[2], m[3] / w, m[4] / h, m[5], m[6] / w, m[7] / h, m[8]));
        c.draw_image_with_sampling_options(&img.image, (0.0, 0.0), how, Some(&paint(Color::rgb(0.0, 0.0, 0.0).alpha(opacity))));
        c.restore();
    }

    // ---------------------------------------------------------------- words

    /// What texts are written in from now on. Returns what they were.
    pub fn wear(&mut self, dress: &Rc<Dress>) -> Rc<Dress> {
        std::mem::replace(&mut self.dress, dress.clone())
    }

    /// Changes with what texts are written in: for what's worked out from how wide they are.
    pub fn worn(&self) -> u64 {
        self.dress.key
    }

    pub fn lay(&mut self, text: &str, f: &Font, width: f32) -> Rc<Laid> {
        let width = if f.wrap || f.align != 0 { (width / self.dress.wide(f)).max(1.0) } else { 100_000.0 };
        let worn = self.dress.of(f);
        let mut h = DefaultHasher::new();
        (text, f.size.to_bits(), f.weight, f.display, f.wrap, f.lines, f.line.to_bits(), f.align, width.to_bits(), worn.map_or(0, |w| w.key)).hash(&mut h);
        let key = h.finish();
        if let Some((l, used)) = self.texts.get_mut(&key) {
            *used = self.frame;
            return l.clone();
        }
        let laid = Rc::new(self.fonts.borrow_mut().lay(text, f, width, worn));
        self.texts.insert(key, (laid.clone(), self.frame));
        laid
    }

    pub fn measure(&mut self, text: &str, f: &Font, width: f32) -> (f32, f32) {
        let l = self.lay(text, f, width);
        (l.w * self.dress.wide(f), l.h)
    }

    /// A new frame: `live` is what's under the pointer.
    pub fn tick(&mut self, now: f64, dt: f32, live: Vec<Rect>) {
        let m = self.moves.last().unwrap();
        (self.base, self.live) = ((m.m31, m.m32), live);
        self.tickers.tick(now, dt, self.frame);
    }

    fn write(&self, l: &Laid, x: f32, y: f32, p: &Paint) {
        if let Some(words) = l.words() {
            self.canvas().draw_text_blob(words, (x, y), p);
        }
    }

    /// Words from the top left corner of `r`. Ones that don't fit fade out at the end, and travel while they're pointed at.
    /// Returns how wide and high.
    pub fn text(&mut self, text: &str, r: Rect, f: &Font, c: Color) -> (f32, f32) {
        let l = self.lay(text, f, r.w);
        let stretch = self.dress.wide(f);
        let wide = l.w * stretch;
        let too_long = !f.wrap && wide > r.w + 0.5;
        let (mut x, y) = (r.x, r.y);
        if !f.wrap && f.align != 0 && too_long {
            // Doesn't fit: from the left, then.
            let left = Font { align: 0, ..*f };
            return self.text(text, r, &left, c);
        }
        if too_long && r.w > 24.0 && (!self.live.is_empty() || !self.tickers.is_empty()) {
            let m = self.moves.last().unwrap();
            let (mx, my) = ((x + r.w / 2.0) * m.m11 + m.m31 - self.base.0, (y + l.h / 2.0) * m.m22 + m.m32 - self.base.1);
            let live = self.live.iter().any(|a| a.has(mx, my));
            let mut h = DefaultHasher::new();
            (text, f.size.to_bits(), f.weight, x.round() as i32, y.round() as i32).hash(&mut h);
            let key = h.finish();
            let long = wide + 40.0;
            let off = self.tickers.travelled(key, live, long);
            if off > 0.0 {
                // Drawn once as a picture: that can move by less than a pixel, so it glides.
                let (high, left) = (l.h, Font { align: 0, ..*f });
                (c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits(), stretch.to_bits()).hash(&mut h);
                let key = h.finish();
                let fade = (r.w * 0.4).min(28.0);
                let near = off.min(long - off);
                self.push_fade(rect(r.x, y - 4.0, r.w, high + 8.0), true, fade * (near / fade).min(1.0), fade);
                for start in [r.x - off, r.x - off + long] {
                    if start < r.right() && start + wide > r.x {
                        let area = rect(start, y - 4.0, wide + 4.0, high + 8.0);
                        self.blurred(key, area, 0.0, 1.0, |g| {
                            g.text(text, rect(area.x, area.y + 4.0, wide + 4.0, high), &left, c);
                        });
                    }
                }
                self.pop_layer();
                return (r.w, high);
            }
        }
        if stretch != 1.0 {
            self.push_move(Matrix3x2 { m11: stretch, m12: 0.0, m21: 0.0, m22: 1.0, m31: x, m32: 0.0 });
            x = 0.0;
        }
        if too_long {
            let end = x + r.w / stretch;
            let fade = (r.w / stretch * 0.4).min(28.0);
            self.push_clip(rect(x - 2.0, y - 4.0, end - x + 2.0, l.h + 8.0));
            if let Some(p) = self.gradient((end - fade, 0.0), (end, 0.0), &[(0.0, c), (1.0, c.alpha(0.0))]) {
                self.write(&l, x, y, &p);
            }
            self.pop_clip();
        } else {
            self.write(&l, x, y, &paint(c));
        }
        if stretch != 1.0 {
            self.pop_move();
        }
        (wide.min(r.w), l.h)
    }

    /// One line of words, in the middle of `r` from top to bottom.
    pub fn text_mid(&mut self, text: &str, r: Rect, f: &Font, c: Color) -> f32 {
        let h = self.lay(text, f, r.w).h;
        let up = if f.display { 0.0 } else { 1.0 };
        self.text(text, rect(r.x, r.y + ((r.h - h) / 2.0).round() - up, r.w, h), f, c).0
    }

    /// A sung word: lit up to `part` of it (0..1), with a soft edge.
    pub fn text_swept(&mut self, text: &str, x: f32, y: f32, f: &Font, dim: Color, lit: Color, part: f32) {
        let back = rtl(text) == Some(true);
        let l = self.lay(if back { text.trim_end() } else { text }, f, 0.0);
        if part <= 0.0 || part >= 1.0 {
            self.write(&l, x, y, &paint(if part <= 0.0 { dim } else { lit }));
            return;
        }
        let soft = (f.size * 0.55).min(l.w.max(8.0));
        // (It goes the way the word is read.)
        let (edge, soft) = if back { (x + l.w + soft - (l.w + soft) * part, -soft) } else { (x - soft + (l.w + soft) * part, soft) };
        if let Some(p) = self.gradient((edge, 0.0), (edge + soft, 0.0), &[(0.0, lit), (1.0, dim)]) {
            self.write(&l, x, y, &p);
        }
    }

    /// Where the letter at `at` (in characters) starts.
    pub fn caret(&mut self, text: &str, f: &Font, at: usize) -> f32 {
        let head: String = text.chars().take(at).collect();
        if head.is_empty() { 0.0 } else { self.measure(&head, f, 0.0).0 }
    }

    // ---------------------------------------------------------------- icons

    fn shape(&mut self, path: &'static str) -> Path {
        self.shape_as(path, false)
    }

    fn shape_as(&mut self, path: &'static str, winding: bool) -> Path {
        self.shapes.entry(path.as_ptr()).or_insert_with(|| {
            let mut d = Drawn(PathBuilder::new_with_fill_type(if winding { PathFillType::Winding } else { PathFillType::EvenOdd }));
            parse(path, &mut d);
            d.0.detach()
        }).clone()
    }

    pub fn outline(&self, lines: &[Vec<(f32, f32)>]) -> Option<Outline> {
        let mut p = PathBuilder::new_with_fill_type(PathFillType::EvenOdd);
        for l in lines.iter().filter(|l| l.len() > 2) {
            p.move_to(l[0]);
            l[1..].iter().for_each(|q| { p.line_to(*q); });
            p.close();
        }
        Some(Outline(p.detach()))
    }

    /// Filled from top to bottom.
    pub fn fill_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient((0.0, top), (0.0, bottom), stops) {
            self.canvas().draw_path(&o.0, &p);
        }
    }

    /// Its line, one point wide.
    pub fn edge_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        if let Some(mut p) = self.gradient((0.0, top), (0.0, bottom), stops).filter(|_| !stops.is_empty()) {
            p.set_style(PaintStyle::Stroke).set_stroke_width(1.0);
            self.canvas().draw_path(&o.0, &p);
        }
    }

    /// The same, this wide.
    pub fn edge_outline_of(&self, o: &Outline, top: f32, bottom: f32, width: f32, stops: &[(f32, Color)]) {
        if let Some(mut p) = self.gradient((0.0, top), (0.0, bottom), stops).filter(|_| !stops.is_empty()) {
            p.set_style(PaintStyle::Stroke).set_stroke_width(width);
            self.canvas().draw_path(&o.0, &p);
        }
    }

    /// Only what's inside of it is drawn, until `pop_layer`.
    pub fn push_outline(&self, r: Rect, o: &Outline) {
        self.layer(|c| { c.clip_rect(area(&r), None, true).clip_path(&o.0, None, true); }, r, 1.0, None);
    }

    /// Closed shapes as one, filled and drawn round with a round pen (which gives them their size and corners).
    pub fn rounded_shapes(&self, shapes: &[[(f32, f32); 4]], width: f32, c: Color) {
        let mut p = PathBuilder::new();
        for s in shapes {
            p.move_to(s[0]);
            s[1..].iter().for_each(|q| { p.line_to(*q); });
            p.close();
        }
        let path = p.detach();
        self.canvas().draw_path(&path, &paint(c));
        self.canvas().draw_path(&path, &pen(c, width, true));
    }

    /// An icon in the middle of `r`, `size` points big (like a letter: its box is a quarter larger).
    pub fn icon(&mut self, i: &Icon, r: Rect, size: f32, c: Color) {
        self.icon_bold(i, r, size, c, 0.0);
    }

    pub fn icon_bold(&mut self, i: &Icon, r: Rect, size: f32, c: Color, bold: f32) {
        let k = size * 1.25 / 24.0;
        let (x, y) = r.mid();
        let flip = if i.mirror { -1.0 } else { 1.0 };
        self.push_move(Matrix3x2 { m11: k * flip, m12: 0.0, m21: 0.0, m22: k, m31: x - 12.0 * k * flip, m32: y - 12.0 * k });
        if !i.fill.is_empty() {
            let p = self.shape(i.fill);
            self.canvas().draw_path(&p, &paint(c));
            if bold > 0.0 {
                self.canvas().draw_path(&p, &pen(c, bold * 0.6, true));
            }
        }
        if !i.stroke.is_empty() {
            let p = self.shape(i.stroke);
            self.canvas().draw_path(&p, &pen(c, i.weight.max(1.45 / k) + bold, true));
        }
        self.pop_move();
    }

    /// A drawing where an icon would be, in one color, or with the colors it has (`own`). `thick` is how thick its lines
    /// are next to how they come; filled shapes grow or shrink as much, and `bold` makes them a little larger.
    #[allow(clippy::too_many_arguments)]
    pub fn parts(&mut self, parts: &[Part], r: Rect, size: f32, c: Color, own: bool, thick: f32, bold: f32) {
        let k = size * 1.25 / 24.0;
        let (x, y) = r.mid();
        let grow = bold * 0.6 + Part::growth(thick);
        // (Not see-through ones, whose edge would be twice as strong, and not ones that lie next to other colors.)
        let grows = |p: &Part| p.pen <= 0.0 && !p.cut && p.solid >= 1.0 && !(own && p.color.is_some());
        // What takes something away does it on a sheet of its own, or it would take what's behind the icon too.
        // The same for a color that's see-through: it would be twice as strong where parts lie over each other.
        let clear = if own { 1.0 } else { c.a };
        let c = if own { c } else { c.alpha(1.0) };
        let sheet = clear < 1.0 || parts.iter().any(|p| p.cut && !own);
        if sheet {
            self.canvas().save_layer_alpha_f(area(&r.center(size * 1.7, size * 1.7)), clear);
        }
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x - 12.0 * k, m32: y - 12.0 * k });
        let rub = |mut p: Paint, on: bool| {
            if on {
                p.set_blend_mode(BlendMode::Clear);
            }
            p
        };
        for p in parts {
            let cut = p.cut && !own;
            let c = p.color.filter(|_| own).unwrap_or(c).fade(p.solid);
            let path = self.shape_as(p.path, p.winding);
            if p.pen > 0.0 {
                self.canvas().draw_path(&path, &rub(pen(c, p.line(thick).max(1.0 / k), p.round), cut));
                continue;
            }
            // (Its edge is rubbed off on a sheet of its own, and nothing of what's under it.)
            let shrinks = grows(p) && grow < 0.0;
            if shrinks {
                self.canvas().save_layer(&SaveLayerRec::default());
            }
            self.canvas().draw_path(&path, &rub(paint(c), cut));
            if grows(p) && grow != 0.0 {
                self.canvas().draw_path(&path, &rub(pen(c, grow.abs(), true), shrinks));
            }
            if shrinks {
                self.canvas().restore();
            }
        }
        self.pop_move();
        if sheet {
            self.canvas().restore();
        }
    }

    /// What a picture covers, in one color.
    pub fn stencil(&self, img: &Image, r: Rect, c: Color) {
        let s = (r.w / img.w).min(r.h / img.h);
        let mut p = paint(Color::rgb(0.0, 0.0, 0.0));
        p.set_color_filter(sk::color_filters::blend(color(c).to_color(), sk::BlendMode::SrcIn));
        self.canvas().draw_image_rect_with_sampling_options(&img.image, None, area(&r.center(img.w * s, img.h * s)), CubicResampler::mitchell(), &p);
    }

    /// All hues around, the stronger the closer to the rim.
    pub fn color_wheel(&mut self, r: Rect) {
        let n = (r.w * self.scale).round().max(1.0) as u32;
        let key = 0xC010_u64 << 32 | n as u64;
        let frame = self.frame;
        if !self.kept.contains_key(&key) {
            let mut data = vec![0u8; (n * n * 4) as usize];
            let m = n as f32 / 2.0;
            for (i, px) in data.chunks_exact_mut(4).enumerate() {
                let (x, y) = ((i as u32 % n) as f32 + 0.5 - m, (i as u32 / n) as f32 + 0.5 - m);
                let far = x.hypot(y);
                let a = (m - self.scale - far + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let c = crate::look::from_hsv([(y.atan2(x).to_degrees() + 360.0) % 360.0, (far / (m - 9.0 * self.scale)).min(1.0), 1.0]);
                    px.copy_from_slice(&[c.b, c.g, c.r, 1.0].map(|v| (v * a * 255.0).round() as u8));
                }
            }
            if let Some(i) = self.upload(&Pixels { w: n, h: n, data }) {
                self.kept.insert(key, (i, r, frame));
            }
        }
        if let Some((i, _, used)) = self.kept.get_mut(&key) {
            *used = frame;
            let i = i.clone();
            self.image(&i, r, 0.0, 1.0);
        }
    }

    /// Only what's on Yield's mark (or another shape in its size) is drawn, until `pop_layer`. It's where `mark` draws it.
    pub fn push_mark(&mut self, path: &'static str, r: Rect) {
        let k = (r.w / 171.92).min(r.h / 158.0);
        let (x, y) = r.mid();
        let shape = self.shape(path);
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        self.layer(|c| { c.clip_path(&shape, None, true); }, rect(-90.0, -98.0, 180.0, 166.0), 1.0, None);
        self.pop_move();
    }

    /// Yield's mark, as wide as `r`.
    pub fn mark(&mut self, r: Rect, c: Color) {
        let k = (r.w / 171.92).min(r.h / 158.0);
        let (x, y) = r.mid();
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        let p = self.shape(crate::icons::MARK);
        self.canvas().draw_path(&p, &paint(c));
        self.pop_move();
    }
}

/// A path on its way to being a shape.
struct Drawn(PathBuilder);

impl Pen for Drawn {
    fn begin(&mut self, at: (f32, f32)) {
        self.0.move_to(at);
    }
    fn line(&mut self, to: (f32, f32)) {
        self.0.line_to(to);
    }
    fn curve(&mut self, a: (f32, f32), b: (f32, f32), to: (f32, f32)) {
        self.0.cubic_to(a, b, to);
    }
    fn arc(&mut self, radii: (f32, f32), turn: f32, large: bool, clockwise: bool, to: (f32, f32)) {
        let (size, way) = (if large { sk::path_builder::ArcSize::Large } else { sk::path_builder::ArcSize::Small }, if clockwise { sk::PathDirection::CW } else { sk::PathDirection::CCW });
        self.0.arc_to_radius(radii, turn, size, way, to);
    }
    fn end(&mut self, closed: bool) {
        if closed {
            self.0.close();
        }
    }
}

// ---------------------------------------------------------------- the genres' pictures

/// A genre's picture in white on black, turned a little, in its corner: how bright each of the `w` by `h` points is.
pub fn genre_picture(picture: &str, w: usize, h: usize, (at_x, at_y): (f32, f32)) -> Option<Vec<f32>> {
    static PICTURES: &[u8] = include_bytes!("../../assets/linux/Pictures.ttf");
    let mut sheet = sk::surfaces::raster(&ImageInfo::new((w as i32, h as i32), ColorType::BGRA8888, AlphaType::Premul, None), None, None)?;
    let c = sheet.canvas();
    c.clear(Color4f::new(0.0, 0.0, 0.0, 1.0));
    let (white, black) = (paint(Color::rgb(1.0, 1.0, 1.0)), paint(Color::rgb(0.0, 0.0, 0.0)));
    c.translate((w as f32 * at_x, h as f32 * at_y)).rotate(-7.0, None);
    let fit = |pw: f32, ph: f32| (h as f32 * 0.82 / ph).min(w as f32 * 0.56 / pw);
    if picture == "star" {
        let k = fit(141.4, 141.4);
        c.scale((k, k));
        for (r, p) in [(50.0, &white), (41.0, &black), (26.0, &white), (19.0, &black)] {
            for turn in [0.0, 45.0] {
                c.save();
                c.rotate(turn, None).draw_rect(sk::Rect::new(-r, -r, r, r), p);
                c.restore();
            }
        }
        c.draw_circle((0.0, 0.0), 8.0, &white);
    } else {
        let font = sk::Font::new(sk::FontMgr::new().new_from_bytes(PICTURES, None)?, 100.0);
        let path = font.get_path(font.unichar_to_glyph(picture.chars().next()? as i32))?;
        let b = path.compute_tight_bounds();
        let k = fit(b.width().max(1.0), b.height().max(1.0));
        c.scale((k, k)).translate((-b.center_x(), -b.center_y()));
        c.draw_path(&path, &white);
    }
    let mut px = vec![0u8; w * h * 4];
    sheet.read_pixels(&ImageInfo::new((w as i32, h as i32), ColorType::BGRA8888, AlphaType::Premul, None), &mut px, w * 4, (0, 0)).then(|| px.chunks_exact(4).map(|p| p[0] as f32 / 255.0).collect())
}

// ---------------------------------------------------------------- picture files

/// This thread reads no more pictures. (Nothing was set up for them.)
pub fn done_decoding() {}

/// Reads a picture, made smaller so its short side is about `size` (0: as it is).
pub fn decode(bytes: &[u8], size: u32) -> Option<Pixels> {
    let whole = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    let (w, h) = (whole.width(), whole.height());
    let short = w.min(h);
    let whole = whole.into_rgba8();
    let small = if size > 0 && short > size {
        let to = |n: u32| (n as u64 * size as u64 / short as u64).max(1) as u32;
        image::imageops::resize(&whole, to(w), to(h), image::imageops::FilterType::Triangle)
    } else {
        whole
    };
    let (w, h) = small.dimensions();
    let mut data = small.into_raw();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        let m = |v: u8| ((v as u32 * a + 127) / 255) as u8;
        (p[0], p[1], p[2]) = (m(p[2]), m(p[1]), m(p[0]));
    }
    Some(Pixels { data, w, h })
}

/// (With Skia on Windows there's no taskbar to put them in.)
#[cfg(windows)]
pub fn icons_for_windows(_: &Gfx, _: &[&Icon], _: u32) -> Vec<windows::Win32::UI::WindowsAndMessaging::HICON> {
    vec![]
}

/// An icon in one color, `size` points wide: rows of alpha, red, green, blue, as the system tray wants them.
#[cfg(not(windows))]
pub fn mark_argb(size: u32, c: Color) -> Option<Vec<u8>> {
    let mut g = Gfx::on(Rc::new(Device { card: None, _keep: Box::new(()), number: 0 }), Rc::new(RefCell::new(Fonts::new())));
    let target = g.shot_begin(size, size, 1.0);
    let s = size as f32;
    g.mark(rect(s * 0.06, s * 0.06, s * 0.88, s * 0.88), c);
    let p = g.shot_end(target, size, size);
    Some(p.data.chunks_exact(4).flat_map(|p| {
        let plain = |v: u8| if p[3] == 0 { 0 } else { (v as u32 * 255 / p[3] as u32).min(255) as u8 };
        [p[3], plain(p[2]), plain(p[1]), plain(p[0])]
    }).collect())
}

pub fn save_png(p: &Pixels, path: &str) -> Result<()> {
    let rgba: Vec<u8> = p.data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    image::save_buffer(path, &rgba, p.w, p.h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())
}
