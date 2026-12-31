//! The reference shown under the preview: everything a shader or the Rust side can use. Plain data.

/// One documented name: what you type, its type or shape, what it does.
pub struct Row {
    pub name: &'static str,
    pub ty: &'static str,
    pub doc: &'static str,
}

const fn r(name: &'static str, ty: &'static str, doc: &'static str) -> Row {
    Row { name, ty, doc }
}

pub struct Section {
    pub title: &'static str,
    pub rows: &'static [Row],
}

/// Three columns of sections, per tab of the bottom panel.
pub const COLUMNS: [&[Section]; 3] = [SHADER, UNIFORMS, RUST];
pub const WGSL: [&[Section]; 3] = [W_TYPES, W_MATH, W_VEC];
pub const EXAMPLES: [&[Section]; 3] = [E_COORDS, E_SHAPES, E_TIME];

const SHADER: &[Section] = &[
    Section {
        title: "Entry points (write one)",
        rows: &[
            r(
                "effect(uv, px)",
                "-> vec4<f32>",
                "native entry; uv 0..1 over the window, px in device pixels",
            ),
            r(
                "mainImage(&c, fragCoord)",
                "ptr, vec2",
                "Shadertoy entry (top-left origin); used when the source contains it",
            ),
            r(
                "scene(uv)",
                "-> vec4<f32>",
                "the frame drawn so far (filtered sample, clamped at the edges)",
            ),
        ],
    },
    Section {
        title: "Shadertoy names (mainImage mode)",
        rows: &[
            r("iResolution", "vec3", "window size in device px (.xy)"),
            r("iTime", "f32", "= u.t, seconds since the effect started"),
            r("iTimeDelta", "f32", "= u.dt"),
            r("iFrame", "i32", "= u.frame"),
            r(
                "iMouse",
                "vec4",
                ".xy pointer, .zw pointer while pressed (else 0)",
            ),
            r(
                "iChannel0",
                "texture_2d",
                "the frame drawn so far; sample with textureSampleLevel",
            ),
            r("iChannel0_sampler", "sampler", "sampler of iChannel0"),
        ],
    },
    Section {
        title: "Studio sliders (this tool)",
        rows: &[r(
            "// @param 0 Label min max default",
            "comment",
            "names and ranges the slider for u.params.x (index 0..3)",
        )],
    },
];

const UNIFORMS: &[Section] = &[Section {
    title: "Uniforms: the block `u`",
    rows: &[
        r("u.resolution", "vec2", "window size, device px"),
        r(
            "u.mouse",
            "vec2",
            "pointer, device px (far off-screen when outside the window)",
        ),
        r("u.pressed", "f32", "1.0 while a mouse button is down"),
        r(
            "u.time",
            "f32",
            "seconds since the renderer started (never resets)",
        ),
        r(
            "u.t",
            "f32",
            "seconds since THIS effect started (a timed effect: from 0; otherwise = u.time)",
        ),
        r(
            "u.progress",
            "f32",
            "0..1 over a timed effect's duration; 0 when it has none",
        ),
        r("u.dt", "f32", "seconds since the previous frame"),
        r("u.frame", "u32", "frame counter"),
        r("u.scale", "f32", "device px per logical px (DPI)"),
        r(
            "u.region",
            "vec4",
            "x, y, w, h of the effect's rectangle, device px",
        ),
        r("u.params", "vec4", "the four sliders; Effect::params"),
        r(
            "u.color",
            "vec4",
            "the hue slider; Effect::color (transparent unless set)",
        ),
    ],
}];

const RUST: &[Section] = &[
    Section {
        title: "Effect (what gets drawn)",
        rows: &[
            r(
                "Effect::new(\"name\")",
                "Effect",
                "by registered name; live, params 0, color transparent",
            ),
            r(".params([f32; 4]) / .param(i, v)", "Effect", "u.params"),
            r(".color(Color)", "Effect", "u.color"),
            r(
                ".duration_ms(ms)",
                "Effect",
                "plays once for ms; u.t and u.progress run from 0",
            ),
            r(
                ".still()",
                "Effect",
                "no time / pointer use: no continuous redraw",
            ),
        ],
    },
    Section {
        title: "Where it runs",
        rows: &[
            r(
                "Element::effect(e)",
                "Element",
                "inside this element's box; timed: once when it appears",
            ),
            r(
                "Element::effect_on_click(e)",
                "Element",
                "inside the box, from each click (default 300 ms)",
            ),
            r(
                "fx::set_screen(Some(e))",
                "fn",
                "the whole window, on top of everything",
            ),
            r(
                "fx::play(e)",
                "fn",
                "the whole window, once (default 300 ms)",
            ),
        ],
    },
    Section {
        title: "Registry",
        rows: &[
            r(
                "fx::register(name, wgsl)",
                "fn",
                "add or replace (recompiles on next draw)",
            ),
            r("fx::unregister(name)", "fn", "remove"),
            r(
                "fx::status(name)",
                "Status",
                "Unknown / Ready / Failed(message)",
            ),
        ],
    },
];

