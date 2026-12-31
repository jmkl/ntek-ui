# Migrating to the builder API

| Before | Now |
|---|---|
| `button_kind(ButtonKind::Secondary, l, m, dis)` | `button(l, m).tone(Tone::Neutral).soft().disabled(dis)` |
| `ButtonKind::Danger` / `Tonal(c)` | `.tone(Tone::Error)` / `.tone(Tone::..)`; `.ghost()`, `.soft()`, `.variant(..)` |
| `icon_button(kind, icon, m, dis)` | `icon_button(icon, m)` (+ `.ghost()` ...) |
| `icon_label_button(..)` | `button(label, m).icon(icon)` |
| `badge(l, color)` / `progress(f, color)` | `badge(l).tone(..)` / `progress(f).tone(..)` |
| `avatar(s, size, color)` | `avatar(s).diameter(units).tone(..)` |
| `select(opts, sel, open, w, toggle, pick)` | `select(opts).selected(i).open(b).width(w).on_toggle(m).on_pick(f)` |
| `dialog(title, body, actions, close)` | `dialog(title, body, close).action(btn)...into_overlay()` |
| `titlebar(title, cx, extra)` | `titlebar(title, cx.maximized).extra(el)` |
| `table(h, rows, weights)` | `table(h).rows(rows).weights(w)` |
| `menu(width, items)` | `menu(items).width(w)` |
| `separator_v()` | `separator().vertical()` |
| `webview_named(n, url)` | `webview(url).web_name(n)` |
| `Size::Lg.of(\|\| ..)`, `w::lg(\|\| ..)` | `.sized(Size::Lg)` on any element (cascades) or `.density(1)` |
| `text_input(..).size(s)` / `.build()` | `.sized(s)` / nothing |
| function returns `Element<M>` from a widget | `.into()` at the boundary |

Setting rules: font, text size/color, density and `disabled` set on an ancestor apply to all
descendants; the nearest setting wins; settings on the widget itself win over everything.
Widget defaults come from the theme (`theme::spec(cx)`, `body_size(cx)`, `small_size(cx)`).
Your own widget: `impl Widget<Msg> for MyThing { fn view(self, cx: &WidgetCx) -> Element<Msg> }`
and `MyThing{..}.build()`.

# Breaking changes since the builder API

