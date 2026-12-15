# Writing shaders for `gui::fx` (a brief for an LLM)

Give this whole file to an LLM, then describe the effect you want. It says exactly what a shader here may use
and what it may not, so the answer should compile the first time. Everything below is checked against the
library source (`crates/gui-render/src/fx.rs`, `crates/gui-core/src/fx.rs`).

> **Copy-paste prompt**
>
> Using SHADER.md as the only specification, write one WGSL file for gui::fx that does: *<describe the effect,
> where it runs (button, card, whole window), whether it plays once on click or runs continuously>*. Reply with
> the file only, in one code block. Start with a one-line comment saying what it does and how to run it, add
> `// @param` lines for every tunable number, use only the names listed in SHADER.md, and obey "Rules and
> traps".

---

## 1. What a shader is

An effect is a **post-process**: the UI is drawn first, then your WGSL function runs for every pixel inside the
effect's rectangle and returns the new color for that pixel. It can read the frame that was drawn so far
(`scene(uv)`), so it can tint, blur-ish, distort, pixelate, draw rings, vignettes, scanlines, glitches...

You write **one function** (plus any helper functions or constants). The library adds the bindings, the vertex
stage and `main` **after** your code, so line numbers in compiler errors are your own.

There are two entry styles. Use one per file.

### Native entry (preferred)

```wgsl
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    return scene(uv);
}
```

* `uv`: position over the **whole window**, 0..1, origin top left.
* `px`: the same position in **device pixels** (`uv * u.resolution`), origin top left.
* Returns straight RGBA, 0..1, which **replaces** the pixel.

### Shadertoy entry

If the source contains the text `fn mainImage`, it runs in Shadertoy mode:

```wgsl
fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>) {
    let uv = fragCoord / iResolution.xy;
    *fragColor = textureSampleLevel(iChannel0, iChannel0_sampler, uv, 0.0);
}
```

`fragCoord` is in device pixels with the origin at the **top left** (not bottom left as in GLSL Shadertoy).
In this mode the native `effect` function is not called.

> Trap: the check is a plain text search for `fn mainImage`. Do not write those words anywhere (not even in a
> comment) in a native-entry shader.

---

## 2. Everything you can use

### The uniform block `u`

Available in both entry styles.

| Name | Type | Meaning |
|---|---|---|
| `u.resolution` | `vec2<f32>` | window size, device px |
| `u.mouse` | `vec2<f32>` | pointer position, device px, origin top left. Far off-screen when the pointer is outside the window |
| `u.pressed` | `f32` | `1.0` while a mouse button is down, else `0.0` |
| `u.time` | `f32` | seconds since the renderer started; never resets |
| `u.t` | `f32` | seconds since **this effect started**. For a timed (one-shot) effect it starts at 0; otherwise it equals `u.time` |
| `u.progress` | `f32` | `0..1` over a timed effect's duration; `0.0` for an effect without a duration |
| `u.dt` | `f32` | seconds since the previous frame |
| `u.frame` | `u32` | frame counter |
| `u.scale` | `f32` | device px per logical px (DPI scale; 1.0, 1.25, 1.5, 2.0 ...) |
| `u.region` | `vec4<f32>` | `x, y, w, h` of the effect's rectangle in device px (for a whole-window effect: `0, 0, width, height`) |
| `u.params` | `vec4<f32>` | four user numbers (the sliders), default `0,0,0,0` from Rust; `u.params.x` is slider 0 |
| `u.color` | `vec4<f32>` | RGBA from `Effect::color(..)`; transparent black (`0,0,0,0`) unless set. The studio's hue slider sets it |

### Helpers and bindings

| Name | Meaning |
|---|---|
| `scene(uv: vec2<f32>) -> vec4<f32>` | the frame drawn so far: a filtered, clamped-at-the-edges sample. `uv` is 0..1 over the window (use `p / u.resolution` to sample at a pixel position) |
| `iChannel0`, `iChannel0_sampler` | the same frame as a raw texture and sampler: `textureSampleLevel(iChannel0, iChannel0_sampler, uv, 0.0)` |

