//! Glass: the GPU side. The frame drawn so far is copied into a texture with a blur chain (a mip pyramid),
//! then `glass.wgsl` draws rounded glass shapes over it: frosted, bent at the rim, graded, tinted, lit.
//! Optical model after tomacco/amazing-glass (MIT); see `gui_core::GlassLook` and `glass.wgsl`.
//!
//! One capture serves every glass piece that follows it until something else is drawn: panels and lenses
//! drawn back to back share a backdrop. Anything painted between two glass pieces gets a new capture
//! (and so shows through the second piece, blurred).

use gui_core::{GlassKind, GlassLook, GlassShadow, Rect};

/// The constant buffer of one draw; mirrors `struct U` in glass.wgsl field by field.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct GlassU {
    win: [f32; 4],
    shape: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    d: [f32; 4],
    tint: [f32; 4],
    dp: [f32; 4],
    cen: [f32; 4],
    opt: [f32; 4],
    lens_a: [f32; 4],
    lens_b: [f32; 4],
    lens_c: [f32; 4],
    lens_t: [f32; 4],
}

const U_SIZE: u64 = std::mem::size_of::<GlassU>() as u64;
/// Dynamic offsets are multiples of this (the DX12 constant buffer alignment).
const STRIDE: u64 = 256;
/// Slots 0..BASE hold the blur chain's own constants (one per level); glass draws start here.
const BASE: u64 = 24;
/// First chain slot of the frame backdrop and of the desktop snapshot (level i of a chain is at base + i).
const CHAIN_FRAME: u64 = 0;
const CHAIN_DESK: u64 = 9;
const MAX_MIPS: u32 = 9;
const _: () = assert!(U_SIZE <= STRIDE);

impl GlassU {
    /// A glass draw. `rect` and `radius` are logical px, `scale` device px per logical px.
    pub(crate) fn draw(
        rect: &Rect,
        radius: f32,
        look: &GlassLook,
        shadow: &Option<GlassShadow>,
        alpha: f32,
        scale: f32,
        target: (u32, u32),
        fill: bool,
    ) -> GlassU {
        let (w, h) = (target.0 as f32, target.1 as f32);
        let sh = shadow.map_or([0.0; 3], |s| [s.opacity.clamp(0.0, 1.0), s.dy, s.blur]);
        let l = &look.lens;
        GlassU {
            win: [w, h, w, h],
            // (half sizes never quite zero: an empty shape then covers no pixel)
            shape: [
                (rect.w / 2.0).max(1e-3),
                (rect.h / 2.0).max(1e-3),
                radius.max(0.0),
                scale,
            ],
            a: [look.depth, look.bezel, look.max_bezel, look.zoom],
            b: [look.dispersion, look.blur, look.saturate, look.lum],
            c: [look.contrast, look.rim, look.rim_width, look.shade],
            d: [look.light, sh[0], sh[1], sh[2]],
            tint: look.tint,
            dp: [0.0; 4],
            cen: [
                (rect.x + rect.w / 2.0) * scale,
                (rect.y + rect.h / 2.0) * scale,
                0.0,
                0.0,
            ],
            opt: [
                fill as u8 as f32,
                look.rim_frost,
                0.0,
                alpha.clamp(0.0, 1.0),
            ],
            lens_a: [0.0, l.frost, l.zoom, l.depth],
            lens_b: [l.rim_max, l.rim_frac, l.bright, l.highlight],
            lens_c: [l.dark_line, l.shadow, l.shadow_dy, l.shadow_blur],
            lens_t: l.tint,
        }
    }

    /// Read the desktop snapshot of `size` whose pixel (`origin`) is the target's top left.
    pub(crate) fn on_snapshot(mut self, size: (u32, u32), origin: (f32, f32)) -> GlassU {
        self.win = [size.0 as f32, size.1 as f32, size.0 as f32, size.1 as f32];
        self.cen[2] = origin.0;
        self.cen[3] = origin.1;
        self
    }

