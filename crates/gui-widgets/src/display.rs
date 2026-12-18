//! Display widgets: spinner, progress, badge, avatar, separator, panel, card, table, web view.

use gui_core::{Color, NativeContent};
use gui_style::{Animation, SCALE, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, icon, text};

use crate::built::{Built, WidgetExt};
use crate::text::subheading;
use crate::theme as t;
use crate::tone::Tone;

// ---------------------------------------------------------------------- web view

/// An embedded web page (WebView2). Needs the `webview` feature of `gui`; without it the
/// placeholder just stays an empty box. Size it like any element (`.h(96.0)`, `.flex_1()`).
///
/// It is a native child window: it draws above everything we render (dropdowns and tooltips
/// that overlap it are hidden behind it; a modal dialog hides it while open), takes its own
/// mouse and keyboard input, and has square corners. Changing `url` between views navigates.
/// Give it a controller name with `.web_name(..)` to drive it from code (`gui::web(name)`)
/// and receive its events (`App::web_event`); names must be unique among the views on screen.
pub struct WebView {
    pub(crate) url: String,
    pub(crate) name: Option<String>,
    pub(crate) options: gui_core::WebOptions,
}

impl<M: 'static> Widget<M> for WebView {
    fn view(self, _: &WidgetCx) -> Element<M> {
        div().bg(t::surface_deep()).native_view(NativeContent::Web {
            url: self.url,
            name: self.name,
            options: self.options,
        })
    }
}

/// A web page at `url`.
#[track_caller]
pub fn webview<M: 'static>(url: impl Into<String>) -> Built<WebView, M> {
    WebView {
        url: url.into(),
        name: None,
        options: Default::default(),
    }
    .build()
}

impl<M: 'static> Built<WebView, M> {
    /// The name `gui::web(name)` and `App::web_event` use for this view.
    pub fn web_name(mut self, name: impl Into<String>) -> Self {
        self.widget.name = Some(name.into());
        self
    }

    /// Run `js` in every page of this view before the page's own scripts, after the
    /// `window.ipc` bridge exists. It runs inside a function of its own (a top-level `return`
    /// is fine) and a `try`; a script that fails doesn't stop the others. Repeatable. Fixed
    /// when the view is created.
    pub fn web_init_script(mut self, js: impl Into<String>) -> Self {
        self.widget.options.scripts.push(js.into());
        self
    }

    /// Only pages (and frames) from these origins get `window.ipc` (`"https://app.example"`;
    /// a `data:` URL is `"null"`). Without any, every top-level page gets it and iframes never
    /// do. Repeatable. Fixed when the view is created.
    pub fn web_allow_origin(mut self, origin: impl Into<String>) -> Self {
        self.widget.options.allowed_origins.push(origin.into());
        self
    }

    /// Cancel navigations to origins other than the view's own URL and these (repeatable;
    /// `WebEvent::Blocked` reports them).
    pub fn web_allow_navigation(mut self, origin: impl Into<String>) -> Self {
        self.widget.options.allowed_navigation.push(origin.into());
        self
    }

    /// Keep this view's persistent browser data (cache, cookies, login sessions) in `dir`
    /// instead of WebView2's default folder for the app. Views given the same folder share
    /// cookies and storage. Fixed when the view is created.
    pub fn web_user_data_dir(mut self, dir: impl AsRef<std::path::Path>) -> Self {
        self.widget.options.user_data_dir = Some(dir.as_ref().to_path_buf());
        self
    }

    /// Hide the browser's right-click menu. Fixed at creation.
    pub fn web_no_context_menu(mut self) -> Self {
        self.widget.options.no_context_menu = true;
        self
    }

    /// Force the browser's developer tools on or off (default: on in debug builds only).
    pub fn web_dev_tools(mut self, on: bool) -> Self {
        self.widget.options.dev_tools = Some(on);
        self
    }

    /// The page takes no input: no clicks, wheel or keys, and it can never take the keyboard
    /// focus from the app. For pages that are only shown (a preview, a background). Clicks are
    /// not passed on to what is behind it. Fixed when the view is created.
    pub fn web_no_input(self) -> Self {
        self.web_interactive(false)
    }

    /// Turn the page's input on or off, **also while it runs**: build the view with the value
    /// your state says (`.web_interactive(self.page_active)`) and it follows each rebuild. The
    /// other web options are fixed at creation.
    pub fn web_interactive(mut self, on: bool) -> Self {
        self.widget.options.no_input = !on;
        self
    }

    /// Set every web view option at once (see `WebOptions` for the locked-down defaults).
    pub fn web_options(mut self, o: gui_core::WebOptions) -> Self {
        self.widget.options = o;
        self
    }
}

#[cfg(test)]
mod web_tests {
    use super::*;