### Shadertoy names (only in `mainImage` mode)

| Shadertoy | Type | Here |
|---|---|---|
| `iResolution` | `vec3<f32>` | window size in device px (`.xy`; `.z` is 1) |
| `iTime` | `f32` | `u.t` |
| `iTimeDelta` | `f32` | `u.dt` |
| `iFrame` | `i32` | `u.frame` as a signed int |
| `iMouse` | `vec4<f32>` | `.xy` pointer; `.zw` pointer while a button is down, else `0` |
| `iChannel0` | texture | the frame drawn so far |

`u.*` is also available in `mainImage` mode. Other Shadertoy inputs (`iChannel1..3`, `iDate`, `iSampleRate`,
buffers, cubemaps) **do not exist**. Terminal-only inputs (Ghostty `iCurrentCursor`, `iPreviousCursor`...) do
not exist; use `iMouse.xy` instead.

### Names you must not declare yourself

`u`, `FxU`, `scene`, `FxOut`, `fx_vs`, `fx_fs`, `iChannel0`, `iChannel0_sampler`, and in Shadertoy mode also
`iResolution`, `iTime`, `iTimeDelta`, `iFrame`, `iMouse`. Anything else is free (`hash`, `rot`, `sdf_box` ...).

### Sliders: `// @param`

The studio and any tool built on it read comment lines at the top of the file:

```wgsl
// @param 0 Strength 0.02 0.3 0.12      index, label, min, max, default
// @param 1 Speed                        min, max and default are optional (then 0..1, 0.5)
```

* `index` is 0..3 and maps to `u.params.x`, `.y`, `.z`, `.w`.
* The label is every word before the first number.
* Declare every number you read from `u.params`. Mention in the first comment line what the sliders do.
* From Rust, `Effect::new("x").params([..])` leaves unset slots at `0`, so use the **default idiom** for
  anything where 0 is not a sensible value:

  ```wgsl
  let strength = select(u.params.x, 0.12, u.params.x == 0.0);   // 0.12 when the slider is 0
  ```

---

## 3. How effects are used (so you pick the right style)

| Where | Rust | Notes for the shader |
|---|---|---|
| a whole window, always on | `fx::set_screen(Some(Effect::new("name")))` | `u.region` = the whole window |
| one element, always on | `element.effect(Effect::new("name"))` | the shader runs for the whole window's pixels but only the pixels **inside the element's box** are replaced; use `u.region` to know the box |
| one element, from each click | `element.effect_on_click(Effect::new("name"))` | a **timed** effect (default 300 ms): animate with `u.t` and `u.progress` |
| one element, each time a value changes (a tab) | `element.effect_on_change(value, Effect::new("name").duration_ms(900.0))` | a **timed** effect |
| from code, whole window, once | `fx::play(Effect::new("name").duration_ms(450.0))` | timed |

Effect builder: `Effect::new(name)`, `.params([f32; 4])` / `.param(i, v)`, `.color(Color)`,
`.duration_ms(ms)` (makes it timed), `.still()` (declares that it uses neither time nor the pointer, so it is
only redrawn on change). Registry: `fx::register(name, wgsl)`, `fx::unregister(name)`, `fx::status(name)`
(`Unknown` / `Ready` / `Failed(message)`).

Important behaviors:

* An element's effect **cannot draw outside its own box**. For effects that move the edges (bounce, glow), the
  app puts the element inside a wrapper with padding and attaches the effect to the wrapper. Your shader should
  work from `u.region`, not assume the box is the window.
* Several effects can run in the same frame, in tree order, and each sees the previous one's output.
* Effects are visual only: no layout change, no hit-testing change.
* Under "Reduce Motion", live and timed effects are skipped (decoration); effects marked still stay on.
* A timed effect does not repeat on its own. If a shader is also meant to be previewed continuously, a loop
  fallback is allowed (see `bounce.wgsl` below).

---

## 4. Rules and traps

**WGSL**