    /// How far outside its rectangle a draw can put pixels (device px): its drop shadow.
    pub(crate) fn reach(
        kind: GlassKind,
        look: &GlassLook,
        shadow: &Option<GlassShadow>,
        scale: f32,
    ) -> f32 {
        let r = match kind {
            GlassKind::Pane => shadow.map_or(0.0, |s| s.dy.abs() + s.blur),
            GlassKind::Lens => {
                if look.lens.shadow > 0.0 {
                    look.lens.shadow_dy.abs() + look.lens.shadow_blur
                } else {
                    0.0
                }
            }
        };
        (r * scale).ceil() + 2.0
    }
}

struct Backdrop {
    tex: wgpu::Texture,
    w: u32,
    h: u32,
    mips: u32,
    /// the first slot of this texture's chain constants
    chain: u64,
    /// reading all levels (the glass draws)
    bg: wgpu::BindGroup,
    /// reading level i-1 only, for building level i
    down_bg: Vec<wgpu::BindGroup>,
    views: Vec<wgpu::TextureView>,
}

/// A readback of a coarse level of the backdrop, asked for this frame and read some frames later.
struct LumaPending {
    buf: wgpu::Buffer,
    ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// size of the level in pixels, bytes per row
    lw: u32,
    lh: u32,
    bpr: u32,
    /// shift from full-size pixels to the level's
    shift: u32,
    bgra: bool,
    /// tag, rectangle in device px
    items: Vec<(u64, Rect)>,
}

pub(crate) struct GlassGpu {
    bgl: wgpu::BindGroupLayout,
    pipe_down: wgpu::RenderPipeline,
    pipe_pane: wgpu::RenderPipeline,
    pipe_lens: wgpu::RenderPipeline,
    samp_lin: wgpu::Sampler,
    samp_ani: wgpu::Sampler,
    ubuf: wgpu::Buffer,
    slots: u64,
    backdrop: Option<Backdrop>,
    /// the captured desktop behind the window (window sized); `desk_valid` once a picture was uploaded
    desk: Option<Backdrop>,
    desk_valid: bool,
    /// bumped when the buffer or backdrop is remade, so the constants of the blur chain are written again
    epoch: u64,
    written_epoch: u64,
    pending: Option<LumaPending>,
    format: wgpu::TextureFormat,
}

fn make_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    fs: &str,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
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

