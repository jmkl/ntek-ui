//! Backend-agnostic runtime: owns the app, renderer and text system, and exposes a tiny
//! surface for a windowing backend to drive. A backend (gui-platform, or any other)
//! only has to: create a window, implement `Host`, and forward resize / scale / input /
//! paint requests to `Runtime`.

#![warn(missing_docs)]

use gui_core::{Event, Point, WindowRole};
use gui_render::{Gpu, rwh};
use gui_text::TextSystem;
use gui_ui::{App, Ui};

/// What the runtime needs back from the window system.
pub trait Host {
    /// Ask the backend to deliver a paint request (call `Runtime::paint`) soon.
    fn request_redraw(&self);

    /// Like `request_redraw`, but called while an animation is running. Backends can
    /// pace this to the display (vsync / frame callbacks); the default just redraws,
    /// which is vsync-paced already when presenting with `Fifo`.
    fn request_frame(&self) {
        self.request_redraw();
    }

    /// Paint again in about `ms` milliseconds, with nothing in between (a toast timing out).
    /// Backends should use a timer; the default redraws at once, which is correct but busy.
    fn request_redraw_after(&self, _ms: u32) {
        self.request_frame();
    }

    /// The native views (embedded web pages) and their rectangles in *device* pixels, after
    /// every painted frame. Create, move, hide or close the OS views to match. Default: none.
    fn sync_native_views(&self, _views: &[gui_core::NativeView]) {}
}

/// Owns the app (`Ui`), GPU renderer and text system, and turns backend events into frames.
pub struct Runtime<A: App, H: Host> {
    ui: Ui<A>,
    gpu: Gpu,
    text: TextSystem,
    host: H,
    /// device pixels
    size: (u32, u32),
    /// device pixels per logical pixel
    scale: f32,
    /// last (resize, ui build+layout+paint, gpu render+present) durations in ms, for tracing
    timing: (f64, f64, f64),
    /// native views existed at the last frame (so the host hears when the last one goes)
    had_native: bool,
    /// last seen `gui_core::translucent()`: views read it (transparent root), so a change
    /// means the view is stale
    was_translucent: bool,
}

impl<A: App, H: Host> Runtime<A, H> {
    /// `size` in device pixels. `display`/`window` are raw-window-handle values
    /// (`gui_render::win32_handles` builds them from an HWND). `transparent` makes the window
    /// surface composited with alpha (needed for system backdrops).
    pub fn new(
        app: A,
        host: H,
        display: rwh::RawDisplayHandle,
        window: rwh::RawWindowHandle,
        size: (u32, u32),
        scale: f32,
        transparent: bool,
    ) -> Result<Self, gui_render::GpuError> {
        let mut text = TextSystem::new();
        text.set_scale(scale);
        let size = (size.0.max(1), size.1.max(1));
        let gpu = Gpu::new(display, window, size.0, size.1, transparent)?;
        let mut ui = Ui::new(app);
        ui.set_scale(scale);
        Ok(Self {
            ui,
            gpu,
            text,
            host,
            size,
            scale,
            timing: (0.0, 0.0, 0.0),
            had_native: false,
            was_translucent: false,
        })
    }

    /// The backend's `Host`.
    pub fn host(&self) -> &H {
        &self.host
    }

    /// Client size in device pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Cursor shape for the pointer's current position (answer to `WM_SETCURSOR`).
    pub fn cursor(&self) -> gui_core::CursorIcon {
        self.ui.cursor()
    }

    /// Device pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Frameless windows: what the frame should do at this client position (device px).
    /// Answers the OS hit-test (`WM_NCHITTEST`) from the elements' `window_role`s.
    pub fn window_role_at(&self, p: Point) -> Option<WindowRole> {
        self.ui.window_role_at(Point {
            x: p.x / self.scale,
            y: p.y / self.scale,
        })
    }

    /// The window was maximized or restored.
    pub fn set_maximized(&mut self, maximized: bool) {
        self.ui.set_maximized(maximized);
        self.host.request_redraw();
    }

    /// The tray icon was clicked or one of its menu items chosen (see `App::tray_event`).
    pub fn tray_event(&mut self, event: gui_core::TrayEvent) {
        if self.ui.tray_event(event) {
            self.host.request_redraw();
        }
    }

    /// A message sent from another thread through a `Proxy` (runs `update`).
    pub fn message(&mut self, msg: A::Msg) {
        if self.ui.message(msg) {
            self.host.request_redraw();
        }
    }

