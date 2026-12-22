// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! How drawings get onto windows on Linux: through the graphics card (OpenGL), or without one as pictures handed to X11.

use super::x::Cut;
use crate::gfx::{self, Device, Screen};
use glutin::config::{Config, ConfigSurfaceTypes, ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, PossiblyCurrentGlContext};
use glutin::display::{Display, DisplayApiPreference, GetGlDisplay, GlDisplay};
use glutin::platform::x11::X11GlConfigExt;
use glutin::surface::{GlSurface, PbufferSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use skia_safe::gpu::{self, DirectContext, SurfaceOrigin, gl::FramebufferInfo};
use skia_safe::{AlphaType, ColorType, ImageInfo};
use std::cell::RefCell;
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{ConnectionExt, CreateGCAux, ImageFormat};

/// The graphics card, for all windows.
pub struct Card {
    config: Config,
    /// The one everything is drawn with now. (It's made again after Yield was out of sight.)
    context: RefCell<Option<Rc<PossiblyCurrentContext>>>,
}

/// Goes with the context it was made for.
struct Held {
    card: Rc<Card>,
    context: Option<Rc<PossiblyCurrentContext>>,
    _small: Option<Surface<PbufferSurface>>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut now = self.card.context.borrow_mut();
        if now.as_ref().zip(self.context.as_ref()).is_some_and(|(a, b)| Rc::ptr_eq(a, b)) {
            *now = None;
        }
        if let Some(c) = &self.context {
            let _ = c.make_not_current_in_place();
        }
    }
}

