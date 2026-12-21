# Shader effects

`gui::fx` runs a WGSL function over what has been drawn, Shadertoy style: a ripple under the pointer, a vignette,
a color grade, a CRT look. It is a plug-in: nothing else in the library depends on it, it costs nothing while no
effect is on, and removing it means deleting `gui-core/src/fx.rs`, `gui-render/src/fx.rs`, `DrawCmd::Effect` and
`Element::effect`.

```rust
fn main() {
    gui::fx::register("ripple", gui::fx::examples::RIPPLE);   // once, at startup
    gui::run(...)
}

// the whole window, on top of everything (overlays included)
gui::fx::set_screen(Some(Effect::new("ripple")));

// only inside one element, over its own content (not over what is painted after it)
div().w(80.0).h(40.0).child(card).effect("ripple")
```

## Writing a shader

You write one function. The library adds the bindings, the vertex stage and `main`, and puts your code *first*,
so line numbers in compiler messages are your own.

```wgsl
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let d = distance(px, u.mouse);
    let wave = sin(d * 0.08 - u.time * 5.0) * exp(-d * 0.01);
    let dir = normalize(px - u.mouse + vec2<f32>(0.001, 0.0));
    return scene(uv + dir * wave * 0.004);        // the UI, bent
}
```

| Name | Meaning |
|---|---|
| `uv`, `px` | position over the window, 0..1 and in device pixels |
| `scene(uv)` | the frame as drawn so far (a filtering sample; clamps at the edges) |
| `u.resolution` | window size, device px |
| `u.mouse`, `u.pressed` | pointer in device px (far off-screen when it is outside), 1.0 while a button is down |
| `u.time` | seconds since the renderer started |
| `u.t` | seconds since *this* effect started: for a timed effect it begins at 0, otherwise it equals `u.time` |
| `u.progress` | 0..1 over a timed effect's duration (0 for an effect without one) |
| `u.dt`, `u.frame` | seconds since the previous frame, and a frame counter |
| `u.color` | the RGBA from `Effect::color(..)` (transparent by default) |
| `u.scale` | device px per logical px (DPI) |
| `u.region` | `x, y, w, h` of the effect's rectangle in device px |
| `u.params` | four numbers from `Effect::new(..).params([..])` or `.param(i, v)` |

The result replaces the pixels inside the effect's rectangle. Keep alpha as you found it on a transparent window.
`gui::fx::examples::{RIPPLE, VIGNETTE, PULSE, BOUNCE}` (and, in `examples/shaderlab/shaders`, `slot.wgsl`: a slot-machine reel spin) are complete shaders to start from.

## Short, one-shot effects

An effect with a duration plays once and then goes away, so the shader can animate with `u.t` and `u.progress`.

```rust
// plays 300 ms from the moment the button is released over it
button("Save").effect_on_click(Effect::new("pulse").color(Color::hex(0x4D99FF)))

// plays once, 600 ms after the element first appears
div().effect(Effect::new("flash").duration_ms(600.0))

// from code, over the whole window: a hit, an error, a level-up
gui::fx::play(Effect::new("glitch").duration_ms(450.0));
// from another thread (a key remapper, a worker), name the window:
gui::fx::play_on("main-frame", Effect::new("glitch"));
```

### Play when a value changes (tabs, pages, a status)

```rust
// the page area spins like a slot machine each time the tab changes
div().flex_1().child(self.page(self.tab))
    .effect_on_change(self.tab, Effect::new("slot").duration_ms(900.0))
```

`effect_on_change(value, effect)` plays the effect each time `value` (anything `Hash`: an index, an enum, a
string, a tuple) differs from the last view. Nothing plays when the element first appears, so the initial tab
does not spin. The element keeps its identity, so scroll position, focus and hover inside it survive (unlike
giving the container a new `.id(..)`). It plays for `duration_ms` (300 ms when there is none).

`effect_on_click` defaults to 300 ms; `fx::play` too.

**Effects are per window.** `fx::play` and `fx::set_screen` act on the window of the calling thread and
never on another one. From a thread that has no window use `fx::play_on(name, ..)` /
`fx::set_screen_on(name, ..)`, where `name` is the window's `WindowOptions::name` (its title by default).
A `play_on` for a window that does not exist yet waits until it does.

`effect_on_click` and friends are unaffected: they belong to an element. Timed effects are skipped under Reduce Motion
([Accessibility](accessibility.md)) because they are pure decoration. Clicks on disabled elements do not start them.

### Bounce (jelly) on click

`examples::BOUNCE` squashes and springs back like a water balloon. An element effect cannot draw outside its
own box, so put the button in a wrapper with padding and attach the effect to the wrapper:

```rust
gui::fx::register("bounce", gui::fx::examples::BOUNCE);
div().p(3.0).child(button("Save", Msg::Save))
    .effect_on_click(Effect::new("bounce").duration_ms(800.0))   // params: [strength 0.12, speed 1.0]
```

It works by sampling the frame at a squashed position (`scene(center + (px - center) / s)`) with `s` from a damped
spring; copy it and change the spring for another feel.

