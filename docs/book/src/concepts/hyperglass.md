# HyperGlass (Liquid Glass style set)

HyperGlass is a style set of its own, modeled on Apple's Liquid Glass. While it is on, widgets
stop reading surfaces from the theme: cards, panels, inputs, borders, hover shades and text
levels come from `gui::widgets::hyper`. **The theme only supplies two things: the tint
(`base_100`, and a tone's color for prominent controls) and the text color (`base_content`).**

```rust
use gui::widgets::hyper;

hyper::enable();                       // re-applies the theme; next view() uses the set
// the window itself: regular glass over the desktop, in the theme's tint
div().size(full())
    .glass_with(hyper::window()).name("main")
hyper::disable();
```

**Text color:** on regular glass leave text alone: the theme's text color is right for the glass
the theme tints (light ink on dark glass, dark ink on light glass). Do not add
`text_on_glass` there: it measures the desktop *behind* the glass, but regular glass darkens
or lightens that picture first, so over a bright desktop in dark mode it would pick dark ink
on a dark pane. `text_on_glass` is for clear glass, which does not change the picture much.

## What follows Apple's guidance

Apple publishes no numeric specification and its shader is private, so "parity" here means
the documented behavior (Human Interface Guidelines: *Materials*; *Adopting Liquid Glass*),
implemented on this library's own optical model. Nothing below claims pixel equality.

| Apple says | HyperGlass |
|---|---|
| Two variants: **regular** blurs and adjusts luminosity for legibility; **clear** is highly translucent for small controls over media | `hyper::pane()` (regular) and `hyper::clear()`; `Glass::variant(GlassVariant::Clear)` anywhere |
| Over bright content, clear glass wants a **35 % dimming layer** | `hyper::clear_dimmed()` / `Glass::dim(0.35)` |
| **Prominent** (tinted) glass for the main action | `hyper::prominent(Tone::Primary)`; solid buttons become tinted glass fills |
| Glass is the **functional layer**; the content layer uses **standard materials** (ultra-thin, thin, regular, thick) | glass: window, menus, dialogs, tab bars, toasts. Content: `hyper::material(Material::..)` fills, plain translucent colors that cost nothing extra |
| Foreground **vibrancy**: label, secondary, tertiary, quaternary; fills; separator | `hyper::label(level)` 1.0 / 0.60 / 0.30 / 0.18, `hyper::fill(level)` 0.20 / 0.16 / 0.12 / 0.08, `hyper::separator()` 0.29; muted text is the secondary label, disabled the tertiary |
| Controls are **capsules** with a lit edge; shapes are **concentric** to their container | buttons are capsules with a specular edge (`hyper::specular()`); `hyper::concentric(outer_radius, gap)` |
| Use glass **sparingly**; combine glass shapes for performance | the window is the one big glass; inner widgets are flat translucent fills. Each extra `.glass()` still costs a backdrop copy |

## What a widget looks like in HyperGlass

* **Window and popups:** regular glass whose tint layer has the strength the set gives
  (`HyperSet::tint_regular`, 46 % dark / 62 % light), so the whole window is tinted evenly. The
  tint setting of plain glass is much weaker for dark glass, which left the window nearly
  clear next to tinted side panels.
* **Buttons** (functional layer): each button is a glass *lens*, the same piece as the
  selected segment of a segmented control (`hyper::lens()`), with no outline and no gradient
  in any state (rest, hover, pressed, focused). Solid buttons tint the lens with their tone
  (96 % rest, full on hover, 82 % pressed, so the color reads as a saturated lens rather than a wash), soft tones tint it at 50 %, neutral ones use the
  plain lens; ghost buttons are flat until hovered. Disabled buttons are a flat fill.
* **Cards and panels:** frosted glass with a thin rim and a soft shadow (`hyper::card()`,
  `radius_box` 24 px), like the section panels of the reference design. Apple's guidance says
  the content layer should use plain materials, so this is a deliberate choice: set
  `HyperSet::glass_cards = false` for cheap translucent fills (each glass card costs a
  backdrop copy).
* **Fields, selectors:** rounder (`radius_field`, `radius_selector`), sunken translucent wells.
* **Checkbox, radio, toggle, slider rails:** unchecked boxes are white glass with a specular
  edge, off rails a translucent gray (`hyper::track_off`).
* **Knobs:** the toggle thumb and slider thumb are flat white pills about 1.6 : 1 with a soft
  shadow and no outline or gradient. A toggle is green when on (the default `Primary` tone
  becomes `Success`), a translucent gray when off; slider rails are thin, tone on the left and
  translucent gray on the right.
* **Press feedback:** a pressed button shrinks to 96 % and takes its pressed lens tint
  (`.active(|s| s.scale(0.96))` with a 120 ms transition); the knob of a toggle, slider or range
  slider turns to clear glass while it is held (`.group_active(..)`); the slider and range-slider knobs also grow while held (`.scale(..)`).
* **Scroll edge:** `.scroll_edge(color, px)` on a scroll container fades the edge content is
  scrolled under into `color`, like the soft edge under Liquid Glass bars.
* **Range slider handles** are the same white pills. Text areas and open accordions use smaller
  corners (12 px / 14 px) than single-line fields.
* **Menus and dialogs:** smaller corners (menus 16 px, dialogs 20 px) and no outline; the
  glass edge alone separates them from the content.
* **Text:** the theme's text color; muted is the secondary label (60 %), disabled the tertiary
  (30 %).

## Screenshots (F12)

A window that is glass over the desktop is hidden from screen captures on purpose (otherwise
the glass would see itself), so Snipping Tool and PrintScreen show nothing. Press **F12** in
any app and the renderer saves its own frame as `gui-screenshot-<n>.png` in the working
directory (printed to stderr). Also available as `gui::core::request_screenshot(path)`. The
file is opaque; areas the window leaves transparent come out black.

## The reference page

The gallery's **Liquid Glass** page rebuilds the groups of the reference design (Buttons,
Selection & Input, Navigation, Feedback) from the library's own widgets. Switch on HyperGlass
on the Window page first. New widgets for it: [stepper, tab bar, toolbar, banner, tooltip](../widgets/liquid.md).
Not built yet: search field with a clear button, circular progress, date picker, color well,
half/full sheets, action sheet.

