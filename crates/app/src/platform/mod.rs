//! Platform-specific initialization hooks (Linux Wayland/X11 and Windows Win32).

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

/// Performs platform-specific startup configuration prior to creating the GPUI event loop.
pub fn init_platform() {
    #[cfg(target_os = "linux")]
    linux::init();

    #[cfg(target_os = "windows")]
    windows::init();
}

/// Returns the canonical human-readable name of the current target platform backend.
pub const fn platform_backend_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        linux::BACKEND_NAME
    }
    #[cfg(target_os = "windows")]
    {
        windows::BACKEND_NAME
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        "unsupported"
    }
}
