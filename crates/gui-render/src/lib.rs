//! wgpu (DX12) renderer: instanced SDF quads (rect / gradient / shadow), text and image
//! textures, scissor clipping.
//! This file is the only place that touches wgpu 30 API shapes.

#![warn(missing_docs)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

static SHARED_DEVICE: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();
static EXTERNAL_TEXTURES: OnceLock<Mutex<HashMap<u64, wgpu::Texture>>> = OnceLock::new();

fn external_textures() -> &'static Mutex<HashMap<u64, wgpu::Texture>> {
    EXTERNAL_TEXTURES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The `wgpu::Device` and `wgpu::Queue` created by the GUI renderer, if initialized.
pub fn shared_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    SHARED_DEVICE.get().cloned()
}

/// Register a GPU-resident `wgpu::Texture` (Rgba8Unorm, `TEXTURE_BINDING`) under `id`
/// so `DrawCmd::Image` draws it directly without any CPU readback or re-upload.
pub fn register_texture(id: u64, tex: wgpu::Texture) {
    if let Ok(mut map) = external_textures().lock() {
        map.insert(id, tex);
    }
}

/// Remove a previously registered external texture.
pub fn unregister_texture(id: u64) {
    if let Ok(mut map) = external_textures().lock() {
        map.remove(&id);
    }
}

fn take_external_texture(id: u64) -> Option<wgpu::Texture> {
    external_textures().lock().ok()?.remove(&id)
}

mod fx;

use fx::{FxGpu, FxJob};
use gui_core::{Color, DrawCmd, Rect};
use gui_text::{TextSystem, quantize};
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    pos: [f32; 2],
    size: [f32; 2],
    color: [f32; 4],
    border_color: [f32; 4],
    radius: f32,
    border_width: f32,
    /// shadow: casting box (x, y, w, h) relative to the quad; gradient: end color
    color2: [f32; 4],
    /// x = mode (0 rect, 1 gradient, 2 shadow); gradient: yz = direction; shadow: y = blur px
    params: [f32; 4],
    /// corner radii (top-left, top-right, bottom-right, bottom-left) of rects, gradients
    /// and images; shadows use `radius`
    radii: [f32; 4],
}

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32, 5 => Float32,
    6 => Float32x4, 7 => Float32x4, 8 => Float32x4
];

fn c4(c: &Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

/// Snap a logical rect to the device pixel grid (by edges, so neighbours stay flush).
/// Fractional edges are anti-aliased, and at fractional DPI scales (125%, 150%) they change
/// coverage with every 1 px layout change while the text, which is snapped, doesn't:
/// everything shimmers during a resize. A visible box never snaps away entirely.
fn snap(rect: &Rect, scale: f32) -> (f32, f32, f32, f32) {
    let (x0, y0) = ((rect.x * scale).round(), (rect.y * scale).round());
    let x1 = ((rect.x + rect.w) * scale).round();
    let y1 = ((rect.y + rect.h) * scale).round();
    let w = if rect.w > 0.0 {
        (x1 - x0).max(1.0)
    } else {
        0.0
    };
    let h = if rect.h > 0.0 {
        (y1 - y0).max(1.0)
    } else {
        0.0
    };
    (x0, y0, w, h)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    screen: [f32; 2],
    _pad: [f32; 2],
}

struct TextEntry {
    bind_group: wgpu::BindGroup,
    w: f32,
    h: f32,
    /// `Gpu::frame_no` when last drawn, for eviction
    used: u64,
}

type TextKey = (String, u32, gui_core::FontId);

enum Kind {
    Quads,
    /// run shader effect number i (see `fx.rs`); it reads the frame so far, so it ends the render pass
    Effect(usize),
    Text(TextKey),
    Image(u64),
}

struct ImageEntry {
    bind_group: wgpu::BindGroup,
    tex: wgpu::Texture,
    w: u32,
    h: u32,
    /// The CPU pixels the texture was last written from (empty for an external
    /// GPU texture): a new `Arc` under a cached id rewrites the texture in
    /// place instead of creating a new one, so streaming pictures (a canvas
    /// drag preview) do not churn the cache.
    buffer: std::sync::Arc<Vec<u8>>,
    /// `Gpu::frame_no` when last drawn, for eviction
    used: u64,
}

struct Batch {
    clip: Rect,
    range: Range<u32>,
    kind: Kind,
}

fn flush(instances: &[Instance], batches: &mut Vec<Batch>, start: &mut u32, clip: Rect) {
    let end = instances.len() as u32;
    if end > *start {
        batches.push(Batch {
            clip,
            range: *start..end,
            kind: Kind::Quads,
        });
        *start = end;
    }
}

fn dev_border(width: f32, scale: f32) -> f32 {
    if width > 0.0 {
        (width * scale).round().max(1.0)
    } else {
        0.0
    }
}

fn make_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    fs_entry: &str,
    label: &str,
) -> wgpu::RenderPipeline {
    let inst_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &INSTANCE_ATTRS,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(inst_layout)],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The wgpu renderer: surface, pipelines and the texture/image caches.
