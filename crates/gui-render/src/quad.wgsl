struct Globals {
    screen: vec2<f32>,
    _pad: vec2<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;

struct Inst {
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) radius: f32,
    @location(5) border_width: f32,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) radius: f32,
    @location(5) border_width: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Inst) -> VOut {
    // triangle strip: (0,0) (1,0) (0,1) (1,1)
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let px = inst.pos + c * inst.size;
    let ndc = vec2<f32>(px.x / g.screen.x * 2.0 - 1.0, 1.0 - px.y / g.screen.y * 2.0);

    var o: VOut;
    o.clip = vec4<f32>(ndc, 0.0, 1.0);
    o.local = (c - vec2<f32>(0.5)) * inst.size;
    o.size = inst.size;
    o.color = inst.color;
    o.border_color = inst.border_color;
    o.radius = inst.radius;
    o.border_width = inst.border_width;
    return o;
}

fn sd_round_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(v: VOut) -> @location(0) vec4<f32> {
    let r = min(v.radius, min(v.size.x, v.size.y) * 0.5);
    let d = sd_round_box(v.local, v.size * 0.5, r);
    let cover = 1.0 - smoothstep(-0.5, 0.5, d);

    var col = v.color;
    if (v.border_width > 0.0) {
        let t = smoothstep(-v.border_width - 0.5, -v.border_width + 0.5, d);
        col = mix(v.color, v.border_color, t);
    }
    return vec4<f32>(col.rgb, col.a * cover);
}

@group(1) @binding(0) var glyphs: texture_2d<f32>;
@group(1) @binding(1) var glyph_samp: sampler;

@fragment
fn fs_text(v: VOut) -> @location(0) vec4<f32> {
    let uv = v.local / v.size + vec2<f32>(0.5);
    // coverage gamma < 1 thickens the soft edges a little: alpha blending in sRGB space makes
    // light-on-dark text look thin otherwise
    let a = pow(textureSample(glyphs, glyph_samp, uv).r, 0.85);
    return vec4<f32>(v.color.rgb, v.color.a * a);
}
