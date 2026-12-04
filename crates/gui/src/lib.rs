//! Facade crate: `use gui::prelude::*;`

pub use gui_core as core;
pub use gui_platform::{Error, WindowOptions, run, run_with};
pub use gui_style as style;
pub use gui_ui as ui;
pub use gui_widgets as widgets;

pub mod prelude {
    pub use gui_core::{
        Backdrop, Color, Key, KeyEvent, Modifiers, MouseButton, PointerEvent, rgb, window,
    };
    pub use gui_platform::{WindowOptions, run, run_with};
    pub use gui_style::{StyleRefinement, Styled};
    pub use gui_ui::{App, Breakpoint, Element, ViewCx, div, text};
}
