// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Drawing, with Direct2D and DirectWrite on the graphics card. Sizes are in points (1/96 inch): the screen's scale
//! is taken care of here.

use crate::icons::{Icon, Part};
use crate::redraw::{Changed, List, Mask, Op, Paint, Piece, Px, changed, floating};
use crate::space::Seen;
use std::cell::{OnceCell, RefCell};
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
use windows_numerics::{Matrix4x4, Vector2};

pub use crate::basics::*;

impl Surface {
    /// What's in the window isn't known any more: the next frames are whole ones.
    pub fn forget(&mut self) {
        self.good = 0;
    }
}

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
    ink: OnceCell<Option<Rect>>,
}

impl Laid {
    /// Where there's ink, from where it's drawn: letters can reach out of their line.
    pub fn ink(&self) -> Option<Rect> {
        *self.ink.get_or_init(|| unsafe {
            let o = self.layout.GetOverhangMetrics().ok()?;
            let (w, h) = (self.layout.GetMaxWidth(), self.layout.GetMaxHeight());
            Some(rect(-o.left, -o.top, w + o.left + o.right, h + o.top + o.bottom).inset(-2.0))
        })
    }
}

/// A picture on the graphics card.
#[derive(Clone)]
pub struct Image {
    bitmap: ID2D1Bitmap1,
    pub w: f32,
    pub h: f32,
}

/// A shape made of closed lines, and where it is.
pub struct Outline(ID2D1Geometry, Rect);

pub struct Surface {
    chain: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
    /// The picture that's on the screen now.
    shown: Option<ID2D1Bitmap1>,
    size: (u32, u32),
    /// For a window that can be seen through: what puts it on the screen.
    clear: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    /// The last frame, what was different in it, and how many of the window's two pictures are known to be whole. (Each frame
    /// goes on the picture before the last one.)
    last: Vec<Piece>,
    before: Changed,
    good: u8,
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
    faces: HashMap<u64, (Option<(IDWriteFontCollection, HSTRING)>, u64)>,
    dress: Rc<Dress>,
    solid: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    blur: ID2D1Effect,
    shapes: HashMap<*const u8, (ID2D1Geometry, Rect, u64)>,
    /// The frame that's being made, piece by piece.
    list: RefCell<List>,
    spare: Vec<Piece>,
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
    /// The last frame's scene is still on them.
    held: bool,
    /// The last frame that needed those three. They're as large as the window: they go when nothing floats over it any more.
    floated: u64,
    pub tickers: Tickers,
    /// What's under the pointer, or picked: long words in there travel.
    pub live: Vec<Rect>,
    /// Where drawing started from: `live` is told from there.
    base: (f32, f32),
}

/// How far something shows through the glass that floats over it, blurred as `draw_frame` does it: three times the blur, at a
/// quarter of the size, and a little for making it smaller and larger again.
const GLASS: f32 = 4.5 * 3.0 * 4.0 + 16.0;

fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

