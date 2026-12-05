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
    @location(6) color2: vec4<f32>,
    // x = mode (0 rect, 1 gradient, 2 shadow), yz = direction (gradient) / blur,0 (shadow)
    @location(7) params: vec4<f32>,
    // corner radii: top-left, top-right, bottom-right, bottom-left (rects, gradients, images)
    @location(8) radii: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) radius: f32,
    @location(5) border_width: f32,
    @location(6) color2: vec4<f32>,
    @location(7) params: vec4<f32>,
    @location(8) radii: vec4<f32>,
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
    o.color2 = inst.color2;
    o.params = inst.params;
    o.radii = inst.radii;
    return o;
}

fn sd_round_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// rounded box with a radius per corner: (tl, tr, br, bl); y points down
fn sd_round_box4(p: vec2<f32>, half: vec2<f32>, r: vec4<f32>) -> f32 {
    let side = select(vec2<f32>(r.x, r.w), vec2<f32>(r.y, r.z), p.x > 0.0);
    let rad = select(side.x, side.y, p.y > 0.0);
    let q = abs(p) - half + vec2<f32>(rad);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

@fragment
fn fs_main(v: VOut) -> @location(0) vec4<f32> {
    let mode = v.params.x;
    if (mode > 1.5) {
        // shadow: `color2` holds the casting box (x, y, w, h) relative to the quad's top-left;
        // the quad itself is that box grown by the blur on every side
        let c = v.local + v.size * 0.5;
        let half = v.color2.zw * 0.5;
        let p = c - v.color2.xy - half;
        let r = min(v.radius, min(half.x, half.y));
        let d = sd_round_box(p, half, r);
        let blur = max(v.params.y, 0.001);
        // smooth falloff centred on the edge, `blur` px wide
        let t = 1.0 - smoothstep(-blur * 0.5, blur * 0.5, d);
        return vec4<f32>(v.color.rgb, v.color.a * t);
    }

    let rmax = min(v.size.x, v.size.y) * 0.5;
    let d = sd_round_box4(v.local, v.size * 0.5, min(v.radii, vec4<f32>(rmax)));
    let cover = 1.0 - smoothstep(-0.5, 0.5, d);

    var fill = v.color;
    if (mode > 0.5) {
        // linear gradient along `dir`; 0 at the box edge facing against it, 1 at the far edge
        let dir = v.params.yz;
        let extent = abs(dir.x) * v.size.x + abs(dir.y) * v.size.y;
        let t = clamp(dot(v.local, dir) / max(extent, 1.0) + 0.5, 0.0, 1.0);
        // premultiplied mix so a fade to transparent doesn't go grey
        let a = vec4<f32>(v.color.rgb * v.color.a, v.color.a);
        let b = vec4<f32>(v.color2.rgb * v.color2.a, v.color2.a);
        let m = mix(a, b, t);
        fill = vec4<f32>(select(vec3<f32>(0.0), m.rgb / m.a, m.a > 0.0), m.a);
    }
    var col = fill;
    if (v.border_width > 0.0) {
        let t = smoothstep(-v.border_width - 0.5, -v.border_width + 0.5, d);
        col = mix(fill, v.border_color, t);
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

// images: sampled RGBA (same bind group layout as text), multiplied by the tint (`color`),
// rounded by the same SDF
@fragment
fn fs_image(v: VOut) -> @location(0) vec4<f32> {
    let uv = v.local / v.size + vec2<f32>(0.5);
    let rmax = min(v.size.x, v.size.y) * 0.5;
    let d = sd_round_box4(v.local, v.size * 0.5, min(v.radii, vec4<f32>(rmax)));
    let cover = 1.0 - smoothstep(-0.5, 0.5, d);
    let t = textureSample(glyphs, glyph_samp, uv);
    return vec4<f32>(t.rgb * v.color.rgb, t.a * v.color.a * cover);
}