1. Write WGSL, not GLSL. Always spell vector types out: `vec2<f32>(1.0)` (or `vec2f(1.0)`), never a bare
   `vec2(1.0)`. No `float`, no `mix(a,b,bool)`, no `mod`, no `texture2D`, no
   `gl_FragCoord`, no `#define`, no `uniform` declarations of your own.
2. Numbers are never converted implicitly. `1` is an integer and `1.0` a float: `x * 2` fails for `f32 x`,
   write `x * 2.0`. Convert with `f32(i)`, `i32(x)`, `u32(x)`.
3. `let` is immutable, `var` is mutable (`var p = px;`). Constants: `const K = 6.2831;` (module level) or
   `let` inside a function.
4. `select(false_value, true_value, cond)` is the ternary. **The false value comes first.** For vectors the
   condition may be a scalar `bool` (or a `vec` of bool of the same width).
5. `%` is a remainder with the sign of the left side. A GLSL-style `mod(x, y)` is
   `x - y * floor(x / y)`.
6. `&&` and `||` work on scalar `bool` only. For vectors, use `select`, `step`, or multiply masks.
7. `if`/`for`/`while`/`switch` exist; recursion does not; functions cannot be overloaded; no function
   pointers. Loops need a bound you can see (avoid unbounded loops: they can hang the GPU).
8. `textureSample` only works in uniform control flow (not inside an `if` depending on pixel data); use
   `scene(uv)` or `textureSampleLevel(.., 0.0)`, which work anywhere.
9. Swizzles are fine (`.xy`, `.rgb`, `.xxy`, `.bgra`). Matrices are column-major: `mat2x2<f32>(a, b, c, d)` is
   columns `(a,b)` and `(c,d)`.
10. Do not use features outside core WGSL (no `enable f16;`, no subgroups, no storage buffers, no extra
    bindings, no `@group`/`@binding` declarations). One `@param` comment line per slider, nothing else special.

**Coordinates and units**

11. `px`, `u.resolution`, `u.mouse` and `u.region` are **device pixels**; `u.scale` converts logical to device.
    Multiply sizes you think of as "10 px" by `u.scale` (`10.0 * u.scale`) so the effect looks the same on
    high-DPI screens.
12. Origin is the **top left**, y grows downward (both entry styles).
13. `scene(uv)` takes 0..1 over the whole window. To sample at a pixel position `p`, use `scene(p / u.resolution)`.
    The sample is clamped at the edges, so distortion that reaches outside the window smears the border.
14. Inside an element's box: `let q = (px - u.region.xy) / u.region.zw;` gives 0..1 over the box.

**Output**

15. Return `vec4<f32>`; keep the alpha you read from `scene` (`return vec4<f32>(rgb, base.a)`) unless you
    deliberately fade the content. On a transparent (glass) window the alpha matters.
16. The result **replaces** the pixel. To "add" an effect on top, read `scene(uv)` first and blend with
    `mix`.
17. Avoid `NaN`: `normalize(vec2<f32>(0.0))`, `pow(negative, y)`, `0.0 / 0.0` give garbage. Add a tiny offset:
    `normalize(px - u.mouse + vec2<f32>(0.001, 0.0))`.

**Performance**

18. The shader runs once per pixel of the effect's rectangle every frame (a whole 4K window is 8 million
    pixels). Keep loops short (under ~16 iterations), avoid many `scene()` taps (blur: 9-13 taps is plenty),
    avoid heavy functions inside loops.

---

## 5. Recipes

Coordinates

```wgsl
let p  = (px - u.resolution * 0.5) / u.resolution.y;       // centered, aspect correct, y up is negative
let m  = (u.mouse - u.resolution * 0.5) / u.resolution.y;  // the pointer in the same space
let q  = (px - u.region.xy) / u.region.zw;                 // 0..1 inside the effect's box
let d  = distance(px, u.mouse) / u.scale;                  // distance to the pointer, logical px
```

Masks and shapes