> **Writing shaders with an LLM:** `SHADER.md` at the repository root is a self-contained brief (every name a
> shader may use, the WGSL traps, complete examples, a prompt to paste). Hand it to the model with a description
> of the effect you want.

## Shadertoy shaders

A source that defines `fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>)` is run in
Shadertoy mode, so a shader written for a Ghostty-style terminal usually works as is:

| Shadertoy | Here |
|---|---|
| `iResolution` (`.xy`) | window size, device px |
| `iTime` | `u.t` (time since the effect started) |
| `iTimeDelta`, `iFrame` (`i32`) | `u.dt`, `u.frame` |
| `iMouse` | `.xy` is the pointer, `.zw` is the pointer while a button is down (else 0) |
| `iChannel0`, `iChannel0_sampler` | the frame drawn so far; use `textureSampleLevel` |

`fragCoord` has its origin at the top left. Terminal-only inputs have no equivalent: replace
`params.current_cursor` with `iMouse.xy` (note: the pointer is far off-screen when it is outside the window).

```rust
gui::fx::register("glitchy", include_str!("glitchy.wgsl"));
button("Boom").effect_on_click(Effect::new("glitchy"))
```

## Errors, hot reload, removal

* `register` never fails: the source is compiled the first time it is drawn. A shader that does not compile is
  reported on stderr once and skipped; `gui::fx::status("name")` returns `Ready` or `Failed(message)`.
* Registering the same name again replaces the source and recompiles it: edit, call `register` again, see the result.
* `unregister(name)` or `set_screen(None)` unplugs an effect; elements that still ask for a missing name draw
  nothing extra.

## Cost and behavior

* Each running effect copies the frame once and draws one fullscreen-clipped pass: cheap at 1080p, noticeable at 4K
  with several. At most 16 run per frame. Several effects run in tree order and see each other's output.
* A **live** effect (the default) asks for a frame every tick so `u.time` and `u.mouse` move, and it is switched
  off under Reduce Motion ([Accessibility](accessibility.md)). Mark an effect that does not use time or the pointer
  `.still()`: it is drawn once per change and stays on under Reduce Motion.
* Effects are visual only: they never change layout, hit testing or which element receives a click.
* An effect needs the same GPU capability glass uses (reading the frame). Where that is missing, effects are skipped.

## Shader studio

`examples/shaderlab` is a workbench for effects. It has no editor: write the `.wgsl` in your own editor (Helix, ...)
and the studio shows the result on real widgets.

```text
cargo run -p shaderlab                 # the shipped examples/shaderlab/shaders
cargo run -p shaderlab -- C:\my\shaders # any folder
```

* **Folder and file.** Every `*.wgsl` in the folder is in the drop-down; type another path and press Load.
* **Live Preview** (a checkbox). Checked: the selected file is watched and re-applied each time it is saved, and
  new files show up in the list by themselves. Unchecked: nothing changes until you press Apply (the button says when
  the file changed on disk). A shader that does not compile is **taken off every target** (the chip says
  "compile error" and the message is shown, starting with `line N:` when the compiler named a line); nothing retries it until you save the file again or press Apply.
* **Target:** the effect runs on every Button, every TextInput, every Card, the whole Canvas (the preview panel),
  or the whole Window. Each widget in the preview has padding around it, so shaders that move the edges (a bounce)
  have room.
* **Runs:** Always (continuous), or On click: plays once per click on the target for the Duration. For the Window
  target press Play.
* **Sliders** drive `u.params`, plus a hue slider for `u.color`. Switching files remembers each file's slider values until the studio closes. A shader names its own sliders with comments:

  ```wgsl
  // @param 0 Strength 0.02 0.3 0.12     index, label, min, max, default
  // @param 1 Speed 0.3 3 1
  ```

  A slot without a declaration is shown as `u.params.x` (y, z, w) over 0..1, and marked as maybe unused.
* A compile error is shown under the buttons (when the effect is on click it compiles at the first click).
* The bottom panel has three tabs, with a search box that filters all of them: **API Documentation** (every
  uniform, helper, Shadertoy name and Rust call), **WGSL Reference** (types, math, textures) and **Examples**
  (one-line recipes for coordinates, masks and timing).
* The window is a HyperGlass one: frosted panels over a gradient, a custom titlebar with a status pill
  (compiled / compile error / file changed) and a Dark / Light button.

## One effect per element

An element has a single effect slot. `.effect(..)`, `.effect_on_click(..)` and `.effect_on_change(..)`
replace each other: the last one called wins, with its own trigger. Writing
`.effect_on_change(tab, blerp).effect(slot)` therefore plays `slot` only (and, before this was fixed,
played it on every change). To run two effects, nest them:

```rust
div().effect(Effect::new("slot").duration_ms(1000.0))            // outer: plays when it appears
    .child(div().w(full()).h(full()).effect_on_change(tab, Effect::new("blerp")))   // inner: on change
```

An effect covers what is drawn inside its element, so the inner one runs first on the content and
the outer one then runs over the result.
