//! Windows platform bootstrap (Win32 + DirectWrite + Direct3D 11 via GPUI).

/// Descriptive name of the Windows graphics/windowing stack.
pub const BACKEND_NAME: &str = "windows-win32-dwrite-d3d11";

/// Initializes Windows-specific runtime settings.
///
/// Note: GPUI's `windows-manifest` feature embeds PerMonitorV2 DPI awareness
/// into the Windows executable manifest automatically.
pub fn init() {
    tracing::debug!(backend = BACKEND_NAME, "initialized Windows platform layer");
}
