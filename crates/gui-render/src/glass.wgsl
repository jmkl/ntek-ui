// Glass: the optical model and presets after tomacco/amazing-glass (MIT, (c) 2026 Ivan Tomac), as worked out for the
// rustyfiles `glass` engine (glass.hlsl). Ported to WGSL for in-app glass: the backdrop is the frame drawn so far, copied into
// a texture with a mip chain (fs_down builds it); fs_pane and fs_lens draw a rounded glass shape over it.
//
// UNITS. Shape, rim width, thickness, blur and line widths are logical px ("CSS px"). The target is in device px; s = u.shape.w is
// device px per logical px. Geometry is worked in logical px (p = device offset / s) and converted back for texture reads.
// y points DOWN everywhere, so the light direction (cos a, sin a) with a = -135 deg is the top left.
//
// COLOUR SPACE. Everything is sRGB-encoded values (the surface is not an sRGB format): grade, tint and rim light work on them directly.

struct U {
    win: vec4<f32>,     // xy: backdrop texture size px (= target size)
    shape: vec4<f32>,   // xy: half size, logical px   z: corner radius, logical px   w: s
    a: vec4<f32>,       // x: depth (thickness factor)  y: bezel (rim, share of the short side)  z: max bezel px  w: zoom
    b: vec4<f32>,       // x: dispersion  y: blur sigma px (frost)  z: saturate  w: lum
    c: vec4<f32>,       // x: contrast  y: rim gain  z: rim width px  w: shade (inner dark line)
    d: vec4<f32>,       // x: light angle deg  y: outer shadow opacity at the outline (0 = none)  z: shadow offset down  w: shadow reach
    tint: vec4<f32>,
    dp: vec4<f32>,      // down pass: xy source texel size, zw output size px
    cen: vec4<f32>,     // xy: centre of the shape in the target, device px   zw: where the target's top left is in the backdrop texture (desktop snapshot), device px
    opt: vec4<f32>,     // x: 1 = the shape fills the whole window, its corners are not cut here (the system cuts a window's)  y: share of the frost left at the very edge  w: opacity of the whole piece
    lens_a: vec4<f32>,  // y: frost sigma px  z: zoom  w: thickness (share of the rim width)
    lens_b: vec4<f32>,  // x: rim width max px  y: rim width as a share of the short side  z: brightness  w: highlight line gain
    lens_c: vec4<f32>,  // x: dark line gain  y: shadow opacity (0 = none)  z: shadow offset y px  w: shadow blur px
    lens_t: vec4<f32>,  // tint rgb, a
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tA: texture_2d<f32>;
@group(0) @binding(2) var sLin: sampler;   // linear, clamp
@group(0) @binding(3) var sAni: sampler;   // anisotropic, clamp: for the rim, where the image is squeezed in one direction

const IOR: f32 = 1.5;
const LUMA_W: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const MAX_LOD: f32 = 8.0;

// Catmull-Rom (bicubic) read of mip 0 at texel position q, in 9 bilinear taps.
fn tap_cubic(q: vec2<f32>) -> vec3<f32> {
    let c1 = floor(q - 0.5) + 0.5;
    let f = q - c1;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let sz = u.win.xy;
    let t0 = (c1 - 1.0) / sz;
    let t3 = (c1 + 2.0) / sz;
    let t12 = (c1 + w2 / w12) / sz;
    var r = textureSampleLevel(tA, sLin, vec2<f32>(t0.x, t0.y), 0.0).rgb * (w0.x * w0.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t12.x, t0.y), 0.0).rgb * (w12.x * w0.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t3.x, t0.y), 0.0).rgb * (w3.x * w0.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t0.x, t12.y), 0.0).rgb * (w0.x * w12.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t12.x, t12.y), 0.0).rgb * (w12.x * w12.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t3.x, t12.y), 0.0).rgb * (w3.x * w12.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t0.x, t3.y), 0.0).rgb * (w0.x * w3.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t12.x, t3.y), 0.0).rgb * (w12.x * w3.y);
    r += textureSampleLevel(tA, sLin, vec2<f32>(t3.x, t3.y), 0.0).rgb * (w3.x * w3.y);
    return saturate(r);
}

