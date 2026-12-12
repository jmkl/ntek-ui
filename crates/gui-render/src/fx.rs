//! Shader effects, the GPU side. An effect is a fullscreen pass over the frame drawn so far:
//! the frame is copied into a scene texture and a user fragment shader (see `gui_core::fx`) draws
//! back over a rectangle of it, reading the copy.
//!
//! The only contact with the rest of the renderer: `Kind::Effect` batches in `lib.rs` end the
//! current render pass, call `FxGpu::run`, and the next pass loads what was drawn. Delete this file
//! and those few lines to remove the feature.

use std::collections::HashMap;
use std::time::Instant;

use gui_core::Rect;
use gui_core::fx::{Effect, Status};

/// The constant buffer of one run; mirrors `struct FxU` in `PRELUDE` field by field.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FxU {
    resolution: [f32; 2],
    mouse: [f32; 2],
    time: f32,
    t: f32,
    progress: f32,
    scale: f32,
    region: [f32; 4],
    params: [f32; 4],
    color: [f32; 4],
    frame: u32,
    dt: f32,
    pressed: f32,
    pad: f32,
}

const U_SIZE: u64 = std::mem::size_of::<FxU>() as u64;
/// Dynamic offsets are multiples of this (the DX12 constant buffer alignment).
const STRIDE: u64 = 256;
/// Effects per frame; more are skipped.
pub(crate) const MAX_PER_FRAME: usize = 16;

/// Appended after the user's code, so line numbers in compiler messages are the user's own.
const PRELUDE: &str = r#"
struct FxU {
    resolution: vec2<f32>,
    mouse: vec2<f32>,
    time: f32,
    t: f32,
    progress: f32,
    scale: f32,
    region: vec4<f32>,
    params: vec4<f32>,
    color: vec4<f32>,
    frame: u32,
    dt: f32,
    pressed: f32,
    pad: f32,
};
@group(0) @binding(0) var<uniform> u: FxU;
@group(0) @binding(1) var iChannel0: texture_2d<f32>;
@group(0) @binding(2) var iChannel0_sampler: sampler;

fn scene(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(iChannel0, iChannel0_sampler, uv, 0.0);
}

struct FxOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn fx_vs(@builtin(vertex_index) vi: u32) -> FxOut {
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    var o: FxOut;
    o.pos = vec4<f32>(c * 2.0 - 1.0, 0.0, 1.0);
    return o;
}
"#;

/// The entry for `fn effect(uv, px)`.
const ENTRY_NATIVE: &str = r#"
@fragment
fn fx_fs(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
    return effect(fp.xy / u.resolution, fp.xy);
}
"#;

/// The entry for a Shadertoy-style `fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>)`:
/// the `i*` globals are filled in per pixel (private variables are per invocation).
const ENTRY_TOY: &str = r#"
var<private> iResolution: vec3<f32>;
var<private> iTime: f32;
var<private> iTimeDelta: f32;
var<private> iFrame: i32;
var<private> iMouse: vec4<f32>;

@fragment
fn fx_fs(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
    iResolution = vec3<f32>(u.resolution, 1.0);
    iTime = u.t;
    iTimeDelta = u.dt;
    iFrame = i32(u.frame);
    iMouse = vec4<f32>(u.mouse, select(vec2<f32>(0.0), u.mouse, u.pressed > 0.5));
    var color = vec4<f32>(0.0);
    mainImage(&color, fp.xy);
    return color;
}
"#;

/// One effect to run this frame.
pub(crate) struct FxJob {
    pub effect: Effect,
    /// the effect's rectangle, device px
    pub region: Rect,
    /// milliseconds since a timed effect started
    pub elapsed_ms: Option<f32>,
}

struct Scene {
    tex: wgpu::Texture,
    bg: wgpu::BindGroup,
    w: u32,
    h: u32,
}

pub(crate) struct FxGpu {
    bgl: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    samp: wgpu::Sampler,
    ubuf: wgpu::Buffer,
    scene: Option<Scene>,
    /// name -> (source version, pipeline; `None` when it did not compile)
    pipes: HashMap<String, (u64, Option<wgpu::RenderPipeline>)>,
    format: wgpu::TextureFormat,
    start: Instant,
    /// seconds since `start` at the beginning of this frame, the one before, and the frame count
    now: f32,
    dt: f32,
    frame: u32,
}

impl FxGpu {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> FxGpu {
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fx"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fx"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("fx"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fx constants"),
            size: MAX_PER_FRAME as u64 * STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        FxGpu {
            bgl,
            layout,
            samp,
            ubuf,
            scene: None,
            pipes: HashMap::new(),
            format,
            start: Instant::now(),
            now: 0.0,
            dt: 0.0,
            frame: 0,
        }
    }