    /// A named web view reported something (see `App::web_event`).
    pub fn web_event(&mut self, name: &str, event: gui_core::WebEvent) {
        if self.ui.web_event(name, event) {
            self.host.request_redraw();
        }
    }

    /// (resize, ui, render) ms of the latest frame.
    pub fn timing(&self) -> (f64, f64, f64) {
        self.timing
    }

    /// The user started / finished dragging a window edge: tell the renderer;
    /// a redraw is requested when it ends.
    pub fn set_live_resize(&mut self, on: bool) {
        self.gpu.set_live_resize(on);
        if !on {
            self.host.request_redraw();
        }
    }

    /// New client size in device pixels.
    pub fn resize(&mut self, w: u32, h: u32) {
        self.size = (w, h);
        let t = std::time::Instant::now();
        self.gpu.resize(w, h);
        self.timing.0 = t.elapsed().as_secs_f64() * 1000.0;
        self.host.request_redraw();
    }

    /// A fresh picture of the desktop behind the window (BGRA, `w` x `h` device px) for desktop glass.
    pub fn set_desktop(&mut self, bgra: Vec<u8>, w: u32, h: u32) {
        self.gpu.set_desktop(bgra, w, h);
        self.host.request_redraw();
    }

    /// Where the window's top left is in the desktop snapshot (device px).
    pub fn set_desktop_origin(&mut self, x: f32, y: f32) {
        self.gpu.set_desktop_origin(x, y);
    }

    /// Device pixels per logical pixel (DPI scale); text and layout are rebuilt for it.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.text.set_scale(scale);
        self.ui.set_scale(scale);
        self.ui.invalidate(); // text metrics changed
        self.host.request_redraw();
    }

    /// Input in *device* pixels; positions are converted to logical here. True when the UI
    /// did something with it (a redraw was requested).
    pub fn event(&mut self, e: Event) -> bool {
        let s = self.scale;
        let l = |p: Point| Point {
            x: p.x / s,
            y: p.y / s,
        };
        let e = match e {
            Event::MouseMove(p) => Event::MouseMove(l(p)),
            Event::MouseDown { pos, button, mods } => Event::MouseDown {
                pos: l(pos),
                button,
                mods,
            },
            Event::MouseUp { pos, button, mods } => Event::MouseUp {
                pos: l(pos),
                button,
                mods,
            },
            Event::Wheel { pos, dx, dy } => Event::Wheel {
                pos: l(pos),
                dx,
                dy,
            },
            other => other,
        };
        let ui = &mut self.ui;
        // handlers (text fields) measure text through this while they run
        let taken = gui_core::scope_text_measure(&mut self.text, || ui.event(e));
        if taken {
            self.host.request_redraw();
        }
        taken
    }

    /// Run (view ->) layout -> paint -> render. Call from the backend's paint handler.
    pub fn paint(&mut self) {
        let (lw, lh) = (
            self.size.0 as f32 / self.scale,
            self.size.1 as f32 / self.scale,
        );
        let translucent = gui_core::translucent();
        if translucent != self.was_translucent {
            self.was_translucent = translucent;
            self.ui.invalidate(); // rebuild the view with the new backdrop state
        }
        let t0 = std::time::Instant::now();
        let frame = self.ui.paint(lw, lh, &mut self.text, t0);
        let t1 = std::time::Instant::now();
        let mut views = self.ui.native_views();
        if !views.is_empty() || self.had_native {
            let s = self.scale;
            for v in &mut views {
                v.rect = gui_core::Rect {
                    x: (v.rect.x * s).round(),
                    y: (v.rect.y * s).round(),
                    w: (v.rect.w * s).round(),
                    h: (v.rect.h * s).round(),
                };
            }
            self.host.sync_native_views(&views);
            self.had_native = !views.is_empty();
        }
        // a system backdrop shows through where the UI draws nothing
        let clear = if gui_core::translucent() {
            gui_core::Color::TRANSPARENT
        } else {
            gui_core::clear_color()
        };
        let ok = self.gpu.render(&frame.cmds, clear, self.scale);
        self.timing.1 = (t1 - t0).as_secs_f64() * 1000.0;
        self.timing.2 = t1.elapsed().as_secs_f64() * 1000.0;
        if !ok {
            self.host.request_redraw(); // frame skipped; try again
        } else if frame.animating {
            self.host.request_frame();
        } else if let Some(ms) = frame.wake_ms {
            self.host.request_redraw_after(ms);
        }
    }
}