pub struct Gpu {
    instance: wgpu::Instance,
    display: RawDisplayHandle,
    window: RawWindowHandle,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    text_pipeline: wgpu::RenderPipeline,
    image_pipeline: wgpu::RenderPipeline,
    image_sampler: wgpu::Sampler,
    images: HashMap<u64, ImageEntry>,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    text: TextSystem,
    text_cache: HashMap<TextKey, TextEntry>,
    /// `font::epoch()` the cached glyph textures belong to
    font_epoch: u32,
    frame_no: u64,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    inst_buf: wgpu::Buffer,
    inst_cap: usize,
    fx: FxGpu,
    /// the surface can be copied from (shader effects and screenshots read the frame)
    copy_ok: bool,
}

/// Re-exported so backends don't need their own raw-window-handle dependency.
pub use wgpu::rwh;

/// Raw handles for a Win32 window.
pub fn win32_handles(hwnd: *mut c_void) -> Result<(RawDisplayHandle, RawWindowHandle), GpuError> {
    let h =
        NonZeroIsize::new(hwnd as isize).ok_or_else(|| GpuError("null window handle".into()))?;
    Ok((
        RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
        RawWindowHandle::Win32(Win32WindowHandle::new(h)),
    ))
}

/// Why the renderer could not start (no suitable GPU/driver, surface unsupported, ...).
#[derive(Debug, Clone)]
pub struct GpuError(pub String);

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "graphics initialisation failed: {}", self.0)
    }
}

impl std::error::Error for GpuError {}

fn create_surface(
    instance: &wgpu::Instance,
    display: RawDisplayHandle,
    window: RawWindowHandle,
) -> Result<wgpu::Surface<'static>, GpuError> {
    unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(display),
                raw_window_handle: window,
            })
            .map_err(|e| GpuError(format!("create surface: {e}")))
    }
}

