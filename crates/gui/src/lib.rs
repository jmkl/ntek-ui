//! Facade crate: `use gui::prelude::*;`

pub use gui_core as core;
pub use gui_core::{
  CursorIcon,
    Icon, WebEvent, WebOptions, icon_named, icon_svg, json_string, register_icon, web,
};
pub use gui_platform::{Error, WindowOptions, run, run_with};
pub use gui_style as style;
pub use gui_style::{Animation, Easing, Keyframe, Repeat};
pub use gui_ui as ui;
pub use gui_widgets as widgets;

pub mod prelude {
    pub use gui_core::Icon;
    pub use gui_core::{
        Backdrop, Color, Corners, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, WebEvent,
        json_string, rgb, web, window,
    };
    pub use gui_platform::{WindowOptions, run, run_with};
    pub use gui_style::{
        Animation, Easing, Edges, Keyframe, Repeat, StyleRefinement, Styled, equal,
    };
    pub use gui_ui::{App, Breakpoint, Element, ViewCx, div, icon, image, text};
}
