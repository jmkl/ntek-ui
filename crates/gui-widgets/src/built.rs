//! `Built`: a widget plus whatever the caller laid over it.

use gui_style::{StyleRefinement, Styled};
use gui_ui::{Element, Widget, div};

/// A widget being configured. It takes every `Element` method (`.name(..)`, `.w(..)`,
/// `.on_click(..)`, `.disabled(true)`, ...) and the whole `Styled` API, plus the widget's own
/// settings (`button(..).tone(Tone::Error)`), and converts into an `Element` wherever one is
/// expected (`.child(..)`). What you set here is laid over what the widget makes, so you
/// always win; what you leave alone comes from the theme and from the ancestors (density,
/// font, text size: see [`gui_ui::WidgetCx`]).
///
/// Your own widgets work the same way: implement [`Widget`], call
/// [`WidgetExt::build`].
pub struct Built<W, M> {
    pub(crate) widget: W,
    pub(crate) shell: Element<M>,
}

impl<W: Widget<M>, M: 'static> Built<W, M> {
    /// The widget with nothing laid over it yet.
    #[track_caller]
    pub fn new(widget: W) -> Self {
        Built {
            widget,
            shell: div(),
        }
    }

    /// Apply any `Element` change that has no forwarder of its own.
    pub fn with(mut self, f: impl FnOnce(Element<M>) -> Element<M>) -> Self {
        self.shell = f(self.shell);
        self
    }

    // Replace the widget with a changed one (for settings that are built by value).
    pub(crate) fn map(mut self, f: impl FnOnce(W) -> W) -> Self {
        self.widget = f(self.widget);
        self
    }

    /// Change the widget's own settings.
    pub fn set(mut self, f: impl FnOnce(&mut W)) -> Self {
        f(&mut self.widget);
        self
    }

    /// The element: made when the tree is built, with the caller's changes laid over it.
    pub fn into_element(self) -> Element<M> {
        let Built { widget, shell } = self;
        shell.with_component(move |cx| widget.view(cx))
    }
}

impl<W: Widget<M>, M: 'static> From<Built<W, M>> for Element<M> {
    fn from(b: Built<W, M>) -> Element<M> {
        b.into_element()
    }
}

impl<W, M> Styled for Built<W, M> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        Styled::style_mut(&mut self.shell)
    }
}

/// `.build()` for any [`Widget`], yours included.
pub trait WidgetExt<M: 'static>: Widget<M> {
    /// Wrap the widget so it can be styled like an element and used as a child.
    #[track_caller]
    fn build(self) -> Built<Self, M> {
        Built::new(self)
    }
}

impl<M: 'static, W: Widget<M>> WidgetExt<M> for W {}