// q: read position in texels; gx, gy: its change per output pixel; major: the longer of the two; lod_frost: blur level (0 = sharp).
fn tap_smooth(q: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>, major: f32, lod_frost: f32) -> vec3<f32> {
    let sz = u.win.xy;
    let uv = q / sz;
    let w = saturate(lod_frost * 2.0);
    var fr = vec3<f32>(0.0);
    var sh = vec3<f32>(0.0);
    if (w > 0.0) {
        fr = textureSampleLevel(tA, sLin, uv, max(lod_frost, log2(max(major, 1.0)) - 1.0)).rgb;
    }
    if (w < 1.0) {
        sh = textureSampleGrad(tA, sAni, uv, gx / sz, gy / sz).rgb;
        if (major < 1.5) {
            sh = mix(tap_cubic(q), sh, smoothstep(1.05, 1.5, major));
        }
    }
    return mix(sh, fr, w);
}

struct VOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> VOut {
    // triangle strip over the whole target: (-1,-1) (1,-1) (-1,1) (1,1)
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    var o: VOut;
    o.pos = vec4<f32>(c * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// One level of the blur chain: 13 tap downsample (Jimenez, "Next generation post processing in Call of Duty: Advanced Warfare").
@fragment
fn fs_down(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = fp.xy / u.dp.zw;
    let t = u.dp.xy;
    let e = textureSampleLevel(tA, sLin, uv, 0.0);
    let a = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(-2.0, 2.0), 0.0);
    let b = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(0.0, 2.0), 0.0);
    let c = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(2.0, 2.0), 0.0);
    let d = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(-2.0, 0.0), 0.0);
    let f = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(2.0, 0.0), 0.0);
    let g = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(-2.0, -2.0), 0.0);
    let h = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(0.0, -2.0), 0.0);
    let i = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(2.0, -2.0), 0.0);
    let j = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(-1.0, 1.0), 0.0);
    let k = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(1.0, 1.0), 0.0);
    let l = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(-1.0, -1.0), 0.0);
    let m = textureSampleLevel(tA, sLin, uv + t * vec2<f32>(1.0, -1.0), 0.0);
    return e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
}

struct SD {
    d: f32,
    n: vec2<f32>,
};

// Rounded box: half sizes h, corner radius r. p from the centre. d is negative inside; n the outward unit normal.
fn shape_dist(p: vec2<f32>, h: vec2<f32>, r: f32) -> SD {
    let q = abs(p) - (h - vec2<f32>(r));
    let sg = vec2<f32>(select(-1.0, 1.0, p.x >= 0.0), select(-1.0, 1.0, p.y >= 0.0));
    var o: SD;
    if (q.x > 0.0 && q.y > 0.0) {
        let l = length(q);
        o.n = q / l * sg;
        o.d = l - r;
        return o;
    }
    o.n = select(vec2<f32>(0.0, sg.y), vec2<f32>(sg.x, 0.0), q.x > q.y);
    o.d = max(q.x, q.y) - r;
    return o;
}

// Height profile of the rim: a squircle, vertical at the edge (t = 0), flat on top (t = 1). 1 - (1-t)^4 written without the cancellation.
fn height_profile(t: f32) -> f32 {
    let q = t * (4.0 - t * (6.0 - t * (4.0 - t)));
    return pow(max(q, 0.0), 0.25);
}

// Slope -> incidence angle -> Snell's law -> sideways shift of the ray over the glass thickness T, in px.
fn rim_shift(t: f32, B: f32, T: f32) -> f32 {
    if (t >= 1.0) {
        return 0.0;
    }
    let t0 = max(t, 0.001);
    let t1 = min(t0 + 0.001, 1.0);
    let slope = (height_profile(t1) - height_profile(t0)) / 0.001 * T / B;
    let inc = atan(slope);
    let refr = asin(sin(inc) / IOR);
    return T * tan(inc - refr);
}

fn sigma_to_lod(sigma_device: f32) -> f32 {
    return min(log2(max(1.0, 1.2 * sigma_device)), MAX_LOD);
}