    #[test]
    fn web_settings_reach_the_view() {
        let b = webview::<()>("https://example.com")
            .web_init_script("a()")
            .web_allow_origin("https://example.com")
            .web_dev_tools(true)
            .web_user_data_dir("some/dir")
            .web_no_context_menu();
        let o = &b.widget.options;
        assert_eq!(o.scripts, ["a()"]);
        assert_eq!(o.allowed_origins, ["https://example.com"]);
        assert_eq!(o.dev_tools, Some(true));
        assert_eq!(
            o.user_data_dir.as_deref(),
            Some(std::path::Path::new("some/dir"))
        );
        assert!(o.no_context_menu);
        // ... and the element the widget makes carries them
        let cx = gui_ui::WidgetCx::root();
        let el: gui_ui::Element<()> = b.widget.view(&cx);
        match el.native_content() {
            Some(NativeContent::Web { options, .. }) => assert_eq!(options.scripts.len(), 1),
            _ => panic!("a web view"),
        }
    }
}

// ----------------------------------------------------------------------- spinner

const SPINNER_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.5" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-6.2-8.55"/></svg>"#;

/// A rotating arc (24px; `.size(..)` resizes, `.text_color(..)` recolors).
pub struct Spinner {
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Spinner {
    fn view(self, _: &WidgetCx) -> Element<M> {
        icon(gui_core::icon_svg(SPINNER_SVG))
            .text_color(self.tone.color())
            .animate(Animation::spin(900.0))
    }
}

/// A spinning arc in the primary color.
#[track_caller]
pub fn spinner<M: 'static>() -> Built<Spinner, M> {
    Spinner {
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Spinner, M> {
    /// The color role (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

// ---------------------------------------------------------------------- progress

/// A progress bar for `fraction` in 0..=1. Display only; use `slider` for input.
pub struct Progress {
    pub(crate) fraction: f32,
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Progress {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let f = crate::controls::finite(self.fraction, 0.0).clamp(0.0, 1.0);
        div()
            .w_full()
            .h(t::spec(cx).rail * 4.0 / 3.0)
            .rounded_full()
            .bg(t::surface_hi())
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w_frac(f)
                    .rounded_full()
                    .bg(self.tone.color())
                    .layout_transition(280.0),
            )
    }
}

/// A progress bar.
#[track_caller]
pub fn progress<M: 'static>(fraction: f32) -> Built<Progress, M> {
    Progress {
        fraction,
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Progress, M> {
    /// The color of the filled part (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

// ------------------------------------------------------------------------- badge

/// A small pill of text.
pub struct Badge {
    pub(crate) label: String,
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Badge {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let c = self.tone.color();
        div()
            .h(sp.box_u)
            .px(sp.pad_x / 2.0)
            .items_center()
            .rounded_full()
            .bg(c.with_alpha(0.18))
            .child(
                text(self.label)
                    .nowrap()
                    .text_size(t::small_size(cx))
                    .text_color(c),
            )
    }
}

/// A pill with `label`, in the primary tone.
#[track_caller]
pub fn badge<M: 'static>(label: impl Into<String>) -> Built<Badge, M> {
    Badge {
        label: label.into(),
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Badge, M> {
    /// The color role (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }
}

// ------------------------------------------------------------------------ avatar

/// A round badge with initials.
pub struct Avatar {
    pub(crate) initials: String,
    pub(crate) size: f32,
    pub(crate) tone: Tone,
}

impl<M: 'static> Widget<M> for Avatar {
    fn view(self, _: &WidgetCx) -> Element<M> {
        div()
            .size(self.size)
            .rounded_full()
            .bg(self.tone.color())
            .items_center()
            .justify_center()
            .child(
                text(self.initials)
                    .nowrap()
                    .text_size(self.size * SCALE * 0.4)
                    .text_color(self.tone.content()),
            )
    }
}

/// An avatar with `initials`; `.diameter(units)` sizes it (default 8 = 32 px).
#[track_caller]
pub fn avatar<M: 'static>(initials: impl Into<String>) -> Built<Avatar, M> {
    Avatar {
        initials: initials.into(),
        size: 8.0,
        tone: Tone::Primary,
    }
    .build()
}

impl<M: 'static> Built<Avatar, M> {
    /// The color role (default `Primary`).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.widget.tone = tone;
        self
    }

    /// Diameter in scale units (`8.0` = 32 px).
    pub fn diameter(mut self, units: f32) -> Self {
        self.widget.size = units;
        self
    }
}

// --------------------------------------------------------------------- separator

/// A 1 px rule: horizontal by default, `.vertical()` for a column divider.
pub struct Separator {
    pub(crate) vertical: bool,
}

impl<M: 'static> Widget<M> for Separator {
    fn view(self, _: &WidgetCx) -> Element<M> {
        if self.vertical {
            div().h_full().w_px(1.0).bg(t::border())
        } else {
            div().w_full().h_px(1.0).bg(t::border())
        }
    }
}

/// A horizontal rule.
#[track_caller]
pub fn separator<M: 'static>() -> Built<Separator, M> {
    Separator { vertical: false }.build()
}

