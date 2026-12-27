// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Drawing, with Direct2D and DirectWrite on the graphics card. Sizes are in points (1/96 inch): the screen's scale
//! is taken care of here.

use crate::icons::{Icon, Part};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::Vector2;

pub use crate::basics::*;

/// The same, as Direct2D has it.
trait D2d<T> {
    fn d2d(&self) -> T;
}

impl D2d<D2D1_COLOR_F> for Color {
    fn d2d(&self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a }
    }
}

impl D2d<D2D_RECT_F> for Rect {
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

pub struct Laid {
    layout: IDWriteTextLayout,
    pub w: f32,
    pub h: f32,
    pub line_count: u32,
}

/// A picture on the graphics card.
#[derive(Clone)]
pub struct Image {
    bitmap: ID2D1Bitmap1,
    pub w: f32,
    pub h: f32,
}

/// A shape made of closed lines.
pub struct Outline(ID2D1PathGeometry);

pub struct Surface {
    chain: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
    size: (u32, u32),
    /// For a window that can be seen through: what puts it on the screen.
    clear: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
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

pub struct Gfx {
    device: ID3D11Device,
    factory: ID2D1Factory1,
    pub ctx: ID2D1DeviceContext,
    write: IDWriteFactory,
    /// The fonts people brought that were needed so far, and what's written in which. (None: that file is no font.)
    faces: HashMap<u64, Option<(IDWriteFontCollection, HSTRING)>>,
    dress: Rc<Dress>,
    solid: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    blur: ID2D1Effect,
    shapes: HashMap<*const u8, ID2D1PathGeometry>,
    texts: HashMap<u64, (Rc<Laid>, u64)>,
    kept: HashMap<u64, (Image, Rect, u64)>,
    /// The colors of fades, on the graphics card: most are the same in every frame.
    fades: RefCell<HashMap<u64, (ID2D1GradientStopCollection, u64)>>,
    frame: u64,
    pub scale: f32,
    moves: Vec<Matrix3x2>,
    scene: Option<ID2D1Bitmap1>,
    /// The scene at a quarter of its size: sharp, and blurred.
    small: Option<ID2D1Bitmap1>,
    frosted: Option<ID2D1Bitmap1>,
    /// The last frame that needed those three. They're as large as the window: they go when nothing floats over it any more.
    floated: u64,
    back: Option<ID2D1Image>,
    pub tickers: Tickers,
    /// What's under the pointer, or picked: long words in there travel.
    pub live: Vec<Rect>,
    /// Where drawing started from: `live` is told from there.
    base: (f32, f32),
}

fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let mut device = None;
            // Everything is drawn from one thread, and little of it: the driver's own threads would only cost memory
            // (10 MB and more) and a fifth more work.
            let plain = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let alone = plain | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            for (kind, how) in [(D3D_DRIVER_TYPE_HARDWARE, alone), (D3D_DRIVER_TYPE_HARDWARE, plain), (D3D_DRIVER_TYPE_WARP, plain)] {
                if D3D11CreateDevice(None, kind, HMODULE::default(), how, None, D3D11_SDK_VERSION, Some(&mut device), None, None).is_ok() {
                    break;
                }
            }
            let device: ID3D11Device = device.ok_or(windows::core::Error::from_hresult(DXGI_ERROR_UNSUPPORTED))?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let ctx = factory.CreateDevice(&device.cast::<IDXGIDevice>()?)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Smooth letters at any size, not ones bent onto the pixels: natural shapes, both ways, with a little more
            // contrast so small words stay crisp.
            if let Ok(params) = write.cast::<IDWriteFactory1>().and_then(|w| w.CreateCustomRenderingParams(1.8, 0.75, 1.0, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)) {
                ctx.SetTextRenderingParams(&params);
            }
            let solid = ctx.CreateSolidColorBrush(&Color::default().d2d(), None)?;
            let style = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() };
            let round = factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&style, None)?;
            let blur = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            Ok(Gfx {
                write,
                faces: HashMap::new(),
                dress: Rc::default(),
                device,
                factory,
                solid,
                round,
                blur,
                ctx,
                shapes: HashMap::new(),
                texts: HashMap::new(),
                kept: HashMap::new(),
                fades: RefCell::default(),
                frame: 0,
                scale: 1.0,
                moves: vec![IDENTITY],
                scene: None,
                small: None,
                frosted: None,
                floated: 0,
                back: None,
                tickers: Tickers::default(),
                live: vec![],
                base: (0.0, 0.0),
            })
        }
    }

    /// Which graphics device it draws with: pictures only show on their own.
    pub fn device_key(&self) -> usize {
        self.ctx.as_raw() as usize
    }

    /// For another window: the same graphics device, with its own laid out words.
    pub fn twin(&self) -> Gfx {
        Gfx {
            write: self.write.clone(),
            faces: self.faces.clone(),
            dress: self.dress.clone(),
            device: self.device.clone(),
            factory: self.factory.clone(),
            solid: self.solid.clone(),
            round: self.round.clone(),
            blur: self.blur.clone(),
            ctx: self.ctx.clone(),
            shapes: HashMap::new(),
            texts: HashMap::new(),
            kept: HashMap::new(),
            fades: RefCell::default(),
            frame: 0,
            scale: 1.0,
            moves: vec![IDENTITY],
            scene: None,
            small: None,
            frosted: None,
            floated: 0,
            back: None,
            tickers: Tickers::default(),
            live: vec![],
            base: (0.0, 0.0),
        }
    }

    // ---------------------------------------------------------------- windows and pictures to draw on

    pub fn surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let dxgi: IDXGIFactory2 = self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let chain = dxgi.CreateSwapChainForHwnd(&self.device, hwnd, &desc, None, None)?;
            let _ = dxgi.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            Ok(Surface { chain, target: None, size: (w, h), clear: None })
        }
    }

    /// For a window with a shape of its own: what isn't drawn on can be seen through, and so can soft edges.
    pub fn clear_surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let dxgi: IDXGIFactory2 = self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let chain = dxgi.CreateSwapChainForComposition(&self.device, &desc, None)?;
            let d: IDCompositionDevice = DCompositionCreateDevice(&self.device.cast::<IDXGIDevice>()?)?;
            let target = d.CreateTargetForHwnd(hwnd, true)?;
            let v = d.CreateVisual()?;
            v.SetContent(&chain)?;
            target.SetRoot(&v)?;
            d.Commit()?;
            Ok(Surface { chain, target: None, size: (w, h), clear: Some((d, target, v)) })
        }
    }

    fn props(&self, options: D2D1_BITMAP_OPTIONS, alpha: D2D1_ALPHA_MODE) -> D2D1_BITMAP_PROPERTIES1 {
        D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha },
            dpiX: 96.0 * self.scale,
            dpiY: 96.0 * self.scale,
            bitmapOptions: options,
            ..Default::default()
        }
    }

    pub fn begin(&mut self, s: &mut Surface, w: u32, h: u32, scale: f32) -> Result<()> {
        unsafe {
            self.scale = scale;
            if s.size != (w, h) {
                self.ctx.SetTarget(None);
                s.target = None;
                s.chain.ResizeBuffers(0, w.max(1), h.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                s.size = (w, h);
            }
            if s.target.is_none() {
                let buffer: IDXGISurface = s.chain.GetBuffer(0)?;
                s.target = Some(self.ctx.CreateBitmapFromDxgiSurface(&buffer, Some(&self.props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, if s.clear.is_some() { D2D1_ALPHA_MODE_PREMULTIPLIED } else { D2D1_ALPHA_MODE_IGNORE })))?);
            }
            self.start(s.target.clone().unwrap());
            Ok(())
        }
    }

    fn start(&mut self, target: ID2D1Bitmap1) {
        unsafe {
            self.frame += 1;
            self.ctx.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            self.ctx.SetTarget(&target);
            self.ctx.BeginDraw();
            self.moves = vec![IDENTITY];
            self.ctx.SetTransform(&IDENTITY);
        }
    }

    /// False if the graphics card was lost: everything has to be made again.
    pub fn end(&mut self, s: &Surface) -> bool {
        unsafe {
            let drawn = self.ctx.EndDraw(None, None).is_ok();
            self.tidy();
            drawn && s.chain.Present(1, DXGI_PRESENT(0)).is_ok()
        }
    }

    fn tidy(&mut self) {
        let now = self.frame;
        if now % 32 == 0 {
            // A line that's laid out takes a few KB. Scrolling back finds them again, but not a thousand of them.
            let long = if self.texts.len() > 500 { 45 } else { 240 };
            self.texts.retain(|_, (_, used)| now - *used < long);
        }
        self.kept.retain(|_, (_, _, used)| now - *used < 90);
        // (Ones that change with every frame aren't worth keeping.)
        self.fades.get_mut().retain(|_, (_, used)| now - *used < 8);
        if self.scene.is_some() && now - self.floated > 120 {
            self.scene_drop();
        }
    }

    /// Nothing much goes on: only what's on the screen now is kept, and the driver gives back what it holds for later.
    /// (It waits for all that's under way first, three frames or so: not while anything moves.)
    fn calm(&mut self) {
        let now = self.frame;
        self.texts.retain(|_, (_, used)| now - *used < 2);
        self.kept.retain(|_, (_, _, used)| now - *used < 2);
        unsafe {
            if let Ok(d) = self.ctx.GetDevice() {
                d.ClearResources(0);
            }
            if let Ok(d) = self.device.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }

    /// Starts drawing on a picture instead of a window.
    pub fn shot_begin(&mut self, w: u32, h: u32, scale: f32) -> ID2D1Bitmap1 {
        self.scale = scale;
        let size = D2D_SIZE_U { width: w, height: h };
        let target = unsafe { self.ctx.CreateBitmap(size, None, 0, &self.props(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_PREMULTIPLIED)) }.expect("a picture to draw on");
        self.start(target.clone());
        target
    }

    pub fn shot_end(&mut self, target: ID2D1Bitmap1, w: u32, h: u32) -> Pixels {
        let mut read = || -> Result<Pixels> {
            unsafe {
                self.ctx.EndDraw(None, None)?;
                self.tidy();
                let copy = self.ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &self.props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_ALPHA_MODE_PREMULTIPLIED))?;
                copy.CopyFromBitmap(None, &target, None)?;
                let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
                let mut data = Vec::with_capacity((w * h * 4) as usize);
                for y in 0..h as usize {
                    data.extend_from_slice(std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), w as usize * 4));
                }
                copy.Unmap()?;
                Ok(Pixels { data, w, h })
            }
        };
        read().expect("the picture's pixels")
    }

    // ---------------------------------------------------------------- glass

    /// What's drawn from here on can be shown blurred behind something on top of it.
    pub fn scene_begin(&mut self, w: f32, h: f32) {
        self.floated = self.frame;
        unsafe {
            let size = D2D_SIZE_U { width: (w * self.scale).round().max(1.0) as u32, height: (h * self.scale).round().max(1.0) as u32 };
            if self.scene.as_ref().is_none_or(|s| s.GetPixelSize() != size) {
                let make = |size| self.ctx.CreateBitmap(size, None, 0, &self.props(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_PREMULTIPLIED)).ok();
                let quarter = D2D_SIZE_U { width: size.width / 4 + 1, height: size.height / 4 + 1 };
                (self.scene, self.small, self.frosted) = (make(size), make(quarter), make(quarter));
            }
            if let Some(s) = &self.scene {
                self.back = self.ctx.GetTarget().ok();
                self.ctx.SetTarget(s);
            }
        }
    }

    /// Back to the window, with the scene on it and its blurred copy ready.
    pub fn scene_end(&mut self) {
        unsafe {
            let (Some(scene), Some(back)) = (&self.scene, self.back.take()) else { return };
            // Blurred at a quarter of the size: the blur hides it, and it costs almost nothing.
            self.ctx.SetTransform(&IDENTITY);
            if let (Some(small), Some(frosted)) = (&self.small, &self.frosted) {
                let size = scene.GetSize();
                self.ctx.SetTarget(small);
                self.ctx.Clear(None);
                self.ctx.DrawBitmap(scene, Some(&rect(0.0, 0.0, size.width / 4.0, size.height / 4.0).d2d()), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                self.ctx.SetTarget(frosted);
                self.set_blur(small, 4.5, true);
                if let Ok(out) = self.blur.GetOutput() {
                    self.ctx.DrawImage(&out, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                }
                self.blur.SetInput(0, None, false);
            }
            self.ctx.SetTarget(&back);
            self.ctx.DrawBitmap(scene, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.ctx.SetTransform(self.moves.last().unwrap());
        }
    }

    fn scene_drop(&mut self) {
        (self.scene, self.small, self.frosted) = (None, None, None);
    }

    /// The scene, blurred, inside a rounded shape.
    pub fn frost(&mut self, r: Rect, radius: f32, opacity: f32) {
        let Some(small) = self.frosted.clone() else { return };
        // The glass stays where it is on the screen, whatever moves on top of it.
        let m = *self.moves.last().unwrap();
        let back = Matrix3x2 { m11: 4.0 / m.m11, m12: 0.0, m21: 0.0, m22: 4.0 / m.m22, m31: -m.m31 / m.m11, m32: -m.m32 / m.m22 };
        self.bitmap_brush(&small, back, opacity, |g, b| unsafe { g.ctx.FillRoundedRectangle(&rounded(r, radius), b) });
    }

    fn set_blur(&self, input: &ID2D1Bitmap1, sigma: f32, hard: bool) {
        unsafe {
            self.blur.SetInput(0, input, true);
            let _ = self.blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_ne_bytes());
            let border = if hard { D2D1_BORDER_MODE_HARD } else { D2D1_BORDER_MODE_SOFT };
            let _ = self.blur.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &border.0.to_ne_bytes());
        }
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
        unsafe { self.ctx.DrawBitmap(&img.bitmap, Some(&at.shift(area.x, area.y).d2d()), opacity, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
    }

    fn make_blurred(&mut self, area: Rect, sigma: f32, draw: impl FnOnce(&mut Gfx)) -> Option<Image> {
        unsafe {
            let pad = sigma * 3.0;
            let size = D2D_SIZE_U { width: ((area.w + 2.0 * pad) * self.scale).ceil() as u32, height: ((area.h + 2.0 * pad) * self.scale).ceil() as u32 };
            if size.width > 8000 || size.height > 8000 {
                return None;
            }
            let make = || self.ctx.CreateBitmap(size, None, 0, &self.props(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_PREMULTIPLIED)).ok();
            let (sharp, soft) = (make()?, make()?);
            let back = self.ctx.GetTarget().ok()?;
            self.ctx.SetTarget(&sharp);
            self.ctx.Clear(None);
            let moves = std::mem::replace(&mut self.moves, vec![moved(pad - area.x, pad - area.y)]);
            self.ctx.SetTransform(self.moves.last().unwrap());
            let live = std::mem::take(&mut self.live); // (a picture stands still)
            draw(self);
            self.live = live;
            self.ctx.SetTransform(&IDENTITY);
            self.ctx.SetTarget(&soft);
            self.ctx.Clear(None);
            if sigma < 0.1 {
                self.ctx.DrawBitmap(&sharp, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            } else {
                self.set_blur(&sharp, sigma, false);
                if let Ok(out) = self.blur.GetOutput() {
                    self.ctx.DrawImage(&out, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                }
                self.blur.SetInput(0, None, false);
            }
            self.ctx.SetTarget(&back);
            self.moves = moves;
            self.ctx.SetTransform(self.moves.last().unwrap());
            let s = soft.GetSize();
            Some(Image { bitmap: soft, w: s.width, h: s.height })
        }
    }

    // ---------------------------------------------------------------- shapes

    fn paint(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.solid.SetColor(&c.d2d()) };
        &self.solid
    }

    pub fn clear(&self, c: Color) {
        unsafe { self.ctx.Clear(Some(&c.d2d())) };
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        unsafe {
            if radius <= 0.0 { self.ctx.FillRectangle(&r.d2d(), self.paint(c)) } else { self.ctx.FillRoundedRectangle(&rounded(r, radius), self.paint(c)) }
        }
    }

    /// An edge, inside the shape.
    pub fn edge(&self, r: Rect, radius: f32, width: f32, c: Color) {
        if c.a > 0.0 {
            unsafe { self.ctx.DrawRoundedRectangle(&rounded(r.inset(width / 2.0), radius - width / 2.0), self.paint(c), width, None) };
        }
    }

    /// An edge that's lit from the top, like a pane of glass.
    pub fn edge_fade(&self, r: Rect, radius: f32, stops: &[(f32, Color)]) {
        self.gradient((0.0, r.y), (0.0, r.bottom()), stops, |g, b| unsafe { g.ctx.DrawRoundedRectangle(&rounded(r.inset(0.5), radius - 0.5), b, 1.0, None) });
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        unsafe { self.ctx.FillEllipse(&D2D1_ELLIPSE { point: pt(x, y), radiusX: r, radiusY: r }, self.paint(c)) };
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        unsafe { self.ctx.DrawLine(pt(a.0, a.1), pt(b.0, b.1), self.paint(c), width, &self.round) };
    }

    /// Part of a ring, in degrees from the top.
    pub fn arc(&self, x: f32, y: f32, r: f32, from: f32, sweep: f32, width: f32, c: Color) {
        let steps = (sweep.abs() / 6.0).ceil().max(1.0) as i32;
        let at = |i: i32| {
            let a = (from + sweep * i as f32 / steps as f32).to_radians();
            (x + r * a.sin(), y - r * a.cos())
        };
        for i in 0..steps {
            self.line(at(i), at(i + 1), width, c);
        }
    }

    pub fn polyline(&self, points: &[(f32, f32)], width: f32, c: Color, under: Option<(f32, Color)>) {
        let make = |close: Option<f32>| -> Result<ID2D1PathGeometry> {
            unsafe {
                let g: ID2D1PathGeometry = self.factory.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
                let s = g.Open()?;
                s.BeginFigure(pt(points[0].0, points[0].1), if close.is_some() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                points[1..].iter().for_each(|p| s.AddLine(pt(p.0, p.1)));
                if let Some(y) = close {
                    s.AddLine(pt(points[points.len() - 1].0, y));
                    s.AddLine(pt(points[0].0, y));
                }
                s.EndFigure(if close.is_some() { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                s.Close()?;
                Ok(g)
            }
        };
        if points.len() < 2 {
            return;
        }
        if let Some((y, fill)) = under {
            if let Ok(g) = make(Some(y)) {
                unsafe { self.ctx.FillGeometry(&g, self.paint(fill), None) };
            }
        }
        if let Ok(g) = make(None) {
            unsafe { self.ctx.DrawGeometry(&g, self.paint(c), width, &self.round) };
        }
    }

    fn stops(&self, stops: &[(f32, Color)]) -> Option<ID2D1GradientStopCollection> {
        let mut h = DefaultHasher::new();
        for (at, c) in stops {
            [*at, c.r, c.g, c.b, c.a].map(f32::to_bits).hash(&mut h);
        }
        let key = h.finish();
        if let Some((s, used)) = self.fades.borrow_mut().get_mut(&key) {
            *used = self.frame;
            return Some(s.clone());
        }
        let all: Vec<_> = stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: *at, color: c.d2d() }).collect();
        let made = unsafe { self.ctx.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&all, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()? };
        self.fades.borrow_mut().insert(key, (made.clone(), self.frame));
        Some(made)
    }

    fn gradient(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)], draw: impl FnOnce(&Gfx, &ID2D1LinearGradientBrush)) {
        let Some(stops) = self.stops(stops) else { return };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(from.0, from.1), endPoint: pt(to.0, to.1) };
        if let Ok(b) = unsafe { self.ctx.CreateLinearGradientBrush(&props, None, &stops) } {
            draw(self, &b);
        }
    }

    pub fn fill_fade(&self, r: Rect, radius: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        self.gradient(from, to, stops, |g, b| unsafe { g.ctx.FillRoundedRectangle(&rounded(r, radius), b) });
    }

    pub fn glow(&self, x: f32, y: f32, rx: f32, ry: f32, area: Rect, c: Color) {
        let Some(stops) = self.stops(&[(0.0, c), (1.0, c.alpha(0.0))]) else { return };
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(x, y), gradientOriginOffset: pt(0.0, 0.0), radiusX: rx, radiusY: ry };
        if let Ok(b) = unsafe { self.ctx.CreateRadialGradientBrush(&props, None, &stops) } {
            unsafe { self.ctx.FillRectangle(&area.d2d(), &b) };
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
        unsafe { self.ctx.SetTransform(&now) };
    }

    pub fn pop_move(&mut self) {
        self.moves.pop();
        unsafe { self.ctx.SetTransform(self.moves.last().unwrap()) };
    }

    pub fn push_clip(&self, r: Rect) {
        unsafe { self.ctx.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }

    pub fn pop_clip(&self) {
        unsafe { self.ctx.PopAxisAlignedClip() };
    }

    fn layer(&self, r: Rect, mask: Option<ID2D1Geometry>, opacity: f32, brush: Option<ID2D1Brush>) {
        unsafe {
            let p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(mask),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: IDENTITY,
                opacity,
                opacityBrush: std::mem::ManuallyDrop::new(brush),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&p, None);
            let _ = std::mem::ManuallyDrop::into_inner(p.geometricMask);
            let _ = std::mem::ManuallyDrop::into_inner(p.opacityBrush);
        }
    }

    pub fn push_round(&self, r: Rect, radius: f32, opacity: f32) {
        let g = unsafe { self.factory.cast::<ID2D1Factory>().and_then(|f| f.CreateRoundedRectangleGeometry(&rounded(r, radius))) };
        self.layer(r, g.ok().and_then(|g| g.cast().ok()), opacity, None);
    }

    pub fn push_opacity(&self, r: Rect, opacity: f32) {
        self.layer(r, None, opacity, None);
    }

    /// Fades out towards the edges (how far, at the start and the end of the rectangle).
    pub fn push_fade(&self, r: Rect, sideways: bool, start: f32, end: f32) {
        let long = if sideways { r.w } else { r.h }.max(1.0);
        let (on, off) = (Color::rgb(0.0, 0.0, 0.0), Color::default());
        let stops = [(0.0, if start > 0.0 { off } else { on }), ((start / long).min(0.5), on), (1.0 - (end / long).min(0.5), on), (1.0, if end > 0.0 { off } else { on })];
        let to = if sideways { (r.right(), r.y) } else { (r.x, r.bottom()) };
        let mut brush = None;
        self.gradient((r.x, r.y), to, &stops, |_, b| brush = b.cast().ok());
        self.layer(r, None, 1.0, brush);
    }

    pub fn pop_layer(&self) {
        unsafe { self.ctx.PopLayer() };
    }

    // ---------------------------------------------------------------- pictures

    pub fn upload(&self, p: &Pixels) -> Option<Image> {
        let props = D2D1_BITMAP_PROPERTIES1 { dpiX: 96.0, dpiY: 96.0, ..self.props(D2D1_BITMAP_OPTIONS_NONE, D2D1_ALPHA_MODE_PREMULTIPLIED) };
        let bitmap = unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.data.as_ptr() as _), p.w * 4, &props).ok()? };
        Some(Image { bitmap, w: p.w as f32, h: p.h as f32 })
    }

    fn bitmap_brush(&self, b: &ID2D1Bitmap1, m: Matrix3x2, opacity: f32, draw: impl FnOnce(&Gfx, &ID2D1BitmapBrush1)) {
        let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
        let look = D2D1_BRUSH_PROPERTIES { opacity, transform: m };
        if let Ok(brush) = unsafe { self.ctx.CreateBitmapBrush(b, Some(&props), Some(&look)) } {
            draw(self, &brush);
        }
    }

    /// Fills a rounded shape with a picture, cut to fit.
    pub fn image(&self, img: &Image, r: Rect, radius: f32, opacity: f32) {
        let s = (r.w / img.w).max(r.h / img.h);
        let m = Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + (r.w - img.w * s) / 2.0, m32: r.y + (r.h - img.h * s) / 2.0 };
        self.bitmap_brush(&img.bitmap, m, opacity, |g, b| unsafe {
            if radius > 0.0 { g.ctx.FillRoundedRectangle(&rounded(r, radius), b) } else { g.ctx.FillRectangle(&r.d2d(), b) }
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
        self.set_blur(&img.bitmap, sigma / s, true);
        unsafe {
            if let Ok(out) = self.blur.GetOutput() {
                self.ctx.DrawImage(&out, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
            self.blur.SetInput(0, None, false);
        }
        self.pop_move();
        self.pop_layer();
    }

    /// Stretched over everything, as smooth as can be (a tiny picture, as a background).
    pub fn image_smooth(&self, img: &Image, r: Rect, opacity: f32) {
        unsafe { self.ctx.DrawBitmap(&img.bitmap, Some(&r.d2d()), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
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

    /// Somebody's own font, read in once it's needed.
    fn face(&mut self, font: &Family) -> Option<(IDWriteFontCollection, HSTRING)> {
        if let Some(f) = self.faces.get(&font.key) {
            return f.clone();
        }
        let read = || -> Result<(IDWriteFontCollection, HSTRING)> {
            unsafe {
                let five: IDWriteFactory5 = self.write.cast()?;
                let all = five.CreateFontSetBuilder()?;
                for (path, ..) in &font.files {
                    all.AddFontFile(&self.write.CreateFontFileReference(&HSTRING::from(path.as_os_str()), None)?)?;
                }
                let set = all.CreateFontSet()?;
                // All weights under one name, where Windows can do that.
                let c: IDWriteFontCollection = match self.write.cast::<IDWriteFactory6>().and_then(|six| if cfg!(debug_assertions) && std::env::var_os("YIELD_OLD_FONTS").is_some() { Err(windows::core::Error::empty()) } else { Ok(six) }).and_then(|six| six.CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)) {
                    Ok(c) => c.cast()?,
                    Err(_) => five.CreateFontCollectionFromFontSet(&set)?.cast()?,
                };
                // (Else the one with the most of them.)
                let family = (0..c.GetFontFamilyCount()).filter_map(|i| c.GetFontFamily(i).ok()).max_by_key(|f| f.GetFontCount()).ok_or(windows::core::Error::empty())?;
                let names = family.GetFamilyNames()?;
                let mut name = vec![0u16; names.GetStringLength(0)? as usize + 1];
                names.GetString(0, &mut name)?;
                name.pop();
                Ok((c, HSTRING::from_wide(&name)))
            }
        };
        let face = read().map_err(|e| crate::store::log(&format!("the font {} can't be used: {e}", font.id))).ok();
        self.faces.insert(font.key, face.clone());
        face
    }

    pub fn lay(&mut self, text: &str, f: &Font, width: f32) -> Rc<Laid> {
        let width = if f.wrap || f.align != 0 { (width / self.dress.wide(f)).max(1.0) } else { 100_000.0 };
        let worn = self.dress.of(f).map_or(0, |w| w.key);
        let mut h = DefaultHasher::new();
        (text, f.size.to_bits(), f.weight, f.display, f.wrap, f.lines, f.line.to_bits(), f.align, f.icons, width.to_bits(), self.scale.to_bits(), worn).hash(&mut h);
        let key = h.finish();
        if let Some((l, used)) = self.texts.get_mut(&key) {
            *used = self.frame;
            return l.clone();
        }
        let worn = self.dress.of(f).cloned();
        let own = worn.as_ref().and_then(|w| w.font.clone()).and_then(|font| Some((self.face(&font)?, font.fit)));
        let laid = Rc::new(self.make_layout(text, f, width, worn, own).expect("a text layout"));
        self.texts.insert(key, (laid.clone(), self.frame));
        laid
    }

    #[allow(clippy::type_complexity)]
    fn make_layout(&self, text: &str, f: &Font, width: f32, worn: Option<Worn>, own: Option<((IDWriteFontCollection, HSTRING), f32)>) -> Result<Laid> {
        unsafe {
            let face = if f.icons { w!("Segoe Fluent Icons") } else if f.display { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
            let (mut bold, mut size) = (weight(f.weight), f.size);
            if let Some(w) = &worn {
                bold = if w.weight == 1.0 && own.is_none() { bold } else { ((f.weight as f32 * w.weight / 10.0).round() as i32 * 10).clamp(100, 950) };
                size *= w.size * own.as_ref().map_or(1.0, |o| o.1);
            }
            let format = match &own {
                Some(((all, name), _)) => self.write.CreateTextFormat(name, all, DWRITE_FONT_WEIGHT(bold), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?,
                None => self.write.CreateTextFormat(face, None, DWRITE_FONT_WEIGHT(bold), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?,
            };
            if worn.is_some() && f.line <= 0.0 {
                // Its lines are as high as with Yield's font, whatever the font would like.
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, f.size * LINE, f.size * BASE)?;
            }
            format.SetWordWrapping(if f.wrap { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            format.SetTextAlignment([DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING][f.align as usize])?;
            if f.line > 0.0 {
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, f.line, f.line * 0.8)?;
            }
            let chars: Vec<u16> = text.encode_utf16().collect();
            // Laid out as the letters really are, not bent onto whole pixels: that's what made small words look rough.
            let layout = self.write.CreateTextLayout(&chars, &format, width, 100_000.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            if f.lines > 0 && m.lineCount > f.lines as u32 {
                // Only whole lines, and dots where it goes on.
                let each = m.height / m.lineCount as f32;
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_WORD, ..Default::default() };
                layout.SetTrimming(&trim, &self.write.CreateEllipsisTrimmingSign(&format)?)?;
                layout.SetMaxHeight(each * f.lines as f32 + 1.0)?;
                layout.GetMetrics(&mut m)?;
                m.height = m.height.min(each * f.lines as f32);
                m.lineCount = f.lines as u32;
            }
            Ok(Laid { layout, w: m.widthIncludingTrailingWhitespace, h: m.height, line_count: m.lineCount })
        }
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
        unsafe {
            if too_long {
                let end = x + r.w / stretch;
                let fade = (r.w / stretch * 0.4).min(28.0);
                self.push_clip(rect(x - 2.0, y - 4.0, end - x + 2.0, l.h + 8.0));
                self.gradient((end - fade, 0.0), (end, 0.0), &[(0.0, c), (1.0, c.alpha(0.0))], |g, b| g.ctx.DrawTextLayout(pt(x, y), &l.layout, b, D2D1_DRAW_TEXT_OPTIONS_NONE));
                self.pop_clip();
            } else {
                self.ctx.DrawTextLayout(pt(x, y), &l.layout, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            }
        }
        if stretch != 1.0 {
            self.pop_move();
        }
        (wide.min(r.w), l.h)
    }

    /// One line of words, in the middle of `r` from top to bottom.
    pub fn text_mid(&mut self, text: &str, r: Rect, f: &Font, c: Color) -> f32 {
        let h = self.lay(text, f, r.w).h;
        let up = if f.display || f.icons { 0.0 } else { 1.0 };
        self.text(text, rect(r.x, r.y + ((r.h - h) / 2.0).round() - up, r.w, h), f, c).0
    }

    /// A sung word: lit up to `part` of it (0..1), with a soft edge.
    pub fn text_swept(&mut self, text: &str, x: f32, y: f32, f: &Font, dim: Color, lit: Color, part: f32) {
        let l = self.lay(text, f, 0.0);
        unsafe {
            if part <= 0.0 || part >= 1.0 {
                self.ctx.DrawTextLayout(pt(x, y), &l.layout, self.paint(if part <= 0.0 { dim } else { lit }), D2D1_DRAW_TEXT_OPTIONS_NONE);
                return;
            }
            let soft = (f.size * 0.55).min(l.w.max(8.0));
            let edge = x - soft + (l.w + soft) * part;
            self.gradient((edge, 0.0), (edge + soft, 0.0), &[(0.0, lit), (1.0, dim)], |g, b| g.ctx.DrawTextLayout(pt(x, y), &l.layout, b, D2D1_DRAW_TEXT_OPTIONS_NONE));
        }
    }

    /// Where the letter at `at` (in characters) starts.
    pub fn caret(&mut self, text: &str, f: &Font, at: usize) -> f32 {
        let head: String = text.chars().take(at).collect();
        if head.is_empty() { 0.0 } else { self.measure(&head, f, 0.0).0 }
    }

    // ---------------------------------------------------------------- icons

    fn shape(&mut self, path: &'static str) -> Option<ID2D1PathGeometry> {
        self.shape_as(path, false)
    }

    fn shape_as(&mut self, path: &'static str, winding: bool) -> Option<ID2D1PathGeometry> {
        let key = path.as_ptr();
        if !self.shapes.contains_key(&key) {
            let g = unsafe { self.factory.cast::<ID2D1Factory>().ok()?.CreatePathGeometry().ok()? };
            let mut pen = Drawn(unsafe { g.Open().ok()? });
            if winding {
                unsafe { pen.0.SetFillMode(D2D1_FILL_MODE_WINDING) };
            }
            parse(path, &mut pen);
            let _ = unsafe { pen.0.Close() };
            self.shapes.insert(key, g);
        }
        self.shapes.get(&key).cloned()
    }

    pub fn outline(&self, lines: &[Vec<(f32, f32)>]) -> Option<Outline> {
        unsafe {
            let g: ID2D1PathGeometry = self.factory.cast::<ID2D1Factory>().ok()?.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            for l in lines.iter().filter(|l| l.len() > 2) {
                s.BeginFigure(pt(l[0].0, l[0].1), D2D1_FIGURE_BEGIN_FILLED);
                l[1..].iter().for_each(|p| s.AddLine(pt(p.0, p.1)));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            s.Close().ok()?;
            Some(Outline(g))
        }
    }

    /// Filled from top to bottom.
    pub fn fill_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        self.gradient((0.0, top), (0.0, bottom), stops, |g, b| unsafe { g.ctx.FillGeometry(&o.0, b, None) });
    }

    /// Its line, one point wide.
    pub fn edge_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        if !stops.is_empty() {
            self.gradient((0.0, top), (0.0, bottom), stops, |g, b| unsafe { g.ctx.DrawGeometry(&o.0, b, 1.0, None) });
        }
    }

    /// Only what's inside of it is drawn, until `pop_layer`.
    pub fn push_outline(&self, r: Rect, o: &Outline) {
        self.layer(r, o.0.cast().ok(), 1.0, None);
    }

    /// Closed shapes as one, filled and drawn round with a round pen (which gives them their size and corners).
    pub fn rounded_shapes(&self, shapes: &[[(f32, f32); 4]], pen: f32, c: Color) {
        let make = || -> Result<ID2D1PathGeometry> {
            unsafe {
                let g: ID2D1PathGeometry = self.factory.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
                let s = g.Open()?;
                s.SetFillMode(D2D1_FILL_MODE_WINDING);
                for p in shapes {
                    s.BeginFigure(pt(p[0].0, p[0].1), D2D1_FIGURE_BEGIN_FILLED);
                    p[1..].iter().for_each(|p| s.AddLine(pt(p.0, p.1)));
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                s.Close()?;
                Ok(g)
            }
        };
        if let Ok(g) = make() {
            unsafe {
                self.ctx.FillGeometry(&g, self.paint(c), None);
                self.ctx.DrawGeometry(&g, self.paint(c), pen, &self.round);
            }
        }
    }

    /// An icon in the middle of `r`, `size` points big (like a letter: its box is a quarter larger).
    pub fn icon(&mut self, i: &Icon, r: Rect, size: f32, c: Color) {
        self.icon_bold(i, r, size, c, 0.0);
    }

    pub fn icon_bold(&mut self, i: &Icon, r: Rect, size: f32, c: Color, bold: f32) {
        if let Some(code) = i.fill.strip_prefix('#') {
            let letter = u32::from_str_radix(code, 16).ok().and_then(char::from_u32).unwrap_or(' ').to_string();
            let f = Font { icons: true, ..Font::new(size, 400) };
            let (w, h) = self.measure(&letter, &f, 0.0);
            self.text(&letter, r.center(w, h), &f, c);
            return;
        }
        let k = size * 1.25 / 24.0;
        let (x, y) = r.mid();
        let flip = if i.mirror { -1.0 } else { 1.0 };
        self.push_move(Matrix3x2 { m11: k * flip, m12: 0.0, m21: 0.0, m22: k, m31: x - 12.0 * k * flip, m32: y - 12.0 * k });
        unsafe {
            if !i.fill.is_empty() {
                if let Some(g) = self.shape(i.fill) {
                    self.ctx.FillGeometry(&g, self.paint(c), None);
                    if bold > 0.0 {
                        self.ctx.DrawGeometry(&g, self.paint(c), bold * 0.6, &self.round);
                    }
                }
            }
            if !i.stroke.is_empty() {
                if let Some(g) = self.shape(i.stroke) {
                    self.ctx.DrawGeometry(&g, self.paint(c), i.weight.max(1.45 / k) + bold, &self.round);
                }
            }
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
            self.push_opacity(r.center(size * 1.7, size * 1.7), clear);
        }
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x - 12.0 * k, m32: y - 12.0 * k });
        let nothing = Color::default();
        for p in parts {
            let cut = p.cut && !own;
            let c = if cut { nothing } else { p.color.filter(|_| own).unwrap_or(c).fade(p.solid) };
            let Some(g) = self.shape_as(p.path, p.winding) else { continue };
            unsafe {
                let rub = |on: bool| self.ctx.SetPrimitiveBlend(if on { D2D1_PRIMITIVE_BLEND_COPY } else { D2D1_PRIMITIVE_BLEND_SOURCE_OVER });
                rub(cut);
                if p.pen > 0.0 {
                    self.ctx.DrawGeometry(&g, self.paint(c), p.line(thick).max(1.0 / k), if p.round { Some(&self.round) } else { None });
                } else if grows(p) && grow < 0.0 {
                    // Its edge is rubbed off, and nothing of what's under it.
                    self.push_opacity(rect(-8.0, -8.0, 40.0, 40.0), 1.0);
                    self.ctx.FillGeometry(&g, self.paint(c), None);
                    rub(true);
                    self.ctx.DrawGeometry(&g, self.paint(nothing), -grow, &self.round);
                    rub(false);
                    self.pop_layer();
                } else {
                    self.ctx.FillGeometry(&g, self.paint(c), None);
                    if grows(p) && grow > 0.0 {
                        self.ctx.DrawGeometry(&g, self.paint(c), grow, &self.round);
                    }
                }
                rub(false);
            }
        }
        self.pop_move();
        if sheet {
            self.pop_layer();
        }
    }

    /// What a picture covers, in one color.
    pub fn stencil(&self, img: &Image, r: Rect, c: Color) {
        let s = (r.w / img.w).min(r.h / img.h);
        let m = Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + (r.w - img.w * s) / 2.0, m32: r.y + (r.h - img.h * s) / 2.0 };
        let mut brush = None;
        self.bitmap_brush(&img.bitmap, m, 1.0, |_, b| brush = b.cast().ok());
        self.layer(r, None, 1.0, brush);
        self.fill(r, 0.0, c);
        self.pop_layer();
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
        let shape = self.shape(path).and_then(|g| g.cast().ok());
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        self.layer(rect(-90.0, -98.0, 180.0, 166.0), shape, 1.0, None);
        self.pop_move();
    }

    /// Yield's mark, as wide as `r`.
    pub fn mark(&mut self, r: Rect, c: Color) {
        let k = (r.w / 171.92).min(r.h / 158.0);
        let (x, y) = r.mid();
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        if let Some(g) = self.shape(crate::icons::MARK) {
            unsafe { self.ctx.FillGeometry(&g, self.paint(c), None) };
        }
        self.pop_move();
    }
}

/// The weights as they come out: Windows draws its semibold as this one.
fn weight(w: u16) -> i32 {
    if matches!(w, 500 | 600) { 500 } else { w as i32 }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }
}

/// A path on its way to being a shape.
struct Drawn(ID2D1GeometrySink);

impl Pen for Drawn {
    fn begin(&mut self, at: (f32, f32)) {
        unsafe { self.0.BeginFigure(pt(at.0, at.1), D2D1_FIGURE_BEGIN_FILLED) };
    }
    fn line(&mut self, to: (f32, f32)) {
        unsafe { self.0.AddLine(pt(to.0, to.1)) };
    }
    fn curve(&mut self, a: (f32, f32), b: (f32, f32), to: (f32, f32)) {
        unsafe { self.0.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(a.0, a.1), point2: pt(b.0, b.1), point3: pt(to.0, to.1) }) };
    }
    fn arc(&mut self, radii: (f32, f32), turn: f32, large: bool, clockwise: bool, to: (f32, f32)) {
        unsafe {
            self.0.AddArc(&D2D1_ARC_SEGMENT {
                point: pt(to.0, to.1),
                size: D2D_SIZE_F { width: radii.0, height: radii.1 },
                rotationAngle: turn,
                sweepDirection: if clockwise { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
        }
    }
    fn end(&mut self, closed: bool) {
        unsafe { self.0.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN }) };
    }
}

// ---------------------------------------------------------------- picture files, through Windows

thread_local! {
    static WIC: RefCell<Option<IWICImagingFactory>> = const { RefCell::new(None) };
}

fn wic() -> Option<IWICImagingFactory> {
    WIC.with(|w| {
        if w.borrow().is_none() {
            *w.borrow_mut() = unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
            };
        }
        w.borrow().clone()
    })
}

/// This thread reads no more pictures.
pub fn done_decoding() {
    WIC.with(|w| w.take());
}

/// Reads a picture, made smaller so its short side is about `size` (0: as it is).
pub fn decode(bytes: &[u8], size: u32) -> Option<Pixels> {
    unsafe {
        let wic = wic()?;
        let stream = wic.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        let mut source: IWICBitmapSource = frame.cast().ok()?;
        let short = w.min(h);
        if size > 0 && short > size {
            (w, h) = ((w as u64 * size as u64 / short as u64).max(1) as u32, (h as u64 * size as u64 / short as u64).max(1) as u32);
            let scaler = wic.CreateBitmapScaler().ok()?;
            scaler.Initialize(&source, w, h, WICBitmapInterpolationModeFant).ok()?;
            source = scaler.cast().ok()?;
        }
        let convert = wic.CreateFormatConverter().ok()?;
        convert.Initialize(&source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut data = vec![0u8; (w * h * 4) as usize];
        convert.CopyPixels(std::ptr::null(), w * 4, &mut data).ok()?;
        Some(Pixels { data, w, h })
    }
}

/// Icons in white, as Windows wants them for its own buttons. (Not in the middle of a frame.)
pub fn icons_for_windows(g: &Gfx, all: &[&Icon], size: u32) -> Vec<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};
    let mut g = g.twin();
    all.iter().filter_map(|i| {
        let target = g.shot_begin(size, size, 1.0);
        g.clear(Color::rgb(0.0, 0.0, 0.0).alpha(0.0));
        g.icon(i, rect(0.0, 0.0, size as f32, size as f32), size as f32 * 0.8, Color::rgb(1.0, 1.0, 1.0));
        let p = g.shot_end(target, size, size);
        unsafe {
            let color = CreateBitmap(size as i32, size as i32, 1, 32, Some(p.data.as_ptr() as _));
            let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
            let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() }).ok();
            let _ = (DeleteObject(color.into()), DeleteObject(mask.into()));
            icon
        }
    }).collect()
}

pub fn save_png(p: &Pixels, path: &str) -> Result<()> {
    unsafe {
        let wic = wic().expect("Windows' picture reader");
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&windows::core::HSTRING::from(path), 0x4000_0000)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(p.w, p.h)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(p.h, p.w * 4, &p.data)?;
        frame.Commit()?;
        encoder.Commit()
    }
}
