//! Default dark palette (slate + blue). Widgets read these; swap the file to re-skin.

use gui_core::{Color, rgb};

pub const BG: Color = rgb(0x0f172a);
pub const SURFACE: Color = rgb(0x1e293b);
pub const SURFACE_HI: Color = rgb(0x334155);
pub const SURFACE_HOVER: Color = rgb(0x475569);
pub const SURFACE_LO: Color = rgb(0x172033);
pub const SURFACE_DEEP: Color = rgb(0x0b1220);

pub const BORDER: Color = rgb(0x334155);
pub const BORDER_HI: Color = rgb(0x64748b);

pub const TEXT: Color = rgb(0xe2e8f0);
pub const MUTED: Color = rgb(0x94a3b8);
pub const DISABLED_TEXT: Color = rgb(0x64748b);

pub const ACCENT: Color = rgb(0x3b82f6);
pub const ACCENT_HI: Color = rgb(0x60a5fa);
pub const ACCENT_LO: Color = rgb(0x2563eb);
pub const FOCUS: Color = rgb(0x93c5fd);

pub const DANGER: Color = rgb(0xef4444);
pub const DANGER_HI: Color = rgb(0xf87171);
pub const DANGER_LO: Color = rgb(0xdc2626);
pub const SUCCESS: Color = rgb(0x22c55e);
pub const WARNING: Color = rgb(0xf59e0b);