impl Card {
    pub fn new(display: &impl HasDisplayHandle) -> Result<Rc<Card>, String> {
        let raw = display.display_handle().map_err(|e| e.to_string())?.as_raw();
        let open = |how| unsafe { Display::new(raw, how) }.map_err(|e| e.to_string());
        let register = || Box::new(winit::platform::x11::register_xlib_error_hook as fn(_));
        let on_x = matches!(raw, winit::raw_window_handle::RawDisplayHandle::Xlib(_) | winit::raw_window_handle::RawDisplayHandle::Xcb(_));
        let mut why = String::new();
        // Something to see through is worth more than which of the two ways it is: a driver may only have it in one.
        for (clear, glx) in [(true, false), (true, true), (false, false), (false, true)].into_iter().filter(|w| on_x || !w.1) {
            let way = if glx { DisplayApiPreference::Glx(register()) } else { DisplayApiPreference::Egl };
            match open(way).and_then(|d| Card::pick(&d, clear)) {
                Ok(config) => {
                    let me = Rc::new(Card { config, context: RefCell::new(None) });
                    // (Better to know now, while there's still another way.)
                    match me.make() {
                        Ok(_) => return Ok(me),
                        Err(e) => why = e,
                    }
                }
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// Colors with a see-through part, so windows can have a shape of their own.
    fn pick(d: &Display, clear: bool) -> Result<Config, String> {
        for kinds in [ConfigSurfaceTypes::WINDOW | ConfigSurfaceTypes::PBUFFER, ConfigSurfaceTypes::WINDOW] {
            let want = ConfigTemplateBuilder::new().with_alpha_size(8).with_stencil_size(8).with_transparency(clear).with_surface_type(kinds).build();
            let Ok(all) = (unsafe { d.find_configs(want) }) else { continue };
            // (Not one that smooths by itself: that's for 3D, and takes several times the memory.)
            if let Some(c) = all.filter(|c| c.alpha_size() == 8).min_by_key(|c| (c.num_samples(), c.stencil_size() != 8, c.depth_size())) {
                return Ok(c);
            }
        }
        Err("no fitting OpenGL".into())
    }

    /// What a window has to be made with on X11.
    pub fn visual(&self) -> Option<u32> {
        self.config.x11_visual().map(|v| v.visual_id() as u32)
    }

    fn make(self: &Rc<Card>) -> Result<(DirectContext, Held), String> {
        let d = self.config.display();
        let say = |e: glutin::error::Error| e.to_string();
        let usual = ContextAttributesBuilder::new().build(None);
        let small = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(None)).build(None);
        let context = unsafe { d.create_context(&self.config, &usual).or_else(|_| d.create_context(&self.config, &small)) }.map_err(say)?;
        // There may be no window yet: a tiny picture stands in for it.
        let one = NonZeroU32::MIN;
        let stand_in = self.config.config_surface_types().contains(ConfigSurfaceTypes::PBUFFER).then(|| unsafe { d.create_pbuffer_surface(&self.config, &SurfaceAttributesBuilder::<PbufferSurface>::new().build(one, one)) }.ok()).flatten();
        let context = match (&stand_in, context) {
            (Some(s), c) => c.make_current(s).map_err(say)?,
            (None, glutin::context::NotCurrentContext::Egl(c)) => PossiblyCurrentContext::Egl(c.make_current_surfaceless().map_err(say)?),
            (None, c) => c.treat_as_possibly_current(),
        };
        // (GLX has an answer for every name, also for what's only in EGL: Skia would call it and crash.)
        let glx = matches!(self.config, Config::Glx(_));
        let calls = gpu::gl::Interface::new_load_with_cstr(|name| if glx && name.to_bytes().starts_with(b"egl") { std::ptr::null() } else { d.get_proc_address(name) }).ok_or("OpenGL is too old")?;
        let skia = gpu::direct_contexts::make_gl(calls, None).ok_or("OpenGL is too old")?;
        let context = Rc::new(context);
        *self.context.borrow_mut() = Some(context.clone());
        Ok((skia, Held { card: self.clone(), context: Some(context), _small: stand_in }))
    }

    /// From here on everything is drawn with it.
    pub fn use_it(self: &Rc<Card>) {
        let me = self.clone();
        gfx::draw_with(move || {
            let (skia, held) = me.make().inspect_err(|e| crate::store::log(&format!("graphics: {e}"))).ok()?;
            Some((skia, Box::new(held)))
        });
    }

    /// `paced`: drawing waits for the screen.
    /// `cut`: the window gets the shape of what's drawn, where nothing can be seen through.
    pub fn screen(self: &Rc<Card>, window: &Window, paced: bool, cut: Option<Cut>) -> Option<Box<dyn Screen>> {
        let raw = window.window_handle().ok()?.as_raw();
        let size = window.inner_size();
        let (w, h) = (NonZeroU32::new(size.width.max(1))?, NonZeroU32::new(size.height.max(1))?);
        let how = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw, w, h);
        let surface = unsafe { self.config.display().create_window_surface(&self.config, &how) }.inspect_err(|e| crate::store::log(&format!("graphics: {e}"))).ok()?;
        Some(Box::new(OnCard { card: self.clone(), surface, sheet: None, size: (0, 0), paced, set: false, cut }))
    }
}

struct OnCard {
    // (Goes before the window's part it's drawn on.)
    sheet: Option<skia_safe::Surface>,
    surface: Surface<WindowSurface>,
    card: Rc<Card>,
    size: (u32, u32),
    paced: bool,
    set: bool,
    cut: Option<Cut>,
}

/// Cuts the window to what's drawn on it, if it has to be.
fn cut_out(cut: &mut Option<Cut>, sheet: Option<&mut skia_safe::Surface>) {
    let (Some(cut), Some(s)) = (cut, sheet) else { return };
    if !cut.needed() {
        return cut.whole();
    }
    let (w, h) = (s.width() as usize, s.height() as usize);
    let mut dots = vec![0u8; w * h * 4];
    let info = ImageInfo::new((w as i32, h as i32), ColorType::RGBA8888, AlphaType::Premul, None);
    if s.read_pixels(&info, &mut dots, w * 4, (0, 0)) {
        let seen: Vec<u8> = dots.chunks_exact(4).map(|d| d[3]).collect();
        cut.drawn(&seen, w);
    }
}

impl Screen for OnCard {
    fn target(&mut self, device: &Device, w: u32, h: u32) -> Option<skia_safe::Surface> {
        let context = self.card.context.borrow().clone()?;
        let was = self.surface.is_current(&context);
        context.make_current(&self.surface).ok()?;
        let skia = &mut *device.card.as_ref()?.borrow_mut();
        if !was {
            skia.reset(None); // another window was drawn in between
        }
        if !std::mem::replace(&mut self.set, true) {
            let _ = self.surface.set_swap_interval(&context, if self.paced { SwapInterval::Wait(NonZeroU32::MIN) } else { SwapInterval::DontWait });
        }
        if self.size != (w, h) || self.sheet.is_none() {
            self.sheet = None;
            self.surface.resize(&context, NonZeroU32::new(w)?, NonZeroU32::new(h)?);
            let info = FramebufferInfo { fboid: 0, format: gpu::gl::Format::RGBA8.into(), ..Default::default() };
            let back = gpu::backend_render_targets::make_gl((w as i32, h as i32), self.card.config.num_samples() as usize, self.card.config.stencil_size() as usize, info);
            self.sheet = gpu::surfaces::wrap_backend_render_target(skia, &back, SurfaceOrigin::BottomLeft, ColorType::RGBA8888, None, None);
            self.size = (w, h);
        }
        self.sheet.clone()
    }

