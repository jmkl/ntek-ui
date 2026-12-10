//! Small built-in glyphs the widgets share.

use gui_style::Styled;
use gui_ui::{Element, icon};

use crate::theme as t;

pub(crate) const CHEVRON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
  stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"#;

/// A chevron pointing right that turns `deg` degrees (clockwise) with a short tween: disclosure
/// markers (tree rows, accordions, selects). 90 = down, -90 = up.
pub(crate) fn chevron<M>(deg: f32, size: f32) -> Element<M> {
    icon(gui_core::icon_svg(CHEVRON_SVG))
        .size(size)
        .text_color_themed(t::muted(), 0.65)
        .rotate(deg)
        .transition(160.0)
}