impl Gfx {
    /// What draws, and whether that's only the processor.
    pub fn card(&self) -> (String, bool) {
        let ask = || unsafe { self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc() };
        ask().map_or_else(|e| (e.to_string(), false), |d| {
            let end = d.Description.iter().position(|c| *c == 0).unwrap_or(0);
            (String::from_utf16_lossy(&d.Description[..end]), d.VendorId == 0x1414 && d.DeviceId == 0x8C)
        })
    }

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
                list: List::new(1.0, vec![]).into(),
                spare: vec![],
                texts: HashMap::new(),
                kept: HashMap::new(),
                fades: RefCell::default(),
                frame: 0,
                scale: 1.0,
                moves: vec![IDENTITY],
                scene: None,
                small: None,
                frosted: None,
                held: false,
                floated: 0,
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
            faces: self.faces.iter().map(|(key, (f, _))| (*key, (f.clone(), 0))).collect(),
            dress: self.dress.clone(),
            device: self.device.clone(),
            factory: self.factory.clone(),
            solid: self.solid.clone(),
            round: self.round.clone(),
            blur: self.blur.clone(),
            ctx: self.ctx.clone(),
            shapes: HashMap::new(),
            list: List::new(1.0, vec![]).into(),
            spare: vec![],
            texts: HashMap::new(),
            kept: HashMap::new(),
            fades: RefCell::default(),
            frame: 0,
            scale: 1.0,
            moves: vec![IDENTITY],
            scene: None,
            small: None,
            frosted: None,
            held: false,
            floated: 0,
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
            Ok(Surface { chain, target: None, shown: None, size: (w, h), clear: None, last: vec![], before: Changed::All, good: 0 })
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
            Ok(Surface { chain, target: None, shown: None, size: (w, h), clear: Some((d, target, v)), last: vec![], before: Changed::All, good: 0 })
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
                (s.last, s.good) = (vec![], 0);
                self.ctx.SetTarget(None);
                (s.target, s.shown) = (None, None);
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
            *self.list.get_mut() = List::new(self.scale, std::mem::take(&mut self.spare));
        }
    }

    /// One more piece of the frame.
    fn put(&self, op: Op) {
        self.list.borrow_mut().put(op, *self.moves.last().unwrap());
    }

    /// False if the graphics card was lost: everything has to be made again.
    pub fn end(&mut self, s: &mut Surface) -> bool {
        unsafe {
            let list = std::mem::replace(self.list.get_mut(), List::new(self.scale, vec![])).all;
            let ((w, h), scale) = (s.size, self.scale);
            // What changed in the scene, if something floats over it, and what changed in the window.
            let (under, now) = match (floating(&list), floating(&s.last)) {
                (None, None) => (Changed::All, changed(&s.last, &list, scale, w, h)),
                (Some(end), Some(was)) if self.held => {
                    let under = changed(&s.last[1..was], &list[1..end], scale, w, h);
                    let over = changed(&s.last[was..], &list[end..], scale, w, h);
                    let now = under.spread((GLASS * scale) as i32, w, h).and(&over);
                    (under, now)
                }
                _ => (Changed::All, Changed::All),
            };
            let mut both = now.and(&s.before);
            if both == Changed::All && now != Changed::All && s.good >= 2 && self.take_over(s) {
                both = now.clone();
            }
            match both {
                Changed::Only(places) if s.good >= 2 => {
                    self.draw_frame(&list, &under, &Changed::Only(places.clone()));
                    #[cfg(debug_assertions)]
                    if std::env::var_os("YIELD_CHECK_REDRAW").is_some() {
                        self.compare(s, &list, &places);
                    }
                }
                _ => {
                    self.draw_frame(&list, &under, &Changed::All);
                    s.good = (s.good + 1).min(2);
                }
            }
            self.held = floating(&list).is_some();
            self.spare = std::mem::replace(&mut s.last, list);
            s.before = now;
            let drawn = self.ctx.EndDraw(None, None).is_ok();
            self.tidy();
            if !drawn {
                return false;
            }
            let shown = s.chain.Present(1, DXGI_PRESENT(0));
            if shown != windows::Win32::Foundation::S_OK {
                s.good = 0; // (nobody sees it: whether it's kept isn't said)
            }
            shown.is_ok()
        }
    }

    /// The last frame was new all over, and little is different in this one: its picture is copied to where this one is
    /// drawn, instead of drawing all of it a second time. (A window has two pictures that take turns.)
    fn take_over(&self, s: &mut Surface) -> bool {
        let mut copy = || -> Result<()> {
            let Some(target) = &s.target else { return Err(windows::core::Error::empty()) };
            unsafe {
                if s.shown.is_none() {
                    let buffer: IDXGISurface = s.chain.GetBuffer(1)?;
                    s.shown = Some(self.ctx.CreateBitmapFromDxgiSurface(&buffer, Some(&self.props(D2D1_BITMAP_OPTIONS_CANNOT_DRAW, target.GetPixelFormat().alphaMode)))?);
                }
                self.ctx.Flush(None, None)?;
                target.CopyFromBitmap(None, s.shown.as_ref().unwrap(), None)
            }
        };
        copy().is_ok()
    }

    /// A frame: what changed in the scene that something floats over (if there's one), and what changed in the window.
    unsafe fn draw_frame(&self, all: &[Piece], under: &Changed, places: &Changed) {
        let draw = |all: &[Piece], places: &Changed| unsafe {
            match places {
                Changed::All => self.draw(all, None),
                Changed::Only(p) => self.draw_places(all, p),
            }
        };
        let Some(end) = floating(all) else { return draw(all, places) };
        unsafe {
            if let (Some(scene), Ok(back), true) = (&self.scene, self.ctx.GetTarget(), *under != Changed::Only(vec![])) {
                self.ctx.SetTarget(scene);
                draw(&all[1..end], under);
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
            }
        }
        draw(&all[end..], places);
    }

    /// Only these places of a frame.
    unsafe fn draw_places(&self, all: &[Piece], places: &[Px]) {
        if places.is_empty() {
            return;
        }
        let seen: Vec<Rect> = all.iter().map(|p| p.seen(self.scale)).collect();
        for p in places {
            let p = p.around(all, &seen);
            unsafe {
                self.ctx.SetTransform(&IDENTITY);
                let to = |v: i32| v as f32 / self.scale;
                self.ctx.PushAxisAlignedClip(&D2D_RECT_F { left: to(p.0), top: to(p.1), right: to(p.2), bottom: to(p.3) }, D2D1_ANTIALIAS_MODE_ALIASED);
                self.draw(all, Some((p, &seen)));
                self.ctx.PopAxisAlignedClip();
            }
        }
    }

    /// Draws what was written down: all of it, or what touches a place.
    unsafe fn draw(&self, all: &[Piece], only: Option<(Px, &[Rect])>) {
        // What's opened only for things that can't be seen there isn't opened at all.
        let (mut open, mut waiting): (Vec<bool>, Vec<usize>) = (vec![], vec![]);
        for (i, p) in all.iter().enumerate() {
            unsafe {
                match &p.op {
                    Op::Clip(_) | Op::Layer(..) => {
                        open.push(false);
                        waiting.push(i);
                    }
                    Op::Unclip | Op::Unlayer => {
                        if open.pop() == Some(false) {
                            waiting.pop();
                        } else if matches!(p.op, Op::Unclip) {
                            self.ctx.PopAxisAlignedClip();
                        } else {
                            self.ctx.PopLayer();
                        }
                    }
                    _ if only.is_some_and(|(place, seen)| !place.meets(&seen[i])) => {}
                    op => {
                        let n = open.len() - waiting.len();
                        open[n..].iter_mut().for_each(|o| *o = true);
                        waiting.drain(..).for_each(|w| self.open(&all[w]));
                        self.ctx.SetTransform(&p.m);
                        self.piece(op);
                    }
                }
            }
        }
    }

    unsafe fn open(&self, p: &Piece) {
        unsafe {
            self.ctx.SetTransform(&p.m);
            match &p.op {
                Op::Clip(r) => self.ctx.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE),
                Op::Layer(r, mask, opacity, brush) => {
                    let mask = match mask {
                        Mask::None => None,
                        Mask::Round(r, radius) => self.factory.cast::<ID2D1Factory>().and_then(|f| f.CreateRoundedRectangleGeometry(&rounded(*r, *radius))).ok().and_then(|g| g.cast().ok()),
                        Mask::Shape(g) => Some(g.clone()),
                    };
                    let p = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: r.d2d(),
                        geometricMask: std::mem::ManuallyDrop::new(mask),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: IDENTITY,
                        opacity: *opacity,
                        opacityBrush: std::mem::ManuallyDrop::new(brush.as_ref().and_then(|b| self.brush(b))),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    self.ctx.PushLayer(&p, None);
                    let _ = std::mem::ManuallyDrop::into_inner(p.geometricMask);
                    let _ = std::mem::ManuallyDrop::into_inner(p.opacityBrush);
                }
                _ => {}
            }
        }
    }

    fn brush(&self, p: &Paint) -> Option<ID2D1Brush> {
        unsafe {
            match p {
                Paint::Plain(c) => {
                    self.solid.SetColor(&c.d2d());
                    self.solid.cast().ok()
                }
                Paint::Fade(from, to, _, stops) => {
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(from.0, from.1), endPoint: pt(to.0, to.1) };
                    self.ctx.CreateLinearGradientBrush(&props, None, stops).ok()?.cast().ok()
                }
                Paint::Glow(at, far, _, stops) => {
                    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(at.0, at.1), gradientOriginOffset: pt(0.0, 0.0), radiusX: far.0, radiusY: far.1 };
                    self.ctx.CreateRadialGradientBrush(&props, None, stops).ok()?.cast().ok()
                }
                Paint::Picture(b, m, opacity) => {
                    let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
                    let look = D2D1_BRUSH_PROPERTIES { opacity: *opacity, transform: *m };
                    self.ctx.CreateBitmapBrush(b, Some(&props), Some(&look)).ok()?.cast().ok()
                }
            }
        }
    }

    unsafe fn piece(&self, op: &Op) {
        let c = &self.ctx;
        let rub = |on: bool| unsafe { c.SetPrimitiveBlend(if on { D2D1_PRIMITIVE_BLEND_COPY } else { D2D1_PRIMITIVE_BLEND_SOURCE_OVER }) };
        unsafe {
            match op {
                Op::Clear(color) => c.Clear(Some(&color.d2d())),
                Op::Box(r, radius, p) => {
                    let Some(b) = self.brush(p) else { return };
                    if *radius >= 0.0 { c.FillRoundedRectangle(&rounded(*r, *radius), &b) } else { c.FillRectangle(&r.d2d(), &b) }
                }
                Op::Edge(r, radius, width, p) => {
                    let Some(b) = self.brush(p) else { return };
                    c.DrawRoundedRectangle(&rounded(*r, *radius), &b, *width, None);
                }
                Op::Dot(x, y, r, color) => c.FillEllipse(&D2D1_ELLIPSE { point: pt(*x, *y), radiusX: *r, radiusY: *r }, self.paint(*color)),
                Op::Line(a, b, width, color) => c.DrawLine(pt(a.0, a.1), pt(b.0, b.1), self.paint(*color), *width, &self.round),
                Op::Lines(points, how, color) => {
                    let Ok(g) = self.line_shape(points, how.err()) else { return };
                    match how {
                        Ok(width) => c.DrawGeometry(&g, self.paint(*color), *width, &self.round),
                        Err(_) => c.FillGeometry(&g, self.paint(*color), None),
                    }
                }
                Op::Blocks(all, pen, color) => {
                    let Ok(g) = self.block_shape(all) else { return };
                    c.FillGeometry(&g, self.paint(*color), None);
                    c.DrawGeometry(&g, self.paint(*color), *pen, &self.round);
                }
                Op::Fill(g, _, p, away) => {
                    let Some(b) = self.brush(p) else { return };
                    rub(*away);
                    c.FillGeometry(g, &b, None);
                    rub(false);
                }
                Op::Draw(g, _, width, round, p, away) => {
                    let Some(b) = self.brush(p) else { return };
                    rub(*away);
                    c.DrawGeometry(g, &b, *width, if *round { Some(&self.round) } else { None });
                    rub(false);
                }
                Op::Words(l, at, p, colorful) => {
                    let Some(b) = self.brush(p) else { return };
                    c.DrawTextLayout(pt(at.0, at.1), &l.layout, &b, if *colorful { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT } else { D2D1_DRAW_TEXT_OPTIONS_NONE });
                }
                Op::Picture(b, r, opacity, how) => c.DrawBitmap(b, Some(&r.d2d()), *opacity, *how, None, None),
                Op::Soft(b, sigma) => {
                    self.set_blur(b, *sigma, true);
                    if let Ok(out) = self.blur.GetOutput() {
                        c.DrawImage(&out, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                    }
                    self.blur.SetInput(0, None, false);
                }
                Op::Space(b, seen, opacity, how) => {
                    let (size, m) = (b.GetSize(), &seen.0);
                    let (w, h) = (size.width, size.height);
                    let m = Matrix4x4 { m11: m[0] / w, m12: m[3] / w, m14: m[6] / w, m21: m[1] / h, m22: m[4] / h, m24: m[7] / h, m33: 1.0, m41: m[2], m42: m[5], m44: m[8], ..Default::default() };
                    c.DrawBitmap(b, Some(&rect(0.0, 0.0, w, h).d2d()), *opacity, *how, None, Some(&m));
                }
                // The scene, as it is.
                Op::Unscene => {
                    if let Some(s) = &self.scene {
                        c.DrawBitmap(s, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                    }
                }
                Op::Clip(_) | Op::Unclip | Op::Layer(..) | Op::Unlayer | Op::Scene => {}
            }
        }
    }

    /// For tests: whether what's in the window now is what drawing all of it would have made. (Drawing all of it twice is
    /// the measure.)
    #[cfg(debug_assertions)]
    unsafe fn compare(&self, s: &Surface, all: &[Piece], places: &[Px]) {
        thread_local! { static SUM: RefCell<[usize; 7]> = const { RefCell::new([0; 7]) }; }
        let Some(target) = &s.target else { return };
        let look = || -> Result<[(usize, usize, Px); 2]> {
            unsafe {
                let size = D2D_SIZE_U { width: s.size.0.max(1), height: s.size.1.max(1) };
                let alpha = target.GetPixelFormat().alphaMode;
                let whole = || -> Result<ID2D1Bitmap1> {
                    let b = self.ctx.CreateBitmap(size, None, 0, &self.props(D2D1_BITMAP_OPTIONS_TARGET, alpha))?;
                    self.ctx.SetTarget(&b);
                    self.draw_frame(all, &Changed::All, &Changed::All);
                    Ok(b)
                };
                let (one, two) = (whole()?, whole()?);
                self.ctx.SetTarget(target);
                self.ctx.Flush(None, None)?;
                let read = |b: &ID2D1Bitmap1| -> Result<Vec<u8>> {
                    let copy = self.ctx.CreateBitmap(size, None, 0, &self.props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, alpha))?;
                    copy.CopyFromBitmap(None, b, None)?;
                    let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
                    let data = (0..size.height as usize).flat_map(|y| std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), size.width as usize * 4).to_vec()).collect();
                    copy.Unmap()?;
                    Ok(data)
                };
                let (a, one, two) = (read(target)?, read(&one)?, read(&two)?);
                Ok([(&a, &one), (&two, &one)].map(|(a, b)| {
                    let (mut n, mut most, mut to) = (0, 0, Px(i32::MAX, i32::MAX, 0, 0));
                    for (i, (a, b)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
                        let d = (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap() as usize;
                        if d > 0 {
                            let (x, y) = (i as i32 % size.width as i32, i as i32 / size.width as i32);
                            (n, most, to) = (n + 1, d.max(most), Px(to.0.min(x), to.1.min(y), to.2.max(x + 1), to.3.max(y + 1)));
                        }
                    }
                    (n, most, to)
                }))
            }
        };
        match look() {
            Ok([(n, most, to), (n2, most2, _)]) => SUM.with(|s| {
                let mut s = s.borrow_mut();
                *s = [s[0] + 1, s[1] + usize::from(n > 0), s[2] + n, s[3].max(most), s[4] + usize::from(n2 > 0), s[5] + n2, s[6].max(most2)];
                if most > 8 || n > 400 {
                    println!("redraw: frame {}: {n} pixels are off, by {most} at most, in {to:?}; drawn again: {places:?}", s[0]);
                }
                if s[0] % 100 == 0 {
                    println!("redraw: {} frames compared, {} not the same ({} pixels, by {} at most); all drawn twice: {} not the same ({} pixels, by {} at most)", s[0], s[1], s[2], s[3], s[4], s[5], s[6]);
                }
            }),
            Err(e) => println!("redraw: can't compare: {e}"),
        }
    }

    fn tidy(&mut self) {
        let now = self.frame;
        if now % 32 == 0 {
            // A line that's laid out takes a few KB. Scrolling back finds them again, but not a thousand of them.
            let long = if self.texts.len() > 500 { 45 } else { 240 };
            self.texts.retain(|_, (_, used)| now - *used < long);
        }
        if now % 512 == 0 {
            // Shapes that weren't on the screen for a while, and fonts that nothing is written in any more (all of them were
            // on the page Fonts).
            let worn: Vec<u64> = self.dress.kinds.iter().filter_map(|k| k.font.as_ref()).map(|f| f.key).collect();
            self.shapes.retain(|_, (_, _, used)| now - *used < 1500);
            self.faces.retain(|key, (_, used)| now - *used < 1500 || worn.contains(key));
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
                let list = std::mem::replace(self.list.get_mut(), List::new(self.scale, vec![]));
                self.draw_frame(&list.all, &Changed::All, &Changed::All);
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
                self.held = false;
            }
        }
        self.put(Op::Scene);
    }

    /// Back to the window, with the scene on it and its blurred copy ready.
    pub fn scene_end(&mut self) {
        self.put(Op::Unscene);
    }

    fn scene_drop(&mut self) {
        (self.scene, self.small, self.frosted) = (None, None, None);
        self.held = false;
    }

    /// The scene, blurred, inside a rounded shape.
    pub fn frost(&mut self, r: Rect, radius: f32, opacity: f32) {
        let Some(small) = self.frosted.clone() else { return };
        // The glass stays where it is on the screen, whatever moves on top of it.
        let m = *self.moves.last().unwrap();
        let back = Matrix3x2 { m11: 4.0 / m.m11, m12: 0.0, m21: 0.0, m22: 4.0 / m.m22, m31: -m.m31 / m.m11, m32: -m.m32 / m.m22 };
        self.put(Op::Box(r, radius, Paint::Picture(small, back, opacity)));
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
        let (bitmap, at) = (img.bitmap.clone(), at.shift(area.x, area.y));
        self.put(Op::Picture(bitmap, at, opacity, D2D1_INTERPOLATION_MODE_LINEAR));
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
            let moves = std::mem::replace(&mut self.moves, vec![moved(pad - area.x, pad - area.y)]);
            let live = std::mem::take(&mut self.live); // (a picture stands still)
            let frame = std::mem::replace(self.list.get_mut(), List::new(self.scale, vec![]));
            draw(self);
            let list = std::mem::replace(self.list.get_mut(), frame);
            (self.live, self.moves) = (live, moves);
            self.ctx.SetTarget(&sharp);
            self.ctx.Clear(None);
            self.draw(&list.all, None);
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
        self.put(Op::Clear(c));
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.put(Op::Box(r, if radius > 0.0 { radius } else { -1.0 }, Paint::Plain(c)));
    }

    /// An edge, inside the shape.
    pub fn edge(&self, r: Rect, radius: f32, width: f32, c: Color) {
        if c.a > 0.0 {
            self.put(Op::Edge(r.inset(width / 2.0), radius - width / 2.0, width, Paint::Plain(c)));
        }
    }

    /// An edge that's lit from the top, like a pane of glass.
    pub fn edge_fade(&self, r: Rect, radius: f32, stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient((0.0, r.y), (0.0, r.bottom()), stops) {
            self.put(Op::Edge(r.inset(0.5), radius - 0.5, 1.0, p));
        }
    }

    /// The same, this thick.
    pub fn edge_fade_of(&self, r: Rect, radius: f32, width: f32, stops: &[(f32, Color)]) {
        self.edge_across(r, radius, width, (0.0, r.y), (0.0, r.bottom()), stops);
    }

    /// An edge whose light goes from one point to another.
    pub fn edge_across(&self, r: Rect, radius: f32, width: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient(from, to, stops) {
            self.put(Op::Edge(r.inset(width / 2.0), radius - width / 2.0, width, p));
        }
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        self.put(Op::Dot(x, y, r, c));
    }

    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        self.put(Op::Line(a, b, width, c));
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
        if points.len() < 2 {
            return;
        }
        if let Some((y, fill)) = under {
            self.put(Op::Lines(points.into(), Err(y), fill));
        }
        self.put(Op::Lines(points.into(), Ok(width), c));
    }

    /// A line through all points, or what's between it and a height.
    unsafe fn line_shape(&self, points: &[(f32, f32)], close: Option<f32>) -> Result<ID2D1PathGeometry> {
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
    }

    fn stops(&self, stops: &[(f32, Color)]) -> Option<(u64, ID2D1GradientStopCollection)> {
        if stops.is_empty() {
            return None; // (Direct2D doesn't take that well)
        }
        let mut h = DefaultHasher::new();
        for (at, c) in stops {
            [*at, c.r, c.g, c.b, c.a].map(f32::to_bits).hash(&mut h);
        }
        let key = h.finish();
        if let Some((s, used)) = self.fades.borrow_mut().get_mut(&key) {
            *used = self.frame;
            return Some((key, s.clone()));
        }
        let all: Vec<_> = stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: *at, color: c.d2d() }).collect();
        let made = unsafe { self.ctx.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&all, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()? };
        self.fades.borrow_mut().insert(key, (made.clone(), self.frame));
        Some((key, made))
    }

    fn gradient(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) -> Option<Paint> {
        self.stops(stops).map(|(key, s)| Paint::Fade(from, to, key, s))
    }

    pub fn fill_fade(&self, r: Rect, radius: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient(from, to, stops) {
            self.put(Op::Box(r, radius.max(0.0), p));
        }
    }

    pub fn glow(&self, x: f32, y: f32, rx: f32, ry: f32, area: Rect, c: Color) {
        if let Some((key, stops)) = self.stops(&[(0.0, c), (1.0, c.alpha(0.0))]) {
            self.put(Op::Box(area, -1.0, Paint::Glow((x, y), (rx, ry), key, stops)));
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
    }

    pub fn pop_move(&mut self) {
        self.moves.pop();
    }

    pub fn push_clip(&self, r: Rect) {
        self.put(Op::Clip(r));
    }

    pub fn pop_clip(&self) {
        self.put(Op::Unclip);
    }

    pub fn push_round(&self, r: Rect, radius: f32, opacity: f32) {
        self.put(Op::Layer(r, Mask::Round(r, radius), opacity, None));
    }

    pub fn push_opacity(&self, r: Rect, opacity: f32) {
        self.put(Op::Layer(r, Mask::None, opacity, None));
    }

    /// Fades out towards the edges (how far, at the start and the end of the rectangle).
    pub fn push_fade(&self, r: Rect, sideways: bool, start: f32, end: f32) {
        let long = if sideways { r.w } else { r.h }.max(1.0);
        let (on, off) = (Color::rgb(0.0, 0.0, 0.0), Color::default());
        let stops = [(0.0, if start > 0.0 { off } else { on }), ((start / long).min(0.5), on), (1.0 - (end / long).min(0.5), on), (1.0, if end > 0.0 { off } else { on })];
        let to = if sideways { (r.right(), r.y) } else { (r.x, r.bottom()) };
        self.put(Op::Layer(r, Mask::None, 1.0, self.gradient((r.x, r.y), to, &stops)));
    }

    pub fn pop_layer(&self) {
        self.put(Op::Unlayer);
    }

    // ---------------------------------------------------------------- pictures

    pub fn upload(&self, p: &Pixels) -> Option<Image> {
        let props = D2D1_BITMAP_PROPERTIES1 { dpiX: 96.0, dpiY: 96.0, ..self.props(D2D1_BITMAP_OPTIONS_NONE, D2D1_ALPHA_MODE_PREMULTIPLIED) };
        let bitmap = unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.data.as_ptr() as _), p.w * 4, &props).ok()? };
        Some(Image { bitmap, w: p.w as f32, h: p.h as f32 })
    }

    /// Fills a rounded shape with a picture, cut to fit.
    pub fn image(&self, img: &Image, r: Rect, radius: f32, opacity: f32) {
        let s = (r.w / img.w).max(r.h / img.h);
        let m = Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + (r.w - img.w * s) / 2.0, m32: r.y + (r.h - img.h * s) / 2.0 };
        self.put(Op::Box(r, if radius > 0.0 { radius } else { -1.0 }, Paint::Picture(img.bitmap.clone(), m, opacity)));
    }

    /// Fills a rounded shape with what a picture has there when it's spread over `over`.
    pub fn image_at(&self, img: &Image, r: Rect, radius: f32, over: Rect, opacity: f32) {
        let m = Matrix3x2 { m11: over.w / img.w, m12: 0.0, m21: 0.0, m22: over.h / img.h, m31: over.x, m32: over.y };
        self.put(Op::Box(r, if radius > 0.0 { radius } else { -1.0 }, Paint::Picture(img.bitmap.clone(), m, opacity)));
    }

    /// The same along an outline, in a line this wide.
    pub fn image_along(&self, img: &Image, o: &Outline, width: f32, over: Rect, opacity: f32) {
        let m = Matrix3x2 { m11: over.w / img.w, m12: 0.0, m21: 0.0, m22: over.h / img.h, m31: over.x, m32: over.y };
        self.put(Op::Draw(o.0.clone(), o.1, width, true, Paint::Picture(img.bitmap.clone(), m, opacity), false));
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
        self.put(Op::Soft(img.bitmap.clone(), sigma / s));
        self.pop_move();
        self.pop_layer();
    }

    /// Stretched over everything, as smooth as can be (a tiny picture, as a background).
    pub fn image_smooth(&self, img: &Image, r: Rect, opacity: f32) {
        self.put(Op::Picture(img.bitmap.clone(), r, opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC));
    }

    /// A tiny picture that hangs in space. (A soft one has nothing on it that would need more care. The best way Direct2D
    /// has to make pictures larger isn't there for ones that are turned.)
    pub fn image_in_space(&self, img: &Image, seen: &Seen, soft: bool, opacity: f32) {
        self.put(Op::Space(img.bitmap.clone(), *seen, opacity, if soft { D2D1_INTERPOLATION_MODE_LINEAR } else { D2D1_INTERPOLATION_MODE_CUBIC }));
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
        if let Some((f, used)) = self.faces.get_mut(&font.key) {
            *used = self.frame;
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
        self.faces.insert(font.key, (face.clone(), self.frame));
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
            // Arabic and Hebrew: dots, brackets and foreign words get the places they have in a line that's read from the right.
            let back = rtl(text) == Some(true);
            let chars: Vec<u16> = back.then_some(0x202B).into_iter().chain(text.encode_utf16()).chain(back.then_some(0x202C)).collect();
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
            Ok(Laid { layout, w: m.widthIncludingTrailingWhitespace, h: m.height, line_count: m.lineCount, ink: OnceCell::new() })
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
        if too_long {
            let end = x + r.w / stretch;
            let fade = (r.w / stretch * 0.4).min(28.0);
            self.push_clip(rect(x - 2.0, y - 4.0, end - x + 2.0, l.h + 8.0));
            if let Some(p) = self.gradient((end - fade, 0.0), (end, 0.0), &[(0.0, c), (1.0, c.alpha(0.0))]) {
                self.put(Op::Words(l.clone(), (x, y), p, false));
            }
            self.pop_clip();
        } else {
            self.put(Op::Words(l.clone(), (x, y), Paint::Plain(c), true));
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
        let back = rtl(text) == Some(true);
        let l = self.lay(if back { text.trim_end() } else { text }, f, 0.0);
        if part <= 0.0 || part >= 1.0 {
            return self.put(Op::Words(l, (x, y), Paint::Plain(if part <= 0.0 { dim } else { lit }), false));
        }
        let soft = (f.size * 0.55).min(l.w.max(8.0));
        // (It goes the way the word is read.)
        let (edge, soft) = if back { (x + l.w + soft - (l.w + soft) * part, -soft) } else { (x - soft + (l.w + soft) * part, soft) };
        if let Some(p) = self.gradient((edge, 0.0), (edge + soft, 0.0), &[(0.0, lit), (1.0, dim)]) {
            self.put(Op::Words(l, (x, y), p, false));
        }
    }

    /// Where the letter at `at` (in characters) starts.
    pub fn caret(&mut self, text: &str, f: &Font, at: usize) -> f32 {
        let head: String = text.chars().take(at).collect();
        if head.is_empty() { 0.0 } else { self.measure(&head, f, 0.0).0 }
    }

    // ---------------------------------------------------------------- icons

    fn shape(&mut self, path: &'static str) -> Option<(ID2D1Geometry, Rect)> {
        self.shape_as(path, false)
    }

    fn shape_as(&mut self, path: &'static str, winding: bool) -> Option<(ID2D1Geometry, Rect)> {
        let key = path.as_ptr();
        if !self.shapes.contains_key(&key) {
            let g = unsafe { self.factory.cast::<ID2D1Factory>().ok()?.CreatePathGeometry().ok()? };
            let mut pen = Drawn(unsafe { g.Open().ok()? });
            if winding {
                unsafe { pen.0.SetFillMode(D2D1_FILL_MODE_WINDING) };
            }
            parse(path, &mut pen);
            let _ = unsafe { pen.0.Close() };
            let b = unsafe { g.GetBounds(None).ok()? };
            self.shapes.insert(key, (g.cast().ok()?, rect(b.left, b.top, b.right - b.left, b.bottom - b.top), 0));
        }
        let now = self.frame;
        self.shapes.get_mut(&key).map(|(g, b, used)| {
            *used = now;
            (g.clone(), *b)
        })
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
            let b = g.GetBounds(None).ok()?;
            Some(Outline(g.cast().ok()?, rect(b.left, b.top, b.right - b.left, b.bottom - b.top)))
        }
    }

    /// Filled from top to bottom.
    pub fn fill_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient((0.0, top), (0.0, bottom), stops) {
            self.put(Op::Fill(o.0.clone(), o.1, p, false));
        }
    }

    /// Its line, one point wide.
    pub fn edge_outline(&self, o: &Outline, top: f32, bottom: f32, stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient((0.0, top), (0.0, bottom), stops) {
            self.put(Op::Draw(o.0.clone(), o.1, 1.0, false, p, false));
        }
    }

    /// The same, this wide.
    pub fn edge_outline_of(&self, o: &Outline, top: f32, bottom: f32, width: f32, stops: &[(f32, Color)]) {
        if let Some(p) = self.gradient((0.0, top), (0.0, bottom), stops) {
            self.put(Op::Draw(o.0.clone(), o.1, width, true, p, false));
        }
    }

    /// Only what's inside of it is drawn, until `pop_layer`.
    pub fn push_outline(&self, r: Rect, o: &Outline) {
        self.put(Op::Layer(r, Mask::Shape(o.0.clone()), 1.0, None));
    }

    /// Closed shapes as one, filled and drawn round with a round pen (which gives them their size and corners).
    pub fn rounded_shapes(&self, shapes: &[[(f32, f32); 4]], pen: f32, c: Color) {
        if !shapes.is_empty() {
            self.put(Op::Blocks(shapes.into(), pen, c));
        }
    }

    unsafe fn block_shape(&self, shapes: &[[(f32, f32); 4]]) -> Result<ID2D1PathGeometry> {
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
        if !i.fill.is_empty() {
            if let Some((g, b)) = self.shape(i.fill) {
                self.put(Op::Fill(g.clone(), b, Paint::Plain(c), false));
                if bold > 0.0 {
                    self.put(Op::Draw(g, b, bold * 0.6, true, Paint::Plain(c), false));
                }
            }
        }
        if !i.stroke.is_empty() {
            if let Some((g, b)) = self.shape(i.stroke) {
                self.put(Op::Draw(g, b, i.weight.max(1.45 / k) + bold, true, Paint::Plain(c), false));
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
            let Some((g, b)) = self.shape_as(p.path, p.winding) else { continue };
            let c = Paint::Plain(c);
            if p.pen > 0.0 {
                self.put(Op::Draw(g, b, p.line(thick).max(1.0 / k), p.round, c, cut));
            } else if grows(p) && grow < 0.0 {
                // Its edge is rubbed off, and nothing of what's under it.
                self.push_opacity(rect(-8.0, -8.0, 40.0, 40.0), 1.0);
                self.put(Op::Fill(g.clone(), b, c, cut));
                self.put(Op::Draw(g, b, -grow, true, Paint::Plain(nothing), true));
                self.pop_layer();
            } else {
                self.put(Op::Fill(g.clone(), b, c.clone(), cut));
                if grows(p) && grow > 0.0 {
                    self.put(Op::Draw(g, b, grow, true, c, cut));
                }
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
        self.put(Op::Layer(r, Mask::None, 1.0, Some(Paint::Picture(img.bitmap.clone(), m, 1.0))));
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
        let shape = self.shape(path).map_or(Mask::None, |g| Mask::Shape(g.0));
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        self.put(Op::Layer(rect(-90.0, -98.0, 180.0, 166.0), shape, 1.0, None));
        self.pop_move();
    }

    /// Yield's mark, as wide as `r`.
    pub fn mark(&mut self, r: Rect, c: Color) {
        let k = (r.w / 171.92).min(r.h / 158.0);
        let (x, y) = r.mid();
        self.push_move(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + 15.0 * k });
        if let Some((g, b)) = self.shape(crate::icons::MARK) {
            self.put(Op::Fill(g, b, Paint::Plain(c), false));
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
