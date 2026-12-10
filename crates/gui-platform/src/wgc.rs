//! Desktop capture with Windows.Graphics.Capture (WGC), the alternative to the GDI `BitBlt` in
//! `desktop.rs`. Turned on with the `wgc` cargo feature of `gui` and `GUI_CAPTURE=wgc`.
//!
//! One capture session per monitor. The system delivers a frame when the monitor's picture
//! changed, so nothing is copied while the screen is idle, and the copy the system makes runs
//! on the GPU. Each new frame is copied into a staging texture, read back, and written into one
//! bitmap the size of the virtual screen: the same BGRA layout the GDI path produces, so
//! everything after the capture is shared.
//!
//! The window is left out of the capture the same way as with GDI (`WDA_EXCLUDEFROMCAPTURE`
//! applies to WGC too). Windows 10 1903 or newer. Windows 10 may draw a yellow border around a
//! monitor while it is captured; Windows 11 lets an app turn that off (asked for, and ignored
//! when the system refuses).

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{Interface, factory};

use crate::desktop::Monitor;

/// One monitor being captured.
struct Feed {
    monitor: Monitor,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// its size when the pool was made; a frame of another size means the monitor changed
    size: (u32, u32),
    /// at least one frame has been copied
    seen: bool,
}

/// The whole desktop as one top-down BGRA bitmap, kept up to date by WGC.
pub struct WgcGrab {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt_device: IDirect3DDevice,
    feeds: Vec<Feed>,
    /// reused for reading frames back (re-made when a frame has another size or format)
    staging: Option<(ID3D11Texture2D, (u32, u32))>,
    pixels: Vec<u8>,
    size: (u32, u32),
    origin: (i32, i32),
    /// a frame arrived since `fresh` was last asked
    changed: bool,
}

impl WgcGrab {
    /// Start capturing every monitor of the virtual screen whose top left is `origin` and
    /// which is `size` pixels big. Waits (a fraction of a second at most) for each monitor's
    /// first frame, so the first snapshot is the real picture and not black.
    pub fn new(
        monitors: &[Monitor],
        origin: (i32, i32),
        size: (u32, u32),
    ) -> windows::core::Result<WgcGrab> {
        unsafe {
            // the window thread may already be initialized (any mode is fine for WinRT)
            let _ = RoInitialize(RO_INIT_MULTITHREADED);

            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or_else(windows::core::Error::empty)?;
            let context = context.ok_or_else(windows::core::Error::empty)?;
            let dxgi: IDXGIDevice = device.cast()?;
            let winrt_device: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;

            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let mut feeds = Vec::new();
            for m in monitors {
                let item: GraphicsCaptureItem = interop.CreateForMonitor(HMONITOR(m.handle))?;
                let item_size = item.Size()?;
                let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                    &winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    2,
                    item_size,
                )?;
                let session = pool.CreateCaptureSession(&item)?;
                // best effort: no mouse pointer in the picture, no border (newer systems only)
                let _ = session.SetIsCursorCaptureEnabled(false);
                let _ = session.SetIsBorderRequired(false);
                session.StartCapture()?;
                feeds.push(Feed {
                    monitor: *m,
                    pool,
                    session,
                    size: (
                        item_size.Width.max(0) as u32,
                        item_size.Height.max(0) as u32,
                    ),
                    seen: false,
                });
            }

            let mut grab = WgcGrab {
                device,
                context,
                winrt_device,
                feeds,
                staging: None,
                pixels: vec![0; size.0 as usize * size.1 as usize * 4],
                size,
                origin,
                changed: false,
            };
            // the first frames arrive a few milliseconds after the sessions start
            let deadline = Instant::now() + Duration::from_millis(400);
            while grab.feeds.iter().any(|f| !f.seen) && Instant::now() < deadline {
                grab.pump();
                if grab.feeds.iter().any(|f| !f.seen) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            Ok(grab)
        }
    }

    /// Size of the bitmap: the virtual screen.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Take the frames that arrived since the last call into the bitmap. False when the
    /// capture can't continue (a monitor changed size: make a new `WgcGrab`).
    pub fn capture(&mut self) -> bool {
        self.pump()
    }

    /// Whether the bitmap changed since the last time this was asked.
    pub fn fresh(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// BGRA pixels (alpha is 255 where captured, 0 where no monitor is), top row first.
    pub fn bytes(&self) -> &[u8] {
        &self.pixels
    }

    fn pump(&mut self) -> bool {
        let mut ok = true;
        for i in 0..self.feeds.len() {
            // only the newest frame matters: take them all, keep the last
            let mut latest = None;
            while let Ok(frame) = self.feeds[i].pool.TryGetNextFrame() {
                latest = Some(frame);
            }
            let Some(frame) = latest else { continue };
            let copied = unsafe { self.copy_frame(i, &frame) };
            let _ = frame.Close();
            match copied {
                Some(true) => {
                    self.feeds[i].seen = true;
                    self.changed = true;
                }
                Some(false) => ok = false,
                None => {}
            }
        }
        ok
    }

    /// Copy `frame` of feed `i` into the bitmap. `Some(false)`: the monitor's size changed.
    unsafe fn copy_frame(
        &mut self,
        i: usize,
        frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
    ) -> Option<bool> {
        unsafe {
            let content = frame.ContentSize().ok()?;
            let feed = &self.feeds[i];
            let (w, h) = (content.Width.max(0) as u32, content.Height.max(0) as u32);
            if (w, h) != feed.size {
                return Some(false);
            }
            let surface = frame.Surface().ok()?;
            let access: IDirect3DDxgiInterfaceAccess = surface.cast().ok()?;
            let texture: ID3D11Texture2D = access.GetInterface().ok()?;

            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let want = (desc.Width, desc.Height);
            if self.staging.as_ref().is_none_or(|(_, s)| *s != want) {
                let mut d = desc;
                d.Usage = D3D11_USAGE_STAGING;
                d.BindFlags = 0;
                d.MiscFlags = 0;
                d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut staging = None;
                self.device
                    .CreateTexture2D(&d, None, Some(&mut staging))
                    .ok()?;
                self.staging = Some((staging?, want));
            }
            let staging = &self.staging.as_ref()?.0;
            self.context.CopyResource(staging, &texture);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .ok()?;
            let m = feed.monitor;
            let pitch = mapped.RowPitch as usize;
            let src = mapped.pData as *const u8;
            let (vw, vh) = self.size;
            let dx = (m.x - self.origin.0).max(0) as usize;
            let dy = (m.y - self.origin.1).max(0) as usize;
            let cols = (w as usize).min((vw as usize).saturating_sub(dx));
            let rows = (h as usize).min((vh as usize).saturating_sub(dy));
            for row in 0..rows {
                let from = std::slice::from_raw_parts(src.add(row * pitch), cols * 4);
                let at = ((dy + row) * vw as usize + dx) * 4;
                self.pixels[at..at + cols * 4].copy_from_slice(from);
            }
            self.context.Unmap(staging, 0);
            Some(true)
        }
    }
}

impl Drop for WgcGrab {
    fn drop(&mut self) {
        for f in &self.feeds {
            let _ = f.session.Close();
            let _ = f.pool.Close();
        }
        let _ = &self.winrt_device;
    }
}