fn make_inst_buf(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (cap * std::mem::size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Gpu {
    /// `display`/`window` come from any windowing backend (see `win32_handles`).
    pub fn new(
        display: RawDisplayHandle,
        window: RawWindowHandle,
        width: u32,
        height: u32,
        transparent: bool,
    ) -> Result<Self, GpuError> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        if transparent {
            // a plain HWND swapchain can't carry alpha; presenting through DirectComposition
            // can, which is what system backdrops (Mica / Acrylic) need
            desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        }
        let instance = wgpu::Instance::new(desc);
        let surface = create_surface(&instance, display, window)?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| GpuError(format!("no suitable graphics adapter: {e}")))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("gui"),
            // the default hint (Performance) pre-reserves large device and host memory blocks
            // up front; this UI allocates little and mostly small, so ask for the lean allocator
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| GpuError(format!("request device: {e}")))?;

        let caps = surface.get_capabilities(&adapter);
        // colors are authored in sRGB; blend in that space -> pick a non-sRGB surface format
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| GpuError("surface reports no texture formats".into()))?;
        let wanted = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied,
        ];
        let alpha_mode = if transparent {
            wanted
                .into_iter()
                .find(|m| caps.alpha_modes.contains(m))
                .or_else(|| caps.alpha_modes.first().copied())
        } else {
            caps.alpha_modes.first().copied()
        }
        .ok_or_else(|| GpuError("surface reports no alpha modes".into()))?;
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or_else(|| GpuError("surface not supported by the adapter".into()))?;
        config.format = format;
        let copy_ok = caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
        if copy_ok {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        config.alpha_mode = alpha_mode;
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("quad"),
            source: wgpu::ShaderSource::Wgsl(include_str!("quad.wgsl").into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let pipeline = make_pipeline(&device, &shader, &layout, format, "fs_main", "quad");

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("text tex"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let text_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text"),
            bind_group_layouts: &[Some(&bgl), Some(&tex_bgl)],
            immediate_size: 0,
        });
        let text_pipeline =
            make_pipeline(&device, &shader, &text_layout, format, "fs_text", "text");
        let image_pipeline =
            make_pipeline(&device, &shader, &text_layout, format, "fs_image", "image");
        let image_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("image"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("text"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let inst_cap = 1024;
        let inst_buf = make_inst_buf(&device, inst_cap);

        let fx = FxGpu::new(&device, format);
        let _ = SHARED_DEVICE.set((device.clone(), queue.clone()));
        Ok(Self {
            instance,
            display,
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            text_pipeline,
            image_pipeline,
            image_sampler,
            images: HashMap::new(),
            tex_bgl,
            sampler,
            text: TextSystem::new(),
            text_cache: HashMap::new(),
            font_epoch: gui_core::font::epoch(),
            frame_no: 0,
            globals,
            bind_group,
            inst_buf,
            inst_cap,
            fx,
            copy_ok,
        })
    }

    /// Upload `img` if not cached (RGBA8, straight alpha, non-sRGB view like the surface).
    fn ensure_image(&mut self, img: &gui_core::Image) {
        enum Act {
            None,
            Update,
            New,
        }
        let bytes = img.width as usize * img.height as usize * 4;
        let act = {
            match self.images.get(&img.id) {
                None => Act::New,
                Some(e) if img.width != e.w || img.height != e.h => Act::New,
                Some(e) if std::sync::Arc::ptr_eq(&e.buffer, &img.rgba) => Act::None,
                // a new pixel buffer under a cached id: rewrite the texture
                Some(e) if !e.buffer.is_empty() && e.buffer.len() == bytes => Act::Update,
                // an external GPU texture (no CPU copy behind it): leave it alone
                Some(_) => Act::None,
            }
        };
        if let Some(e) = self.images.get_mut(&img.id) {
            e.used = self.frame_no;
        }
        if let Act::Update = act {
            let e = self.images.get(&img.id).unwrap();
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &e.tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &img.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(img.width * 4),
                    rows_per_image: Some(img.height),
                },
                wgpu::Extent3d {
                    width: img.width,
                    height: img.height,
                    depth_or_array_layers: 1,
                },
            );
            self.images.get_mut(&img.id).unwrap().buffer = img.rgba.clone();
            return;
        }
        if let Act::None = act {
            return;
        }
        let external = take_external_texture(img.id);
        let is_external = external.is_some();
        let tex = match external {
            Some(ext) => ext,
            None => {
            if img.rgba.is_empty() {
                return;
            }
            let extent = wgpu::Extent3d {
                width: img.width,
                height: img.height,
                depth_or_array_layers: 1,
            };
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("image"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &img.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(img.width * 4),
                    rows_per_image: Some(img.height),
                },
                extent,
            );
                tex
            }
        };
        let buffer = if is_external {
            std::sync::Arc::new(Vec::new())
        } else {
            img.rgba.clone()
        };
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image"),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                },
            ],
        });
        self.images.insert(
            img.id,
            ImageEntry {
                bind_group,
                tex,
                w: img.width,
                h: img.height,
                buffer,
                used: self.frame_no,
            },
        );
    }

    /// Rasterize + upload `text` if not cached. Returns the bitmap size in px.
    fn ensure_text(&mut self, text: &str, px: u32, font: gui_core::FontId) -> Option<(f32, f32)> {
        let key = (text.to_string(), px, font);
        if let Some(e) = self.text_cache.get_mut(&key) {
            e.used = self.frame_no;
            return Some((e.w, e.h));
        }
        let bmp = self.text.rasterize(text, px, font)?;
        let max_size = self.device.limits().max_texture_dimension_2d;
        let extent = wgpu::Extent3d {
            width: bmp.width,
            height: bmp.height,
            depth_or_array_layers: 1,
        };

        let extent = wgpu::Extent3d {
            width: extent.width.min(max_size),
            height: extent.height.min(max_size),
            depth_or_array_layers: extent.depth_or_array_layers,
        };

        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("text"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bmp.alpha,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bmp.width),
                rows_per_image: Some(bmp.height),
            },
            extent,
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text"),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let (w, h) = (bmp.width as f32, bmp.height as f32);
        self.text_cache.insert(
            key,
            TextEntry {
                bind_group,
                w,
                h,
                used: self.frame_no,
            },
        );
        Some((w, h))
    }

    /// Read the copied frame back and write it as a PNG (blocks until the GPU is done).
    fn save_screenshot(
        &self,
        path: &std::path::Path,
        buf: &wgpu::Buffer,
        bpr: u32,
        w: u32,
        h: u32,
    ) {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            if r.is_ok() {
                flag.store(true, std::sync::atomic::Ordering::Release);
            }
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        if !done.load(std::sync::atomic::Ordering::Acquire) {
            eprintln!("screenshot: could not read the frame back");
            return;
        }
        let bgra = matches!(
            self.config.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        {
            let Ok(view) = buf.slice(..).get_mapped_range() else {
                return;
            };
            for y in 0..h as usize {
                let row = &view[y * bpr as usize..y * bpr as usize + w as usize * 4];
                for px in row.chunks_exact(4) {
                    let (r, g, b) = if bgra {
                        (px[2], px[1], px[0])
                    } else {
                        (px[0], px[1], px[2])
                    };
                    // the swapchain may carry alpha for system backdrops; a screenshot is opaque
                    rgba.extend_from_slice(&[r, g, b, 255]);
                }
            }
        }
        buf.unmap();
        let png = gui_core::png::encode_rgba(w, h, &rgba);
        match std::fs::write(path, png) {
            Ok(()) => eprintln!("screenshot saved: {}", path.display()),
            Err(e) => eprintln!("screenshot: cannot write {}: {e}", path.display()),
        }
    }

    /// Point the surface at a new size (in device px) on the next frame.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// While the user drags a window edge: present without waiting for vsync and keep at most
    /// one frame in flight. With vsync a frame lands one or two refreshes after the resize
    /// that produced it; by then the window has grown again and DWM stretches the stale image
    /// to fit, which shows as content "breathing" by a pixel or so. Back to vsync afterwards
    /// (idle redraws and animations must not spin uncapped).
    pub fn set_live_resize(&mut self, on: bool) {
        let (mode, latency) = if on {
            (wgpu::PresentMode::AutoNoVsync, 1)
        } else {
            (wgpu::PresentMode::Fifo, 2)
        };
        if self.config.present_mode != mode || self.config.desired_maximum_frame_latency != latency
        {
            self.config.present_mode = mode;
            self.config.desired_maximum_frame_latency = latency;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Returns false if no frame was presented (caller should request another redraw).
    /// `cmds` are in logical px; `scale` = device px per logical px.
    pub fn render(&mut self, cmds: &[DrawCmd], clear: Color, scale: f32) -> bool {
        use wgpu::CurrentSurfaceTexture as T;

        let (w, h) = (self.config.width, self.config.height);
        if w == 0 || h == 0 {
            return true;
        }

        let mut reconfigure = false;
        let frame = match self.surface.get_current_texture() {
            T::Success(f) => f,
            // still a usable image (typically the first one after a resize): draw it now,
            // so the window never shows a stretched stale frame, and fix the surface after
            T::Suboptimal(f) => {
                reconfigure = true;
                f
            }
            T::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            T::Lost => {
                // a failed recreate (driver reset in progress) just skips frames until it works
                if let Ok(surface) = create_surface(&self.instance, self.display, self.window) {
                    self.surface = surface;
                    self.surface.configure(&self.device, &self.config);
                }
                return false;
            }
            _ => return false, // Timeout / Occluded / Validation: skip this frame
        };

        // --- display list -> instances + scissor batches ---
        let full = Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        };
        // Evict text textures that weren't drawn recently. (Wiping everything at once made
        // every string re-rasterize in a single frame: a visible hitch, e.g. while resizing a
        // window with wrapping text, where each step produces new line strings.)
        self.frame_no += 1;
        // a font was loaded (or the default changed): cached text may be in the substitute face
        let fe = gui_core::font::epoch();
        if fe != self.font_epoch {
            self.font_epoch = fe;
            self.text_cache.clear();
        }
        if self.text_cache.len() > 768 {
            let now = self.frame_no;
            self.text_cache.retain(|_, e| e.used + 90 >= now);
            if self.text_cache.len() > 4096 {
                self.text_cache.clear(); // pathological: thousands of strings in 90 frames
            }
        }
        if self.images.len() > 32 {
            let now = self.frame_no;
            self.images.retain(|_, e| e.used + 600 >= now);
        }
        let mut instances: Vec<Instance> = Vec::new();
        let mut batches: Vec<Batch> = Vec::new();
        let mut clips: Vec<Rect> = vec![full];
        let mut start = 0u32;
        let mut fx_jobs: Vec<FxJob> = Vec::new();

        for cmd in cmds {
            match cmd {
                DrawCmd::Effect {
                    rect,
                    effect,
                    elapsed_ms,
                } => {
                    // reading the frame needs COPY_SRC; with no room left it is skipped
                    if self.copy_ok && fx_jobs.len() < fx::MAX_PER_FRAME {
                        let clip = *clips.last().unwrap();
                        flush(&instances, &mut batches, &mut start, clip);
                        let dev = Rect {
                            x: rect.x * scale,
                            y: rect.y * scale,
                            w: rect.w * scale,
                            h: rect.h * scale,
                        };
                        batches.push(Batch {
                            clip: clip.intersect(&dev),
                            range: 0..0,
                            kind: Kind::Effect(fx_jobs.len()),
                        });
                        fx_jobs.push(FxJob {
                            effect: effect.clone(),
                            region: dev,
                            elapsed_ms: *elapsed_ms,
                        });
                    }
                }
                DrawCmd::Rect {
                    rect,
                    color,
                    radius,
                    border_width,
                    border_color,
                } => {
                    let (x, y, w, h) = snap(rect, scale);
                    instances.push(Instance {
                        pos: [x, y],
                        size: [w, h],
                        color: c4(color),
                        border_color: c4(border_color),
                        radius: radius.max() * scale,
                        border_width: dev_border(*border_width, scale),
                        color2: [0.0; 4],
                        params: [0.0; 4],
                        radii: radius.scale(scale).to_array(),
                    });
                }
                DrawCmd::Gradient {
                    rect,
                    from,
                    to,
                    dir,
                    radius,
                    border_width,
                    border_color,
                } => {
                    let (x, y, w, h) = snap(rect, scale);
                    instances.push(Instance {
                        pos: [x, y],
                        size: [w, h],
                        color: c4(from),
                        border_color: c4(border_color),
                        radius: radius.max() * scale,
                        border_width: dev_border(*border_width, scale),
                        color2: c4(to),
                        params: [1.0, dir[0], dir[1], 0.0],
                        radii: radius.scale(scale).to_array(),
                    });
                }
                DrawCmd::Shadow {
                    rect,
                    color,
                    radius,
                    blur,
                } => {
                    let (x, y, w, h) = snap(rect, scale);
                    let blur_px = (*blur * scale).max(0.0);
                    // the quad covers the casting box plus the whole soft edge
                    let g = (blur_px * 0.5).ceil() + 1.0;
                    instances.push(Instance {
                        pos: [x - g, y - g],
                        size: [w + 2.0 * g, h + 2.0 * g],
                        color: c4(color),
                        border_color: [0.0; 4],
                        radius: *radius * scale,
                        border_width: 0.0,
                        color2: [g, g, w, h],
                        params: [2.0, blur_px, 0.0, 0.0],
                        radii: [0.0; 4],
                    });
                }
                DrawCmd::Line {
                    from,
                    to,
                    width,
                    color,
                } => {
                    // a quad around the segment, grown by the half width and 1 px of soft edge;
                    // the shader measures the distance to the segment inside it
                    let hw = (*width * scale * 0.5).max(0.5);
                    let g = hw + 1.0;
                    let (ax, ay) = (from.x * scale, from.y * scale);
                    let (bx, by) = (to.x * scale, to.y * scale);
                    let (x0, y0) = (ax.min(bx) - g, ay.min(by) - g);
                    let (w, h) = ((ax - bx).abs() + 2.0 * g, (ay - by).abs() + 2.0 * g);
                    instances.push(Instance {
                        pos: [x0, y0],
                        size: [w, h],
                        color: c4(color),
                        border_color: [0.0; 4],
                        radius: 0.0,
                        border_width: 0.0,
                        // the segment's ends, relative to the quad's top-left
                        color2: [ax - x0, ay - y0, bx - x0, by - y0],
                        params: [3.0, hw, 0.0, 0.0],
                        radii: [0.0; 4],
                    });
                }
                DrawCmd::Image {
                    rect,
                    image,
                    tint,
                    radius,
                } => {
                    self.ensure_image(image);
                    let clip = *clips.last().unwrap();
                    flush(&instances, &mut batches, &mut start, clip);
                    let (x, y, w, h) = snap(rect, scale);
                    instances.push(Instance {
                        pos: [x, y],
                        size: [w, h],
                        color: c4(tint),
                        border_color: [0.0; 4],
                        radius: radius.max() * scale,
                        border_width: 0.0,
                        color2: [0.0; 4],
                        params: [0.0; 4],
                        radii: radius.scale(scale).to_array(),
                    });
                    batches.push(Batch {
                        clip,
                        range: start..start + 1,
                        kind: Kind::Image(image.id),
                    });
                    start += 1;
                }
                DrawCmd::Triangle { points, color } => {
                    // quad = the triangle's bounds grown by 1 device px for the soft edge;
                    // points ride along relative to the quad's top-left (shader mode 4)
                    let dev: [[f32; 2]; 3] = points.map(|p| [p.x * scale, p.y * scale]);
                    let x0 = dev.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min) - 1.0;
                    let y0 = dev.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min) - 1.0;
                    let x1 = dev.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max) + 1.0;
                    let y1 = dev.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max) + 1.0;
                    instances.push(Instance {
                        pos: [x0, y0],
                        size: [x1 - x0, y1 - y0],
                        color: c4(color),
                        border_color: [0.0; 4],
                        radius: 0.0,
                        border_width: 0.0,
                        color2: [
                            dev[0][0] - x0,
                            dev[0][1] - y0,
                            dev[1][0] - x0,
                            dev[1][1] - y0,
                        ],
                        params: [4.0, dev[2][0] - x0, dev[2][1] - y0, 0.0],
                        radii: [0.0; 4],
                    });
                }
                DrawCmd::GradientQuad { rect, colors } => {
                    // shader mode 5: color/ color2/ border_color/ radii hold the four
                    // corner colors (top-left, top-right, bottom-left, bottom-right)
                    let (x, y, w, h) = snap(rect, scale);
                    instances.push(Instance {
                        pos: [x, y],
                        size: [w, h],
                        color: c4(&colors[0]),
                        border_color: c4(&colors[2]),
                        radius: 0.0,
                        border_width: 0.0,
                        color2: c4(&colors[1]),
                        params: [5.0, 0.0, 0.0, 0.0],
                        radii: c4(&colors[3]),
                    });
                }
                DrawCmd::Checker { rect, cell, a, b } => {
                    let (x, y, w, h) = snap(rect, scale);
                    instances.push(Instance {
                        pos: [x, y],
                        size: [w, h],
                        color: c4(a),
                        border_color: [0.0; 4],
                        radius: 0.0,
                        border_width: 0.0,
                        color2: c4(b),
                        params: [6.0, (*cell * scale).max(1.0), 0.0, 0.0],
                        radii: [0.0; 4],
                    });
                }
                DrawCmd::PushClip(r) => {
                    flush(&instances, &mut batches, &mut start, *clips.last().unwrap());
                    let scaled = Rect {
                        x: r.x * scale,
                        y: r.y * scale,
                        w: r.w * scale,
                        h: r.h * scale,
                    };
                    let top = clips.last().unwrap().intersect(&scaled);
                    clips.push(top);
                }
                DrawCmd::PopClip => {
                    flush(&instances, &mut batches, &mut start, *clips.last().unwrap());
                    if clips.len() > 1 {
                        clips.pop();
                    }
                }
                DrawCmd::Text {
                    pos,
                    text,
                    size,
                    color,
                    font,
                } => {
                    let px = quantize(*size * scale);
                    let dy = self.text.cap_shift(px, *font);
                    if let Some((tw, th)) = self.ensure_text(text, px, *font) {
                        let clip = *clips.last().unwrap();
                        flush(&instances, &mut batches, &mut start, clip);
                        instances.push(Instance {
                            pos: [(pos.x * scale).round(), (pos.y * scale).round() + dy],
                            size: [tw, th],
                            color: [color.r, color.g, color.b, color.a],
                            border_color: [0.0; 4],
                            radius: 0.0,
                            border_width: 0.0,
                            color2: [0.0; 4],
                            params: [0.0; 4],
                            radii: [0.0; 4],
                        });
                        batches.push(Batch {
                            clip,
                            range: start..start + 1,
                            kind: Kind::Text((text.clone(), px, *font)),
                        });
                        start += 1;
                    }
                }
            }
        }
        flush(&instances, &mut batches, &mut start, *clips.last().unwrap());

        // --- upload ---
        if instances.len() > self.inst_cap {
            self.inst_cap = instances.len().next_power_of_two();
            self.inst_buf = make_inst_buf(&self.device, self.inst_cap);
        }
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.inst_buf, 0, bytemuck::cast_slice(&instances));
        }
        self.queue.write_buffer(
            &self.globals,
            0,
            bytemuck::bytes_of(&Globals {
                screen: [w as f32, h as f32],
                _pad: [0.0; 2],
            }),
        );

        if !fx_jobs.is_empty() {
            self.fx.begin_frame();
        }
        for (i, j) in fx_jobs.iter().enumerate() {
            self.fx.prepare(&self.queue, i, j, (w, h), scale);
        }

        // --- draw ---
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // the frame is drawn in segments: each shader effect reads the frame so far, which ends one
        // pass and starts the next (which loads what was drawn)
        let mut bounds = vec![0usize];
        for (i, b) in batches.iter().enumerate() {
            if matches!(b.kind, Kind::Effect(_)) {
                bounds.push(i);
            }
        }
        bounds.push(batches.len());
        for si in 0..bounds.len() - 1 {
            let (mut lo, hi) = (bounds[si], bounds[si + 1]);
            if si > 0 {
                if let Kind::Effect(i) = batches[lo].kind {
                    let c = &batches[lo].clip;
                    let x = c.x.max(0.0).floor() as u32;
                    let y = c.y.max(0.0).floor() as u32;
                    let cw = ((c.x + c.w).ceil().min(w as f32) as u32).saturating_sub(x);
                    let ch = ((c.y + c.h).ceil().min(h as f32) as u32).saturating_sub(y);
                    if let Some(job) = fx_jobs.get(i) {
                        self.fx.run(
                            &self.device,
                            &mut enc,
                            &frame.texture,
                            &view,
                            i,
                            &job.effect.name,
                            (x, y, cw, ch),
                            (w, h),
                        );
                    }
                }
                lo += 1;
            }
            let load = if si == 0 {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: clear.r as f64,
                    g: clear.g as f64,
                    b: clear.b as f64,
                    a: clear.a as f64,
                })
            } else {
                wgpu::LoadOp::Load
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_vertex_buffer(0, self.inst_buf.slice(..));
            for b in &batches[lo..hi] {
                let clip = &b.clip;
                let x = clip.x.max(0.0).floor() as u32;
                let y = clip.y.max(0.0).floor() as u32;
                let cw = ((clip.x + clip.w).ceil().min(w as f32) as u32).saturating_sub(x);
                let ch = ((clip.y + clip.h).ceil().min(h as f32) as u32).saturating_sub(y);
                if cw == 0 || ch == 0 {
                    continue;
                }
                pass.set_scissor_rect(x, y, cw, ch);
                match &b.kind {
                    Kind::Effect(_) => continue,
                    Kind::Quads => {
                        pass.set_pipeline(&self.pipeline);
                        pass.set_bind_group(0, &self.bind_group, &[]);
                    }
                    Kind::Image(id) => {
                        let Some(e) = self.images.get(id) else {
                            continue;
                        };
                        pass.set_pipeline(&self.image_pipeline);
                        pass.set_bind_group(0, &self.bind_group, &[]);
                        pass.set_bind_group(1, &e.bind_group, &[]);
                    }
                    Kind::Text(key) => {
                        let Some(e) = self.text_cache.get(key) else {
                            continue;
                        };
                        pass.set_pipeline(&self.text_pipeline);
                        pass.set_bind_group(0, &self.bind_group, &[]);
                        pass.set_bind_group(1, &e.bind_group, &[]);
                    }
                }
                pass.draw(0..4, b.range.clone());
            }
        }
        // a screenshot was asked for (F12): copy this frame out before it is presented
        let shot = if self.copy_ok {
            gui_core::take_screenshot().map(|path| {
                let bpr = (w * 4).div_ceil(256) * 256;
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("screenshot"),
                    size: (bpr * h) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                enc.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: &frame.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(bpr),
                            rows_per_image: Some(h),
                        },
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                (path, buf, bpr)
            })
        } else {
            None
        };
        self.queue.submit([enc.finish()]);
        if let Some((path, buf, bpr)) = shot {
            self.save_screenshot(&path, &buf, bpr, w, h);
        }
        self.queue.present(frame);
        if reconfigure {
            self.surface.configure(&self.device, &self.config);
        }
        true
    }
}
