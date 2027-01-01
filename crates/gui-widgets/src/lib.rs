//! Widgets: the ready-made parts of a UI, built on the same public API you use.
//!
//! Every widget is a function that returns a [`Built`]: configure it with chained calls
//! (the widget's own settings, every `Element` method, the whole `Styled` API) and pass it to
//! `.child(..)`; it converts into an `Element`. State lives in your `App`; interactions come
//! back as messages.
//!
//! ```ignore
//! use gui::prelude::*;
//! use gui::widgets::{button, checkbox, Tone};
//!
//! div().flex_col().gap(2.0)
//!     .child(button("Save", Msg::Save).tone(Tone::Success))
//!     .child(checkbox("Remember me", self.remember, Msg::Remember).disabled(self.busy))
//! ```
//!
//! # Where defaults come from
//!
//! Widgets never hard-code sizes, fonts or colors. When the tree is built each widget reads
//! what its ancestors cascade down ([`gui_ui::WidgetCx`]) and the theme ([`theme`]):
//!
//! * `.density(step)` / `.sized(Size::Lg)` on any ancestor scales heights, paddings and text
//! * `.text_size(px)`, `.font_family(..)`, `.text_color(..)` on an ancestor set the body text
//! * `.disabled(true)` on an ancestor disables everything below it
//! * the theme (`theme::apply("light")`, `theme::define(..)`) supplies colors, radii, metrics
//!
//! The nearest setting wins, and whatever you set on a widget itself wins over all of it.
//!
//! # Writing your own widget
//!
//! Implement [`Widget`] and call [`WidgetExt::build`]; you get the same cascade, theme access
//! and caller overrides as the built-ins (see [`gui_ui::WidgetCx`]).

#![warn(missing_docs)]

pub mod theme;

mod built;
mod built_fwd;
mod button;
#[cfg(test)]
mod cascade_tests;
mod color_picker;
mod controls;
mod display;
mod extras;
pub mod highlight;
mod icons;
mod liquid;
mod nav;
mod overlays;
mod range_slider;
mod sortable;
mod text;
mod text_field;
mod titlebar;
mod tone;

pub use built::{Built, WidgetExt};
pub use button::{Button, button, icon_button};
pub use color_picker::{ColorPicker, color_picker, color_picker_list, hsv_to_rgb, rgb_to_hsv};
pub use controls::{Checkbox, Radio, Slider, Toggle, checkbox, radio, slider, toggle};
pub use display::{
    Avatar, Badge, Card, Panel, Progress, Separator, Spinner, Table, WebView, avatar, badge, card,
    panel, progress, separator, spinner, table, webview,
};
pub use extras::{
    ActionSheet, ColorWell, Date, DatePicker, NavBar, ProgressRing, SearchField, Sheet,
    action_sheet, color_well, date_picker, days_in_month, nav_bar, progress_ring, search_field,
    sheet,
};
pub use gui_ui::{Widget, WidgetCx};
pub use highlight::{Lang, Palette};
pub use liquid::{
    Banner, DisclosureRow, Stepper, TabBar, Toolbar, Tooltip, banner, disclosure_row, stepper,
    tab_bar, toolbar, tooltip,
};
pub use nav::{Accordion, ListView, Tabs, TreeRow, accordion, list_view, tabs, tree_row};
pub use overlays::{Dialog, Menu, MenuItem, Select, dialog, menu, menu_item, select};
pub use range_slider::{Commit, Float, Pips, RangeFill, RangeSlider, RangeValue, range_slider};
pub use sortable::{DragHandle, Move, SortMsg, SortState, Sortable, sortable};
pub use text::{Label, heading, label, muted, subheading};
pub use text_field::{Highlighter, TextField, TextInput, text_area, text_input};
pub use theme::Size;
pub use titlebar::{Titlebar, titlebar};
pub use tone::{Tone, Variant};

/// `.sized(Size::Lg)` for any styled thing: the density of everything below it.
pub trait SizedExt: gui_style::Styled + Sized {
    /// Set the density of this element and everything below it to `size` (a descendant's own
    /// value wins). Same as `.density(size.density())`.
    fn sized(self, size: Size) -> Self {
        gui_style::Styled::density(self, size.density())
    }
}

impl<T: gui_style::Styled + Sized> SizedExt for T {}

#[cfg(test)]
mod visibility_tests {
    use super::*;
    use gui_style::{Styled, Visibility};

    #[test]
    fn widgets_take_visibility() {
        let _ = button("x", ()).visibility(Visibility::Hidden);
        let _ = text_input(&TextField::default(), |_| ()).visibility(Visibility::Invisible);
    }
}