const W_TYPES: &[Section] = &[
    Section {
        title: "Types",
        rows: &[
            r(
                "f32 i32 u32 bool",
                "scalar",
                "float, signed, unsigned, boolean",
            ),
            r(
                "vec2<f32> vec3<f32> vec4<f32>",
                "vector",
                "also vec2f / vec3f / vec4f; swizzle .xy .rgb .xxy",
            ),
            r(
                "mat2x2<f32> mat3x3<f32> mat4x4<f32>",
                "matrix",
                "column-major",
            ),
            r("array<T, N>", "array", "fixed size, indexed with []"),
            r(
                "ptr<function, T>",
                "pointer",
                "what mainImage gets for fragColor; write with *fragColor = ...",
            ),
        ],
    },
    Section {
        title: "Declarations",
        rows: &[
            r("let x = e;", "immutable", "value of a local"),
            r("var x = e;", "mutable", "local you can assign"),
            r("const X = e;", "constant", "module or function constant"),
            r(
                "fn f(a: T) -> R { }",
                "function",
                "no recursion, no overloading",
            ),
        ],
    },
];

const W_MATH: &[Section] = &[
    Section {
        title: "Scalar and vector math (componentwise)",
        rows: &[
            r(
                "abs sign floor ceil round fract",
                "(x)",
                "fract(x) = x - floor(x)",
            ),
            r("min max clamp", "(a, b) (x, lo, hi)", "clamp(x, lo, hi)"),
            r("mix", "(a, b, t)", "a * (1 - t) + b * t"),
            r(
                "step smoothstep",
                "(edge, x) (e0, e1, x)",
                "step = 0 or 1; smoothstep = eased 0..1",
            ),
            r(
                "sin cos tan asin acos atan atan2",
                "(x) / (y, x)",
                "radians",
            ),
            r("pow exp log sqrt inverseSqrt", "(x)", "pow(x, y)"),
            r(
                "select",
                "(false_v, true_v, cond)",
                "the argument order is the reverse of a ternary",
            ),
        ],
    },
    Section {
        title: "Operators",
        rows: &[
            r(
                "%",
                "f32 / i32",
                "remainder with the sign of the left side; floor-mod is x - y * floor(x / y)",
            ),
            r(
                "&& || !",
                "bool",
                "scalar bool only; for vectors use select or mix",
            ),
            r(
                "i32(x) f32(x) u32(x)",
                "conversion",
                "explicit: WGSL never converts numbers for you",
            ),
        ],
    },
];

const W_VEC: &[Section] = &[
    Section {
        title: "Vector helpers",
        rows: &[
            r("length distance", "(v) (a, b)", "Euclidean"),
            r(
                "normalize dot cross",
                "(v) (a, b) (a, b)",
                "cross is vec3 only",
            ),
            r("reflect refract faceForward", "", "as in GLSL"),
            r(
                "vec2<f32>(x)",
                "splat",
                "all components x; vec3<f32>(v2, z) concatenates",
            ),
        ],
    },
    Section {
        title: "Textures",
        rows: &[
            r(
                "textureSampleLevel(t, s, uv, 0.0)",
                "vec4",
                "any control flow; use this one for iChannel0",
            ),
            r(
                "textureSample(t, s, uv)",
                "vec4",
                "only in uniform control flow; prefer scene(uv)",
            ),
            r("textureDimensions(t)", "vec2<u32>", "size in texels"),
        ],
    },
];

const E_COORDS: &[Section] = &[Section {
    title: "Coordinates",
    rows: &[
        r(
            "centered, aspect-correct",
            "recipe",
            "let p = (px - u.resolution * 0.5) / u.resolution.y;",
        ),
        r(
            "pointer in the same space",
            "recipe",
            "let m = (u.mouse - u.resolution * 0.5) / u.resolution.y;",
        ),
        r(
            "inside the effect's box 0..1",
            "recipe",
            "let q = (px - u.region.xy) / u.region.zw;",
        ),
        r(
            "distance to pointer in logical px",
            "recipe",
            "let d = distance(px, u.mouse) / u.scale;",
        ),
    ],
}];

const E_SHAPES: &[Section] = &[Section {
    title: "Shapes and masks",
    rows: &[
        r(
            "soft circle",
            "recipe",
            "let m = smoothstep(r, r - 2.0 * u.scale, distance(px, c));",
        ),
        r(
            "only inside the box",
            "recipe",
            "let inside = step(u.region.xy, px) * step(px, u.region.xy + u.region.zw);",
        ),
        r(
            "bend the UI",
            "recipe",
            "return scene(uv + dir * amount / u.resolution);",
        ),
        r(
            "tint by u.color",
            "recipe",
            "return vec4<f32>(mix(c.rgb, u.color.rgb, k), c.a);",
        ),
    ],
}];

const E_TIME: &[Section] = &[Section {
    title: "Time",
    rows: &[
        r(
            "play once",
            "recipe",
            "let k = 1.0 - u.progress;   // timed effect: 1 -> 0",
        ),
        r(
            "damped spring",
            "recipe",
            "let s = exp(-5.0 * u.t) * sin(u.t * 24.0);",
        ),
        r(
            "loop continuous",
            "recipe",
            "let t = u.time - 2.0 * floor(u.time / 2.0);   // 0..2 s",
        ),
        r(
            "ease out",
            "recipe",
            "let e = 1.0 - pow(1.0 - u.progress, 3.0);",
        ),
    ],
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_filled_in() {
        for sec in COLUMNS
            .iter()
            .chain(&WGSL)
            .chain(&EXAMPLES)
            .flat_map(|c| c.iter())
        {
            assert!(!sec.rows.is_empty(), "{}", sec.title);
            for row in sec.rows {
                assert!(!row.name.is_empty() && !row.doc.is_empty());
            }
        }
    }
}
