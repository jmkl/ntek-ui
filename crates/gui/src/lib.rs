//! Facade crate: `use gui::prelude::*;`

#![warn(missing_docs)]

pub use gui_core as core;
pub use gui_core::font;
pub use gui_core::{
    CursorIcon, Hotkey, Icon, TrayEvent, TrayIcon, TrayItem, TraySpec, WebEvent, WebOptions,
    icon_named, icon_svg, json_string, register_icon, tray, web,
};
pub use gui_core::{GlassLook, GlassParams, GlassShadow, GlassVariant, LensLook};
pub use gui_core::{Proxy, proxy};
pub use gui_platform::{Error, WindowOptions, run, run_with};
pub use gui_style as style;
pub use gui_style::{Animation, Easing, Glass, Keyframe, Repeat, Visibility};
pub use gui_ui as ui;
pub use gui_ui::{Toast, ToastKind, animation, backdrop_luma, clear_toasts, dismiss_toast, toast};
pub use gui_widgets as widgets;
pub use gui_widgets::RangeValue;

/// Everything an app needs, in one import: `use gui::prelude::*;`.
///
/// Core types, the styling traits, the element builders, the `Tone`/`Variant`/`Size` enums,
/// the traits for writing your own widgets, and every built-in widget constructor.
pub mod prelude {
    pub use gui_core::Icon;
    pub use gui_core::font;
    pub use gui_core::{
        Backdrop, Color, Corners, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, TrayEvent,
        TrayIcon, TrayItem, TraySpec, WebEvent, json_string, rgb, web, window,
    };
    pub use gui_platform::{WindowOptions, run, run_with};
    pub use gui_style::{
        Animation, Easing, Edges, ExitSpace, Glass, Keyframe, Repeat, StyleRefinement, Styled,
        Visibility, equal,
    };
    pub use gui_ui::{
        Action, App, Breakpoint, Element, Keymap, Nav, Toast, ViewCx, div, icon, image, text,
        toast, virtual_grid, virtual_list,
    };
    pub use gui_ui::{Overlay, Placement, Widget, WidgetCx, component};
    pub use gui_widgets::{
        Built, RangeValue, Size, SizedExt, Tone, Variant, WidgetExt, accordion, avatar, badge,
        button, card, checkbox, dialog, heading, icon_button, label, list_view, menu, menu_item,
        muted, panel, progress, radio, range_slider, select, separator, slider, spinner,
        subheading, table, tabs, text_area, text_input, titlebar, toggle, tree_row, webview,
    };
}
