//! Linux platform bootstrap (Wayland/X11 + wgpu via GPUI).

/// Descriptive name of the Linux graphics/windowing stack.
pub const BACKEND_NAME: &str = "linux-wayland-x11-wgpu";

/// Initializes Linux-specific runtime settings.
pub fn init() {
    tracing::debug!(backend = BACKEND_NAME, "initialized Linux platform layer");
}
