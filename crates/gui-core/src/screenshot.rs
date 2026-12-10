//! Asking the renderer to save the next frame as a PNG.
//!
//! A window that is glass over the desktop is hidden from screen captures on purpose, so
//! Snipping Tool and PrintScreen show nothing. The renderer can read its own frame back
//! instead: press **F12** (the platform does `request_screenshot` for you) and the PNG lands in the
//! working directory as `gui-screenshot-<n>.png`.

use std::path::PathBuf;
use std::sync::Mutex;

static REQUEST: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Save the next rendered frame to `path` (a `.png`).
pub fn request_screenshot(path: impl Into<PathBuf>) {
    if let Ok(mut r) = REQUEST.lock() {
        *r = Some(path.into());
    }
}

/// Renderer side: the path asked for, once.
pub fn take_screenshot() -> Option<PathBuf> {
    REQUEST.lock().ok().and_then(|mut r| r.take())
}