impl<M: 'static> Built<Separator, M> {
    /// A vertical rule, as tall as its parent.
    pub fn vertical(mut self) -> Self {
        self.widget.vertical = true;
        self
    }
}

// ------------------------------------------------------------------- panel, card

/// HyperGlass: the surface is frosted glass instead of a fill with a border.
fn glassy<M: 'static>(el: Element<M>) -> Element<M> {
    el.bg(Color::TRANSPARENT)
        .border(0.0)
        .glass_with(crate::hyper::card())
}

/// An empty bordered surface to put things in: `panel().child(..)`.
pub struct Panel;

impl<M: 'static> Widget<M> for Panel {
    fn view(self, _: &WidgetCx) -> Element<M> {
        let panel = div()
            .flex_col()
            .gap(3.0)
            .p(4.0)
            .rounded(t::radius_box())
            .bg(t::surface())
            .border(1.0)
            .border_color(t::border());
        if crate::hyper::active() && crate::hyper::set().glass_cards {
            return glassy(panel);
        }
        panel
    }
}

/// A bordered surface; what you add with `.child(..)` goes inside.
#[track_caller]
pub fn panel<M: 'static>() -> Built<Panel, M> {
    Panel.build()
}

/// A panel with a title above its body.
pub struct Card<M> {
    pub(crate) title: String,
    pub(crate) body: Element<M>,
}

impl<M: 'static> Widget<M> for Card<M> {
    fn view(self, _: &WidgetCx) -> Element<M> {
        let card = div()
            .flex_col()
            .gap(3.0)
            .p(4.0)
            .rounded(t::radius_box())
            .bg(t::surface())
            .border(1.0)
            .border_color(t::border())
            .child(subheading(self.title))
            .child(self.body);
        if crate::hyper::active() && crate::hyper::set().glass_cards {
            return glassy(card);
        }
        card
    }
}

/// A titled panel around `body`.
#[track_caller]
pub fn card<M: 'static>(
    title: impl Into<String>,
    body: impl Into<Element<M>>,
) -> Built<Card<M>, M> {
    Card {
        title: title.into(),
        body: body.into(),
    }
    .build()
}

// ------------------------------------------------------------------------- table

/// A static table. `weights` give relative column widths (default: equal).
pub struct Table {
    pub(crate) headers: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
    pub(crate) weights: Vec<f32>,
}

impl<M: 'static> Widget<M> for Table {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let cols = self.headers.len().max(1);
        let weights: Vec<f32> = (0..cols)
            .map(|i| self.weights.get(i).copied().unwrap_or(1.0).max(0.0))
            .collect();
        let total: f32 = weights.iter().sum::<f32>().max(f32::EPSILON);
        let size = t::body_size(cx);
        let cell = |s: &str, i: usize, color: Color| -> Element<M> {
            div()
                .w_frac(weights[i] / total)
                .px(3.0)
                .child(text(s.to_string()).text_size(size).text_color(color))
        };
        let head = div()
            .flex_row()
            .items_center()
            .h(8.0)
            .bg(t::surface_hi())
            .children(
                self.headers
                    .iter()
                    .enumerate()
                    .map(|(i, h)| cell(h, i, t::muted()).id(i)),
            );
        div()
            .flex_col()
            // columns are fractions of this width, so the table claims its parent's width
            .w_full()
            .rounded(t::radius_box())
            .overflow_hidden()
            .border(1.0)
            .border_color(t::border())
            .child(head)
            .children(self.rows.iter().enumerate().map(|(r, row)| {
                div()
                    .id(r)
                    .flex_row()
                    .items_center()
                    .h(8.0)
                    .bg(if r % 2 == 0 {
                        t::surface()
                    } else {
                        t::surface_lo()
                    })
                    .hover(|s| s.bg(t::surface_hi()))
                    .transition(100.0)
                    .children(
                        row.iter()
                            .enumerate()
                            .take(cols)
                            .map(|(i, c)| cell(c, i, t::text()).id(i)),
                    )
            }))
    }
}

/// A table with these column `headers`; add rows with `.rows(..)`.
#[track_caller]
pub fn table<M: 'static>(headers: impl IntoIterator<Item = impl Into<String>>) -> Built<Table, M> {
    Table {
        headers: headers.into_iter().map(Into::into).collect(),
        rows: Vec::new(),
        weights: Vec::new(),
    }
    .build()
}

impl<M: 'static> Built<Table, M> {
    /// The body rows (each a list of cell texts).
    pub fn rows(
        mut self,
        rows: impl IntoIterator<Item = impl IntoIterator<Item = impl Into<String>>>,
    ) -> Self {
        self.widget.rows = rows
            .into_iter()
            .map(|r| r.into_iter().map(Into::into).collect())
            .collect();
        self
    }

    /// Relative column widths.
    pub fn weights(mut self, weights: impl IntoIterator<Item = f32>) -> Self {
        self.widget.weights = weights.into_iter().collect();
        self
    }
}
