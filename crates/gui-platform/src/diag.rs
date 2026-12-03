//! Resize diagnostics, switched on by environment variables (read once):
//!   GUI_TRACE=1          print a line per WM_SIZE / WM_PAINT to stderr
//!   GUI_NO_SYNC_PAINT=1  do not paint inside WM_SIZE (wait for WM_PAINT)
//!   GUI_LIVE=1           switch to no-vsync presenting during the resize drag (off by default:
//!                        it made the right-edge jitter worse than plain vsync)
//!   GUI_NC_REDRAW=1      WM_NCCALCSIZE returns WVR_REDRAW (no stale bit copy)
use std::sync::OnceLock;
use std::time::Instant;

pub struct Flags {
    pub trace: bool,
    pub no_sync_paint: bool,
    pub no_live: bool,
    pub nc_redraw: bool,
    start: Instant,
}

fn on(name: &str) -> bool {
    std::env::var(name)
        .map(|v| v != "0" && !v.is_empty())
        .unwrap_or(false)
}

pub fn flags() -> &'static Flags {
    static F: OnceLock<Flags> = OnceLock::new();
    F.get_or_init(|| Flags {
        trace: on("GUI_TRACE"),
        no_sync_paint: on("GUI_NO_SYNC_PAINT"),
        no_live: !on("GUI_LIVE"),
        nc_redraw: on("GUI_NC_REDRAW"),
        start: Instant::now(),
    })
}

pub fn log(msg: &str) {
    let f = flags();
    if f.trace {
        eprintln!("[{:>9.3}s] {msg}", f.start.elapsed().as_secs_f64());
    }
}
