# Widget API migration (out70)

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