```wgsl
let disc   = smoothstep(r, r - 2.0 * u.scale, distance(px, c));          // soft circle, 1 inside
let inside = step(u.region.xy, px) * step(px, u.region.xy + u.region.zw); // vec2 of 0/1, use inside.x * inside.y
let ring   = smoothstep(w, 0.0, abs(distance(px, c) - r));                // ring of half-width w
```

Looks

```wgsl
return scene(uv + dir * amount / u.resolution);                 // bend the UI (amount in px)
return vec4<f32>(mix(c.rgb, u.color.rgb, k), c.a);              // tint towards u.color
let g = dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114));             // luma
```

Time

```wgsl
let k  = 1.0 - u.progress;                          // timed effect: 1 -> 0
let e  = 1.0 - pow(1.0 - u.progress, 3.0);          // ease out
let s  = exp(-5.0 * u.t) * sin(u.t * 24.0);         // damped spring
let t  = u.time - 2.0 * floor(u.time / 2.0);        // loop every 2 s
```

Hash and noise helpers (define them yourself, they are not built in)

```wgsl
fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q = q + dot(q, q + 45.32);
    return fract(q.x * q.y);
}
```

---

## 6. Complete examples (all known to compile)

### Pulse ring on click (timed, uses `u.color`)

```wgsl
// A one-shot ring from the pointer; use the "On click" trigger. The ring takes u.color (the hue slider).
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let r = u.progress * 160.0 * u.scale;
    let d = abs(distance(px, u.mouse) - r);
    let ring = smoothstep(10.0 * u.scale, 0.0, d) * (1.0 - u.progress);
    let base = scene(uv);
    return vec4<f32>(mix(base.rgb, u.color.rgb, ring * u.color.a), base.a);
}
```

### Ripple around the pointer (continuous, bends the UI)

```wgsl
// A ripple around the pointer that bends what is underneath.
// @param 0 Strength 0 1.5 0.6
// @param 1 Wavelength 10 200 60
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.6, u.params.x == 0.0);
    let len = select(u.params.y, 60.0, u.params.y == 0.0);
    let d = distance(px, u.mouse);
    let wave = sin(d / len * 6.2831 - u.time * 5.0) * exp(-d / (len * 4.0));
    let dir = normalize(px - u.mouse + vec2<f32>(0.001, 0.0));
    return scene(uv + dir * wave * strength * 4.0 / u.resolution);
}
```

### Vignette (static: could be `.still()`)

```wgsl
// Darkens the corners.
// @param 0 Strength 0 1 0.35
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let k = select(u.params.x, 0.35, u.params.x == 0.0);
    let c = scene(uv);
    let d = distance(uv, vec2<f32>(0.5, 0.5)) * 1.414;
    let v = 1.0 - k * d * d;
    return vec4<f32>(c.rgb * v, c.a);
}
```

### Jelly bounce on click (works from `u.region`, loops when run continuously)

```wgsl
// Jelly bounce: squash, overshoot, settle. Use "On click", and a Button / Card target (they have padding around them).
// @param 0 Strength 0.02 0.3 0.12
// @param 1 Speed 0.3 3 1
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.12, u.params.x <= 0.0);
    let speed = select(u.params.y, 1.0, u.params.y <= 0.0);
    let c = u.region.xy + u.region.zw * 0.5;
    let hsize = u.region.zw * 0.5;
    // a timed effect plays once; run continuously it repeats every 1.5 s so there is something to see
    let looping = u.progress <= 0.0 && u.t >= 1.5;
    let t = select(u.t, u.time - 1.5 * floor(u.time / 1.5), looping) * speed;
    // a damped spring: starts squashed (sin leads with a negative lobe), overshoots, settles
    let k = exp(-5.0 * t) * sin(t * 24.0 + 3.14159);
    // volume is kept: wider means shorter
    let s = vec2<f32>(1.0 + strength * k, 1.0 - strength * k);
    var p = (px - c) / s;
    // the skin ripples a little more at the edges than in the middle
    let q = (px - c) / hsize;
    let edge = clamp(length(q), 0.0, 1.5);
    let wob = exp(-6.0 * t) * sin(t * 30.0 + q.x * 4.0 + q.y * 3.0) * strength * 0.35;
    p = p + q * hsize * wob * edge;
    let src = c + p;
    let inside = step(vec2<f32>(0.0), src) * step(src, u.resolution);
    let base = scene(px / u.resolution);
    let moved = scene(src / u.resolution);
    return select(base, moved, inside.x * inside.y > 0.5);
}
```