fn make_ubuf(device: &wgpu::Device, slots: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("glass constants"),
        size: slots * STRIDE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl GlassGpu {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> GlassGpu {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(U_SIZE),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                tex_entry(2),
                tex_entry(3),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipe_down = make_pipeline(device, &shader, &layout, format, "fs_down", None);
        let pipe_pane = make_pipeline(
            device,
            &shader,
            &layout,
            format,
            "fs_pane",
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let pipe_lens = make_pipeline(
            device,
            &shader,
            &layout,
            format,
            "fs_lens",
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let samp = |aniso: u16| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glass"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: aniso,
                ..Default::default()
            })
        };
        let slots = BASE + 16;
        GlassGpu {
            bgl,
            pipe_down,
            pipe_pane,
            pipe_lens,
            samp_lin: samp(1),
            samp_ani: samp(16),
            ubuf: make_ubuf(device, slots),
            slots,
            backdrop: None,
            desk: None,
            desk_valid: false,
            epoch: 1,
            written_epoch: 0,
            pending: None,
            format,
        }
    }

    fn make_bg(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.ubuf,
                        offset: 0,
                        size: wgpu::BufferSize::new(U_SIZE),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.samp_lin),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.samp_ani),
                },
            ],
        })
    }

    fn make_backdrop(&self, device: &wgpu::Device, w: u32, h: u32, chain: u64) -> Backdrop {
        let mips = (32 - w.max(h).max(1).leading_zeros()).clamp(1, MAX_MIPS);
        // COPY_SRC: the brightness readback copies a coarse level out of either backdrop
        let usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass backdrop"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage,
            view_formats: &[],
        });
        let views: Vec<wgpu::TextureView> = (0..mips)
            .map(|i| {
                tex.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let full = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.make_bg(device, &full);
        let down_bg = (1..mips as usize)
            .map(|i| self.make_bg(device, &views[i - 1]))
            .collect();
        Backdrop {
            tex,
            w,
            h,
            mips,
            chain,
            bg,
            down_bg,
            views,
        }
    }

    /// Size of the desktop snapshot texture, once one was uploaded.
    #[allow(dead_code)]
    pub(crate) fn desktop_size(&self) -> Option<(u32, u32)> {
        self.desk
            .as_ref()
            .filter(|_| self.desk_valid)
            .map(|d| (d.w, d.h))
    }

    /// The glass has a picture of the desktop to draw over.
    pub(crate) fn has_desktop(&self) -> bool {
        self.desk_valid
    }

    /// Upload a picture of the desktop (BGRA, the size of the target) and build its blur chain. False if it does not
    /// fit the texture (the window was resized meanwhile): it is dropped, the next capture will.
    pub(crate) fn upload_desktop(
        &mut self,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        data: &[u8],
        w: u32,
        h: u32,
    ) -> bool {
        let Some(d) = &self.desk else { return false };
        if d.w != w || d.h != h || data.len() < (w as usize) * (h as usize) * 4 {
            return false;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &d.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.chain(enc, d);
        self.desk_valid = true;
        true
    }

    /// Make the constants buffer big enough for `draws` glass draws and the backdrop texture the size of the target.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        draws: usize,
        desk_size: Option<(u32, u32)>,
    ) {
        let need = BASE + draws as u64;
        let mut remake = false;
        if need > self.slots {
            self.slots = need.next_power_of_two();
            self.ubuf = make_ubuf(device, self.slots);
            remake = true;
        }
        let stale = match &self.backdrop {
            Some(b) => b.w != w || b.h != h,
            None => true,
        };
        if stale || remake {
            self.backdrop = Some(self.make_backdrop(device, w, h, CHAIN_FRAME));
            self.epoch += 1;
        }
        if let Some((dw, dh)) = desk_size {
            let stale = match &self.desk {
                Some(b) => b.w != dw || b.h != dh,
                None => true,
            };
            if stale || remake {
                self.desk = Some(self.make_backdrop(device, dw, dh, CHAIN_DESK));
                self.desk_valid = false;
                self.epoch += 1;
            }
        }
        if self.written_epoch != self.epoch {
            // the blur chains' constants: one slot per level of each texture
            for bd in [&self.backdrop, &self.desk].into_iter().flatten() {
                for i in 1..bd.mips {
                    let (sw, sh) = ((bd.w >> (i - 1)).max(1), (bd.h >> (i - 1)).max(1));
                    let (ow, oh) = ((bd.w >> i).max(1), (bd.h >> i).max(1));
                    let mut u = GlassU::zeroed_bytes();
                    u.dp = [1.0 / sw as f32, 1.0 / sh as f32, ow as f32, oh as f32];
                    u.win = [sw as f32, sh as f32, sw as f32, sh as f32];
                    queue.write_buffer(
                        &self.ubuf,
                        (bd.chain + i as u64) * STRIDE,
                        bytemuck::bytes_of(&u),
                    );
                }
            }
            self.written_epoch = self.epoch;
        }
    }

    /// Upload the constants of this frame's glass draws.
    pub(crate) fn upload(&self, queue: &wgpu::Queue, draws: &[GlassU]) {
        if draws.is_empty() {
            return;
        }
        let mut bytes = vec![0u8; draws.len() * STRIDE as usize];
        for (i, d) in draws.iter().enumerate() {
            let at = i * STRIDE as usize;
            bytes[at..at + U_SIZE as usize].copy_from_slice(bytemuck::bytes_of(d));
        }
        queue.write_buffer(&self.ubuf, BASE * STRIDE, &bytes);
    }

    /// Copy the target (everything drawn so far) into the backdrop and build its blur chain. Ends no pass: call between passes.
    pub(crate) fn capture(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture) {
        let Some(b) = &self.backdrop else { return };
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &b.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: b.w,
                height: b.h,
                depth_or_array_layers: 1,
            },
        );
        self.chain(enc, b);
    }

    /// Build levels 1.. of `b` from level 0.
    fn chain(&self, enc: &mut wgpu::CommandEncoder, b: &Backdrop) {
        for i in 1..b.mips as usize {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass blur chain"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &b.views[i],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe_down);
            pass.set_bind_group(
                0,
                &b.down_bg[i - 1],
                &[((b.chain + i as u64) * STRIDE) as u32],
            );
            pass.draw(0..4, 0..1);
        }
    }

    /// Draw glass `idx` (the index into this frame's `draws`).
    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        idx: usize,
        kind: GlassKind,
        desktop: bool,
    ) {
        let b = match (&self.desk, desktop && self.desk_valid) {
            (Some(d), true) => d,
            _ => match &self.backdrop {
                Some(b) => b,
                None => return,
            },
        };
        pass.set_pipeline(match kind {
            GlassKind::Pane => &self.pipe_pane,
            GlassKind::Lens => &self.pipe_lens,
        });
        pass.set_bind_group(0, &b.bg, &[((BASE + idx as u64) * STRIDE) as u32]);
        pass.draw(0..4, 0..1);
    }

    // ---- brightness behind the glass ----

    /// Ask for a coarse level of the backdrop just built, to measure the brightness behind the named glass pieces. Skipped while
    /// an earlier readback is still on its way.
    pub(crate) fn request_luma(
        &mut self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        items: Vec<(u64, Rect)>,
        from_desktop: bool,
    ) {
        if self.pending.is_some() || items.is_empty() {
            return;
        }
        let Some(b) = (if from_desktop && self.desk_valid {
            &self.desk
        } else {
            &self.backdrop
        }) else {
            return;
        };
        // a level about 128 px wide: coarse enough to cost nothing, fine enough to tell a dark corner from a bright one
        let mut shift = 0;
        while shift + 1 < b.mips && (b.w >> shift) > 128 {
            shift += 1;
        }
        let (lw, lh) = ((b.w >> shift).max(1), (b.h >> shift).max(1));
        let bpr = (lw * 4).div_ceil(256) * 256;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass luma"),
            size: bpr as u64 * lh as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &b.tex,
                mip_level: shift,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bpr),
                    rows_per_image: Some(lh),
                },
            },
            wgpu::Extent3d {
                width: lw,
                height: lh,
                depth_or_array_layers: 1,
            },
        );
        self.pending = Some(LumaPending {
            buf,
            ready: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            lw,
            lh,
            bpr,
            shift,
            bgra: matches!(
                self.format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
            ),
            items,
        });
    }

    /// Start the mapping of a readback asked for in this frame (after the commands were submitted).
    pub(crate) fn map_luma(&self) {
        if let Some(p) = &self.pending {
            let ready = p.ready.clone();
            p.buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                if r.is_ok() {
                    ready.store(true, std::sync::atomic::Ordering::Release);
                }
            });
        }
    }

    /// Publish the brightness of a finished readback, if there is one. Call once per frame.
    pub(crate) fn poll_luma(&mut self, device: &wgpu::Device) {
        let _ = device.poll(wgpu::PollType::Poll);
        let done = self
            .pending
            .as_ref()
            .is_some_and(|p| p.ready.load(std::sync::atomic::Ordering::Acquire));
        if !done {
            return;
        }
        let Some(p) = self.pending.take() else { return };
        {
            let Ok(view) = p.buf.slice(..).get_mapped_range() else {
                p.buf.unmap();
                return;
            };
            let px = |x: u32, y: u32| -> f32 {
                let i = (y * p.bpr + x * 4) as usize;
                let (r, g, b) = if p.bgra {
                    (view[i + 2], view[i + 1], view[i])
                } else {
                    (view[i], view[i + 1], view[i + 2])
                };
                (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
            };
            for (tag, r) in &p.items {
                let k = (1u32 << p.shift) as f32;
                let x0 = ((r.x / k).floor().max(0.0) as u32).min(p.lw - 1);
                let y0 = ((r.y / k).floor().max(0.0) as u32).min(p.lh - 1);
                let x1 = (((r.x + r.w) / k).ceil().max(0.0) as u32).clamp(x0 + 1, p.lw);
                let y1 = (((r.y + r.h) / k).ceil().max(0.0) as u32).clamp(y0 + 1, p.lh);
                let mut sum = 0.0;
                let mut n = 0.0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        sum += px(x, y);
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    gui_core::publish_backdrop_luma(*tag, sum / n);
                }
            }
        }
        p.buf.unmap();
    }
}

impl GlassU {
    fn zeroed_bytes() -> GlassU {
        bytemuck::Zeroable::zeroed()
    }
}