| Before | Now |
|---|---|
| `slider(v, \|v\| Msg)` / `range_slider(&r, \|r\| Msg)` | `slider(v, \|v, commit\| Msg)` / `range_slider(&r, \|r, commit\| Msg)`: `commit` is `true` once, when the drag ends (and for a click on a pip arrow or a key press); stream values with `false` |
| `Pips::StopLabels`, tick lines, one mark per step | removed. Pips are small clickable **arrows**: `Pips::Ends / Steps / Labeled / Stops`. A click on an arrow moves the nearest handle there |
| `.stops([..])`: a drag snaps to the stops | a drag is free (step resolution only); **hold Shift** to be pulled onto a stop within 10 px |
| `ViewCx` is `Copy` | `ViewCx` is `Clone` (it carries `focused`); read it with `cx.has_focus("name")` |
| the app `Keymap` and the page's `.hotkey(..)`s fire while a dialog is open | a modal overlay shuts them out. A keymap bind that must still fire: `.bind(..).global()`. Element hotkeys: top-most layer, then the focused element, then the rest |
| `flex_1()` kept CSS's `min-height: auto` (a long list pushed its parent past the window) | `flex_1()` also sets `min_w` / `min_h` to 0 (your own `min_*` still wins) |
| `PointerEvent::mods` fixed at the press during a drag | live: pressing or releasing Shift/Ctrl/Alt mid-drag re-runs `on_pointer_drag` at once |
| `text(..)` could only wrap or `nowrap()` | `truncate()`, `line_clamp(n)` (with "…") |
| hand-written `if cond { d = d.bg(..) }` | `.style(\|s\| ..)`, `.when(cond, \|e\| ..)` |
| `.hover(|s| s.w(..))`, `.active(|s| s.p(..))`, `line_clamp` / `text_size` / `gap` ... inside a state layer | Compile error now: state layers (`hover`, `active`, `focus`, `focus_inside`, `group_*`, `when_disabled`, `hover_of` ...) take a paint-only `StateStyle`. These fields never took effect there (layout is not redone on hover). Keep the state in your model and use `.when(cond, |e| ..)` |
| `.w_px(n)`, `.h_px(n)` | `.w(px(n))`, `.h(px(n))`. `w`, `h`, `min_*`, `max_*`, `basis` and `size` take a `Dim`: a bare number is still scale units (`.w(4.0)` = 16 px), `px(n)`, `frac(f)`, `full()`, `auto()` name the other units |
| `.w_frac(f)`, `.w_full()`, `.w_auto()`, `.size_full()` (and the `h_*` ones) | `.w(frac(f))`, `.w(full())`, `.w(auto())`, `.size(full())` |
| `.grow()`, `.flex_grow(f)` | `.grow(1.0)`, `.grow(f)` (`flex_1()` stays) |
| `.shrink()`, `.no_shrink()` | `.shrink(true)`, `.shrink(false)` |
| `.on_click_mods(\|m\| ..)`, `.on_click_opt(\|\| ..)` | `.on_click_with(\|\| ..)`: the closure may return the message or an `Option` of it; read modifiers with `gui::modifiers()` |
| `.icon_color(c)`, `.image_tint(c)` | `.tint(c)` (icon or image) |
| `.focus_name(n)` | `.name(n)` |
| `.bind_typing(k, a)`, `.bind_repeat(k, a)`, `.bind_typing_repeat(k, a)` | `.bind(k, a).typing()`, `.bind(k, a).repeat()`, `.bind(k, a).typing().repeat()` (like `.global()`, they apply to the bind just added) |
| a plain `bind_typing("enter", ..)` while a text field has focus | never fires there: Enter belongs to the field (see events). Use `.on_submit(..)`, or `ctrl+enter` |
| `virtual_list_heights(n, height_of, build)` | `virtual_list(n, 28.0, build).row_heights(height_of)` |
| `.animate_layout(ms)` | `.children_transition(ms)` |
| `.web_*` on a plain `Element` (init script, origins, dev tools, ...) | only on `webview(..)`, where they always were meant to be used; the `Element` copies are gone |
| `gui::bring_to_front()`, `gui::cursor_position()`, `gui::cursor_in_window()` (the window created last) | `gui::main_window().bring_to_front()` etc. (the window opened **first**), or `gui::window_named(name)` |
| `fx::play(e)` / `fx::set_screen(e)` reaching whichever window drew first | per window: the calling thread's window; `fx::play_on(name, e)` from any thread |
| `.web_interactive(bool)`, `.web_no_input()`, `WebOptions::no_input` | removed: it could not be made to block input reliably in WebView2. To keep a page from being clicked, put a transparent element over the view that handles the pointer, or leave the page unfocused |
| `Event::ValueActivated` (value bar double-click: "open a text box") | removed: the canvas types numbers itself (click or double-click a number widget). Drop the match arm |
| `Canvas::commit_edit()` returned nothing | returns `Option<Event>`: a typed number's `Event::Value` / `Event::Number` |
| `Evaluator::sync_previews(&self, ..)` | `&mut self` (it caches thumbnails) and it shows a 256 px **thumbnail**, not the full picture; the evaluator's outputs are still full size. Inside a group use `sync_previews_at(&path, ..)` |
| output and input of a node shared rows (input `i` beside output `i`) | outputs first, then the inputs below; `view::rows` is `outputs + inputs`, use `view::socket_row` / `port_pos` |
| `Socket`, `Node`, `NodeDef` built with struct literals | new fields: `Socket::{int, virt}`, `Node::role`, `NodeDef::{manual, thumbnail}`; use the builders (`Socket::int()`, `NodeSpec`, `NodeDef::manual()`) |
| `Evaluator::apply(&e)` while inside a group | `apply_at(&canvas.path(), &e)`; `run` takes the whole graph (`canvas.with_root(..)`) |
| `match` on `WebEvent` without a catch-all arm | add `WebEvent::Key { .. }` (shortcuts pressed while a page has the keyboard; the keymap already ran, so most apps just ignore it) |
