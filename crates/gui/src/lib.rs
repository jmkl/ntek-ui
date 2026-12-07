//! Facade crate: `use gui::prelude::*;`

pub use gui_core as core;
pub use gui_core::font;
pub use gui_core::{
    CursorIcon, Hotkey, Icon, TrayEvent, TrayIcon, TrayItem, TraySpec, WebEvent, WebOptions,
    icon_named, icon_svg, json_string, register_icon, tray, web,
};
pub use gui_platform::{Error, WindowOptions, run, run_with};
pub use gui_style as style;
pub use gui_style::{Animation, Easing, Keyframe, Repeat};
pub use gui_ui as ui;
pub use gui_ui::animation;
pub use gui_widgets as widgets;
pub use gui_widgets::RangeValue;

pub mod prelude {
    pub use gui_core::Icon;
    pub use gui_core::font;
    pub use gui_core::{
        Backdrop, Color, Corners, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, TrayEvent,
        TrayIcon, TrayItem, TraySpec, WebEvent, json_string, rgb, web, window,
    };
    pub use gui_platform::{WindowOptions, run, run_with};
    pub use gui_style::{
        Animation, Easing, Edges, ExitSpace, Keyframe, Repeat, StyleRefinement, Styled, equal,
    };
    pub use gui_ui::{
        Action, App, Breakpoint, Element, Keymap, Nav, ViewCx, div, icon, image, text,
        virtual_grid, virtual_list,
    };
    pub use gui_widgets::RangeValue;
}
