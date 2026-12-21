//! Facade crate: `use gui::prelude::*;`

#![warn(missing_docs)]

pub use gui_core as core;
pub use gui_core::font;
pub use gui_core::fx;
pub use gui_core::{
    CursorIcon, Hotkey, Icon, TrayEvent, TrayIcon, TrayItem, TraySpec, WebEvent, WebOptions,
    WindowIcon,
    icon_named, icon_svg, json_string, modifiers, register_icon, tray, web,
};
pub use gui_core::{GlassLook, GlassParams, GlassShadow, GlassVariant, LensLook};
pub use gui_core::{Proxy, proxy, proxy_to};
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
        TrayIcon, TrayItem, TraySpec, WebEvent, WindowIcon, NamedWindow, RemoteCmd, main_window, json_string, rgb, web, window, window_named,
    };
    pub use gui_platform::{WindowOptions, run, run_with};
    pub use gui_style::{
        Animation, Easing, Edges, ExitSpace, Glass, Keyframe, Repeat, StateStyle, StyleRefinement, Styled,
        Visibility, equal, Dim, px, frac, full, auto,
    };
    pub use gui_ui::{
        Action, App, Breakpoint, Element, Keymap, Nav, Toast, ViewCx, div, icon, image, text,
        toast, virtual_grid, virtual_list, virtual_list_with,
    };
    pub use gui_ui::{scroll_delta, scroll_direction};
    pub use gui_ui::{Overlay, Placement, Widget, WidgetCx, component};
    pub use gui_widgets::{
        Built, Date, RangeValue, Size, SizedExt, Tone, Variant, WidgetExt, accordion, action_sheet,
        avatar, badge, banner, button, card, checkbox, color_picker, color_picker_list,
        color_well, date_picker, dialog, disclosure_row, heading, icon_button, label, list_view,
        menu, menu_item, muted, nav_bar, panel, progress, progress_ring, radio, range_slider,
        search_field, select, separator, sheet, slider, spinner, stepper, subheading, tab_bar,
        table, tabs, text_area, text_input, titlebar, toggle, toolbar, tooltip, tree_row, webview,
    };
}