// The panel: frosted, bent at the rim, graded, tinted, lit.
@fragment
fn fs_pane(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
    let s = u.shape.w;
    let pw = fp.xy - u.cen.xy;
    let p = pw / s;
    let h = u.shape.xy;
    let r = min(u.shape.z, min(h.x, h.y));
    let B = max(4.0, min(u.a.z, min(2.0 * h.x, 2.0 * h.y) * u.a.y));
    // DEPTH AND DIRECTION: the depth into the glass (how far a ray is bent) comes from the true outline, the direction from a rounder
    // box (radius at least B), so the bend turns smoothly through the corners.
    let rO = min(max(r, B), min(h.x, h.y));
    let n = shape_dist(p, h, rO).n;
    let D = -shape_dist(p, h, r).d;
    var cov = saturate(D * s + 0.5);
    if (u.opt.x > 0.5) {
        cov = 1.0;
    }
    let off = u.cen.zw;

    // read position without dispersion and its footprint; outside every branch (derivatives need uniform control flow)
    var v0 = -n * rim_shift(saturate(D / B), B, B * u.a.x);
    if (u.a.w != 1.0) {
        v0 = v0 - p * (1.0 - 1.0 / u.a.w);
    }
    let q0 = fp.xy + v0 * s;
    var gx = dpdxFine(q0);
    var gy = dpdyFine(q0);
    var major = max(length(gx), length(gy));
    let glim = 48.0 / max(48.0, major);
    gx = gx * glim;
    gy = gy * glim;
    major = major * glim;

    // outer drop shadow: the shape moved down, soft, only outside the glass
    var sh = 0.0;
    if (u.d.y > 0.0) {
        let d2 = shape_dist(p - vec2<f32>(0.0, u.d.z), h, r).d;
        let t = saturate(d2 / max(u.d.w, 0.01));
        sh = u.d.y * (1.0 - t * t * (3.0 - 2.0 * t)) * (1.0 - cov);
    }

    var col = vec3<f32>(0.0);
    if (cov > 0.0) {
        let T = B * u.a.x;
        let t = saturate(D / B);
        let rim = rim_shift(t, B, T);
        var v = -n * rim;
        if (u.a.w != 1.0) {
            v = v - p * (1.0 - 1.0 / u.a.w);
        }
        // frost: the blur is in the pyramid, taken before the displacement. The outermost ring reads a sharper level.
        let lod = sigma_to_lod(u.b.y * s) * mix(u.opt.y, 1.0, smoothstep(0.0, 1.0, t));
        let k = vec3<f32>(1.0 + u.b.x, 1.0, 1.0 - u.b.x);
        var c: vec3<f32>;
        c.r = tap_smooth(fp.xy + off + v * (k.r * s), gx, gy, major, lod).r;
        c.g = tap_smooth(fp.xy + off + v * (k.g * s), gx, gy, major, lod).g;
        c.b = tap_smooth(fp.xy + off + v * (k.b * s), gx, gy, major, lod).b;

        // saturation, then lum * contrast as one linear transfer
        let luma = dot(c, LUMA_W);
        c = saturate(mix(vec3<f32>(luma), c, u.b.z));
        c = saturate(c * (u.b.w * u.c.x) + 0.5 * (1.0 - u.c.x));
        // tint
        c = mix(c, u.tint.rgb, u.tint.a);

        // rim light and the inner dark line
        let ang = radians(u.d.x);
        let L = vec2<f32>(cos(ang), sin(ang));
        let facing = dot(n, L);
        let lit = pow(max(0.0, facing), 1.6);
        let back = pow(max(0.0, -facing), 2.2) * 0.55;
        let Dd = D * s;
        let rw = max(u.c.z * s, 1.0);
        let glow = 0.55 * B * s;
        let aa = saturate(Dd + 1.0);
        let ln = exp(-(Dd / rw) * (Dd / rw)) * (0.22 + 0.78 * (lit + back));
        let soft = exp(-Dd / glow) * 0.22 * (lit + 0.6 * back);
        let alpha = min(1.0, (ln + soft) * aa * u.c.y);
        let dz = (Dd - 1.6 * rw) / (0.9 * rw);
        let shade = exp(-dz * dz) * u.c.w * aa * (1.0 - lit);
        c = mix(c, vec3<f32>(1.0), alpha);
        c = mix(c, vec3<f32>(0.0), shade);
        col = c;
    }
    let a = cov + sh;
    return vec4<f32>(col * cov, a) * u.opt.w;
}