## Tuning

`HyperSet` holds every number (optics of both variants, material opacities, vibrancy levels,
separator, specular edge, prominent opacity). `hyper::enable_with(HyperSet { .. })` swaps it
in. In the gallery, Window page, the Backdrop row's **HyperGlass** switches it on; the Glass
page shows Regular, Clear, Clear + dim and Prominent over the same picture.

## Not done yet

* Knobs (slider, toggle) turning into glass while pressed.
* Press response on controls (scale, shimmer).
* Glass shapes morphing into each other (`GlassEffectContainer`).
* Scroll edge effect under bars and background extension under sidebars.
* Reduce Transparency / Increase Contrast / Reduce Motion variants from the Windows settings.

These are in `TODO.md`.

## Themed text on every widget

Menu and select items, the select's current value, text-field text and placeholder, and range-slider pip labels now use `text_color_themed`, so on `text_on_glass` surfaces they follow the glass text color automatically. An explicit `.text_color(..)` on any of them still wins.

## Select rows

Under HyperGlass the rows of a `select` dropdown are capsules like menu items: hover uses the vibrancy `fill(1)` and the selected row keeps the accent tint.

## Button look

HyperGlass buttons are tinted lens glass. Tinted buttons (anything but Neutral) also glow in their own color (stronger on hover, smaller while pressed), and every non-ghost button has a soft white highlight along its top edge that fades out by the middle. Ghost buttons stay flat until hovered.

## Light themes

Glass shadows go through `hyper::soft(opacity)`, which is 40 % as strong in a light theme (a dark shadow on a bright background looks dirty). Neutral buttons are mostly clear in light themes instead of a white slab. Toggles use the theme's `Primary` color, like every other control.

## Button consistency

Every non-ghost HyperGlass button is built the same way: translucent lens glass tinted with its tone color, a white highlight along the top edge and a faint even glow in the tint color. Neutral buttons follow the same recipe with the theme's text color as the tint (dark ink on light themes, light ink on dark ones), so they read as the same family as the colored ones rather than as white slabs. Ghost buttons stay flat until hovered. Soft tinted buttons use the theme's text color so the label stays readable.