    fn show(&mut self, _: &Device) -> bool {
        let Some(context) = self.card.context.borrow().clone() else { return false };
        cut_out(&mut self.cut, self.sheet.as_mut());
        self.surface.swap_buffers(&context).is_ok()
    }
}

/// Without a graphics card: what the processor drew, sent to X11.
pub struct Plain {
    x: Rc<x11rb::rust_connection::RustConnection>,
    window: u32,
    depth: u8,
    pen: u32,
    sheet: Option<skia_safe::Surface>,
    cut: Option<Cut>,
}

impl Plain {
    pub fn new(x: Rc<x11rb::rust_connection::RustConnection>, window: &Window, cut: Option<Cut>) -> Option<Box<dyn Screen>> {
        let id = match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(w) => w.window as u32,
            RawWindowHandle::Xcb(w) => w.window.get(),
            _ => return None,
        };
        let depth = x.get_geometry(id).ok()?.reply().ok()?.depth;
        let pen = x.generate_id().ok()?;
        x.create_gc(pen, id, &CreateGCAux::new()).ok()?.check().ok()?;
        Some(Box::new(Plain { x, window: id, depth, pen, sheet: None, cut }))
    }
}

impl Screen for Plain {
    fn target(&mut self, _: &Device, w: u32, h: u32) -> Option<skia_safe::Surface> {
        if self.sheet.as_ref().is_none_or(|s| (s.width(), s.height()) != (w as i32, h as i32)) {
            self.sheet = skia_safe::surfaces::raster(&ImageInfo::new((w as i32, h as i32), ColorType::BGRA8888, AlphaType::Premul, None), None, None);
        }
        self.sheet.clone()
    }

    fn show(&mut self, _: &Device) -> bool {
        cut_out(&mut self.cut, self.sheet.as_mut());
        let Some(s) = &mut self.sheet else { return true };
        let Some(p) = s.peek_pixels() else { return true };
        let (w, h, row) = (p.width() as usize, p.height() as usize, p.row_bytes());
        let Some(all) = p.bytes() else { return true };
        // In strips: a request can only be so long.
        let rows = ((self.x.maximum_request_bytes() - 64) / (w * 4)).clamp(1, h);
        for y in (0..h).step_by(rows) {
            let n = rows.min(h - y);
            let strip: Vec<u8> = (y..y + n).flat_map(|y| &all[y * row..y * row + w * 4]).copied().collect();
            if self.x.put_image(ImageFormat::Z_PIXMAP, self.window, self.pen, w as u16, n as u16, 0, y as i16, 0, self.depth, &strip).is_err() {
                return true;
            }
        }
        let _ = self.x.flush();
        true
    }
}

impl Drop for Plain {
    fn drop(&mut self) {
        let _ = self.x.free_gc(self.pen);
    }
}