    /// Call once per frame that runs effects, before `prepare`.
    pub(crate) fn begin_frame(&mut self) {
        let now = self.start.elapsed().as_secs_f32();
        self.dt = (now - self.now).clamp(0.0, 1.0);
        self.now = now;
        self.frame = self.frame.wrapping_add(1);
    }

    /// Compile `name` if its source is new. Errors are caught (not a panic) and reported through
    /// `gui_core::fx::status`. True when it can run.
    fn ensure(&mut self, device: &wgpu::Device, name: &str) -> bool {
        let Some((version, src)) = gui_core::fx::source(name) else {
            self.pipes.remove(name);
            return false;
        };
        if let Some((v, p)) = self.pipes.get(name)
            && *v == version
        {
            return p.is_some();
        }
        // a Shadertoy-style source brings `mainImage`; otherwise it brings `effect`
        let entry = if src.contains("fn mainImage") {
            ENTRY_TOY
        } else {
            ENTRY_NATIVE
        };
        let full = format!("{src}\n{PRELUDE}{entry}");
        // wgpu 30: the scope is a guard; popping it yields the first validation error, if any
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(full.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("fx_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fx_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: None,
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
        });
        let err = pollster::block_on(scope.pop());
        match err {
            None => {
                gui_core::fx::set_status(name, version, Status::Ready);
                self.pipes.insert(name.to_string(), (version, Some(pipe)));
                true
            }
            Some(e) => {
                let msg = e.to_string();
                eprintln!("gui: shader effect \"{name}\" did not compile:\n{msg}");
                gui_core::fx::set_status(name, version, Status::Failed(msg));
                self.pipes.insert(name.to_string(), (version, None));
                false
            }
        }
    }

    fn scene_for(&mut self, device: &wgpu::Device, w: u32, h: u32) -> &Scene {
        let stale = self.scene.as_ref().is_none_or(|s| s.w != w || s.h != h);
        if stale {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fx scene"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fx"),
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
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.samp),
                    },
                ],
            });
            self.scene = Some(Scene { tex, bg, w, h });
        }
        self.scene.as_ref().expect("scene was just made")
    }

    /// Write the constants of effect `slot`. Called for every job before the frame is submitted.
    pub(crate) fn prepare(
        &self,
        queue: &wgpu::Queue,
        slot: usize,
        job: &FxJob,
        size: (u32, u32),
        scale: f32,
    ) {
        let (mx, my, down) = gui_core::fx::pointer();
        let r = &job.region;
        let (t, progress) = match (job.elapsed_ms, job.effect.duration_ms) {
            (Some(ms), Some(d)) => (ms / 1000.0, (ms / d).clamp(0.0, 1.0)),
            (Some(ms), None) => (ms / 1000.0, 0.0),
            _ => (self.now, 0.0),
        };
        let c = job.effect.color;
        let u = FxU {
            resolution: [size.0 as f32, size.1 as f32],
            mouse: [mx * scale, my * scale],
            time: self.now,
            t,
            progress,
            scale,
            region: [r.x, r.y, r.w, r.h],
            params: job.effect.params,
            color: [c.r, c.g, c.b, c.a],
            frame: self.frame,
            dt: self.dt,
            pressed: if down { 1.0 } else { 0.0 },
            pad: 0.0,
        };
        queue.write_buffer(&self.ubuf, slot as u64 * STRIDE, bytemuck::bytes_of(&u));
    }

    /// Run effect `slot`: copy `frame` into the scene texture, then draw over `clip` (device px,
    /// already inside the frame) reading the copy. No render pass may be open on `enc`.
    pub(crate) fn run(
        &mut self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        frame: &wgpu::Texture,
        view: &wgpu::TextureView,
        slot: usize,
        name: &str,
        clip: (u32, u32, u32, u32),
        size: (u32, u32),
    ) {
        if !self.ensure(device, name) || clip.2 == 0 || clip.3 == 0 {
            return;
        }
        let (w, h) = size;
        let _ = self.scene_for(device, w, h);
        let Some(scene) = &self.scene else { return };
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: frame,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &scene.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let Some((_, Some(pipe))) = self.pipes.get(name) else {
            return;
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fx"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_scissor_rect(clip.0, clip.1, clip.2, clip.3);
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &scene.bg, &[(slot as u64 * STRIDE) as u32]);
        pass.draw(0..4, 0..1);
    }
}