// LENS: a clear, sharp piece of glass (the selection pill of a list). The same optics as the panel, reading the same backdrop,
// nearly without frost. No screen derivatives here, so every read is a level read whose level is the frost plus a term that grows
// towards the edge, where the picture is squeezed.
@fragment
fn fs_lens(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
    let s = u.shape.w;
    let p = (fp.xy - u.cen.xy) / s;
    let h = u.shape.xy;
    let hmin = min(h.x, h.y);
    let r = min(u.shape.z, hmin);
    let B = max(1.0, min(u.lens_b.x, 2.0 * hmin * u.lens_b.y));
    let T = B * u.lens_a.w;
    let opacity = u.opt.w;

    let rO = min(max(r, B), hmin);
    let n = shape_dist(p, h, rO).n;
    let D = -shape_dist(p, h, r).d;
    let cov = saturate(D * s + 0.5);

    // the soft shadow on what is around the lens: the shape moved down, blurred; not under the lens itself
    var sh = 0.0;
    if (u.lens_c.y > 0.0) {
        let d2 = shape_dist(p - vec2<f32>(0.0, u.lens_c.z), h, r).d;
        let sig = max(u.lens_c.w * 0.5, 0.01);
        sh = u.lens_c.y / (1.0 + exp(clamp(1.702 * d2 / sig, -30.0, 30.0))) * (1.0 - cov) * opacity;
    }
    var o = vec4<f32>(0.0, 0.0, 0.0, sh);

    let covL = cov * opacity;
    if (covL > 0.0) {
        let t = saturate(D / B);
        let rim = rim_shift(t, B, T);
        let v = -n * rim - p * (1.0 - 1.0 / u.lens_a.z);
        let t1 = max(t, 0.002);
        let t2 = min(t1 + 0.02, 1.0);
        let dRim = (rim_shift(t2, B, T) - rim_shift(t1, B, T)) / (max(t2 - t1, 1e-4) * B);
        let squeeze = max(1.0, abs(1.0 + dRim));
        let lod = min(sigma_to_lod(u.lens_a.y * s) + 0.5 * log2(squeeze), MAX_LOD);
        let uv = (fp.xy + u.cen.zw + v * s) / u.win.xy;
        var c = textureSampleLevel(tA, sLin, uv, lod).rgb;

        // the panel's grade, then brighter, then the lens's own tint
        let luma = dot(c, LUMA_W);
        c = saturate(mix(vec3<f32>(luma), c, u.b.z));
        c = saturate(c * (u.b.w * u.c.x) + 0.5 * (1.0 - u.c.x));
        c = saturate(c * u.lens_b.z);
        c = mix(c, u.lens_t.rgb, u.lens_t.a);

        // light: a highlight line just inside the edge, strongest where the light comes from, a soft glow behind it, and a faint dark
        // line further in on the opposite side
        let ang = radians(u.d.x);
        let facing = dot(n, vec2<f32>(cos(ang), sin(ang)));
        let lit = pow(max(0.0, facing), 1.6);
        let back = pow(max(0.0, -facing), 1.6);
        let Dd = D * s;
        let rw = max(0.9 * s, 1.0);
        let aa = saturate(Dd + 1.0);
        let e = (Dd - 0.8 * rw) / rw;
        let edge_line = exp(-e * e) * (0.25 + 0.75 * lit);
        let glow = exp(-Dd / (0.5 * B * s)) * 0.2 * lit;
        c = mix(c, vec3<f32>(1.0), min(1.0, (edge_line + glow) * aa * u.lens_b.w));
        let dz = (Dd - 2.4 * rw) / (1.2 * rw);
        c = mix(c, vec3<f32>(0.0), exp(-dz * dz) * back * aa * u.lens_c.x);

        o = vec4<f32>(c * covL + o.rgb * (1.0 - covL), covL + o.a * (1.0 - covL));
    }
    return o;
}
