//! The "Write your own widget" example of the book, compiled from outside the library crates
//! (settings must be an extension trait: an inherent `impl Built<Mine, M>` would be E0116).

use gui::prelude::*;
use gui::widgets::theme;

pub struct Stat {
    label: String,
    value: String,
    tone: Tone,
}

#[track_caller]
pub fn stat<M: 'static>(label: impl Into<String>, value: impl Into<String>) -> Built<Stat, M> {
    Stat {
        label: label.into(),
        value: value.into(),
        tone: Tone::Primary,
    }
    .build()
}

// settings of your own: an extension trait on the built form
pub trait StatSettings {
    fn tone(self, tone: Tone) -> Self;
}

impl<M: 'static> StatSettings for Built<Stat, M> {
    fn tone(self, tone: Tone) -> Self {
        self.set(|w| w.tone = tone)
    }
}

impl<M: 'static> Widget<M> for Stat {
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let spec = theme::spec(cx);
        div()
            .flex_col()
            .p(spec.pad_x * 0.5)
            .rounded(theme::radius_box())
            .bg(theme::color::base_200())
            .child(
                text(self.value)
                    .text_size(spec.text * 1.6)
                    .text_color(self.tone.color()),
            )
            .child(
                text(self.label)
                    .text_size(theme::small_size(cx))
                    .text_color(theme::color::base_content()),
            )
    }
}

#[test]
fn a_widget_outside_the_library_builds() {
    let _: Element<()> = div()
        .sized(Size::Lg)
        .child(
            stat("Users", "1,204")
                .tone(Tone::Success)
                .w(30.0)
                .name("users"),
        )
        .into();
}
