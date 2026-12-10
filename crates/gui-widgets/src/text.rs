//! Text with the theme's roles.

use gui_style::Styled;
use gui_ui::{Element, Widget, WidgetCx, text};

use crate::built::{Built, WidgetExt};
use crate::theme as t;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Heading,
    Subheading,
    Body,
    Muted,
}

/// A piece of text in one of the theme's roles. Sizes are relative to the body size that
/// cascades down (`.text_size(..)` on an ancestor), so a whole screen scales together.
pub struct Label {
    pub(crate) text: String,
    pub(crate) role: Role,
}

/// How much of the glass-chosen color muted text keeps.
const MUTED: f32 = 0.65;

impl<M: 'static> Widget<M> for Label {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let body = t::body_size(cx);
        let own = cx.text_color();
        let fg = own.unwrap_or_else(t::text);
        let (size, color, k) = match self.role {
            Role::Heading => (body * 1.7, fg, 1.0),
            Role::Subheading => (body * 1.15, fg, 1.0),
            Role::Body => (body, fg, 1.0),
            Role::Muted => (body * 0.93, own.unwrap_or_else(t::muted), MUTED),
        };
        let el = text(self.text).text_size(size);
        if own.is_some() {
            el.text_color(color)
        } else {
            el.text_color_themed(color, k) // follows `text_on_glass`
        }
    }
}

fn label_of<M: 'static>(s: impl Into<String>, role: Role) -> Built<Label, M> {
    Label {
        text: s.into(),
        role,
    }
    .build()
}

/// A page or section title (1.7 x the body size).
#[track_caller]
pub fn heading<M: 'static>(s: impl Into<String>) -> Built<Label, M> {
    label_of(s, Role::Heading)
}

/// A card or dialog title (1.15 x the body size).
#[track_caller]
pub fn subheading<M: 'static>(s: impl Into<String>) -> Built<Label, M> {
    label_of(s, Role::Subheading)
}

/// Body text in the theme's text color.
#[track_caller]
pub fn label<M: 'static>(s: impl Into<String>) -> Built<Label, M> {
    label_of(s, Role::Body)
}

/// Secondary text in the theme's muted color.
#[track_caller]
pub fn muted<M: 'static>(s: impl Into<String>) -> Built<Label, M> {
    label_of(s, Role::Muted)
}