### Chromatic aberration with scanlines (Shadertoy entry)

```wgsl
// Shadertoy style (mainImage, iResolution, iTime, iMouse, iChannel0): color fringes around the pointer.
// @param 0 Amount 0 0.08 0.02
fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>) {
    let uv = fragCoord / iResolution.xy;
    let m = iMouse.xy / iResolution.xy;
    let off = (uv - m) * u.params.x * sin(iTime * 3.0);
    let r = textureSampleLevel(iChannel0, iChannel0_sampler, uv + off, 0.0).r;
    let g = textureSampleLevel(iChannel0, iChannel0_sampler, uv, 0.0).g;
    let b = textureSampleLevel(iChannel0, iChannel0_sampler, uv - off, 0.0).b;
    let scan = 0.96 + 0.04 * sin(fragCoord.y * 1.5);
    *fragColor = vec4<f32>(vec3<f32>(r, g, b) * scan, 1.0);
}
```

### Slot machine reels (timed or looping, works from `u.region`)

See `examples/shaderlab/shaders/slot.wgsl`: the target is cut into reels that spin downward with an eight-tap
motion blur, stop one after another (`// @param` Reels, Spins, Stagger, Blur) and land exactly on the
unmodified UI. It uses `u.progress` for a timed effect and a looping fallback for a continuous one, and wraps
the sample position with `fract()` inside the target's box.

### Pixelate (continuous or still)

```wgsl
// Blocky pixels. Cell is in logical px.
// @param 0 Cell 2 32 8
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let cell = max(u.params.x, 1.0) * u.scale;
    let p = (floor(px / cell) + vec2<f32>(0.5)) * cell;
    return scene(p / u.resolution);
}
```

### Horizontal shake on click (timed)

```wgsl
// A short horizontal shake that dies out. Use "On click".
// @param 0 Distance 1 30 8
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let amount = select(u.params.x, 8.0, u.params.x <= 0.0) * u.scale;
    let k = exp(-6.0 * u.t) * sin(u.t * 40.0);
    return scene((px + vec2<f32>(k * amount, 0.0)) / u.resolution);
}
```

---

## 7. Checklist before answering

1. One file, exactly one entry (`effect` **or** `mainImage`), no `fn mainImage` text in a native shader.
2. Only names from section 2; no redeclared `u`, `scene`, `iChannel0` ...
3. Every float literal has a `.`; every `select` has the false value first; every vector literal has `<f32>`.
4. Pixel sizes multiplied by `u.scale`; positions in device px; y down.
5. A timed (click) effect animates with `u.t` / `u.progress`; a continuous one with `u.time`.
6. Alpha preserved (`base.a`) unless a fade is intended.
7. `// @param` for each slider (index 0..3), and the first comment line says what the effect is and which
   trigger fits (On click / Always) and which target (Button, Card, Canvas, Window).
8. Loops short and bounded; no NaN-prone math.

If a shader fails to compile, the error is shown with **your own line numbers** (for example `wgsl:5:19`),
because the library code comes after yours. Paste the message back to the LLM with the file.

## 8. Trying it

```text
cargo run -p shaderlab -- C:\my\shaders     # a folder of .wgsl files; save in your editor, see it applied
```

Pick the target (Button / TextInput / Card / Canvas / Window), Always or On click, move the sliders. From your
own app: `gui::fx::register("name", include_str!("name.wgsl"));` once at startup, then
`button(..).effect_on_click(Effect::new("name"))`, or `fx::set_screen(Some(Effect::new("name")))`.
See `docs/book/src/concepts/effects.md` for the full Rust side.
