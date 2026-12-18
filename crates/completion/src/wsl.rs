//! Host-side context for completing paths, Git branches, and executables
//! inside a WSL distribution from a Windows host.

use std::path::PathBuf;

use souris_terminal_core::wsl::{sanitize_wsl_distro, sanitize_wsl_linux_path, wsl_unc_from_linux};

/// Sanitized WSL metadata needed by completion sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WslHostContext {
    pub distro: String,
    pub home: Option<String>,
    pub path_dirs: Vec<String>,
}

impl WslHostContext {
    /// Builds a sanitized context; returns `None` when the distro name is invalid.
    pub fn new(distro: &str, home: Option<&str>, path_dirs: Vec<String>) -> Option<Self> {
        let distro = sanitize_wsl_distro(distro)?;
        let home = home.and_then(sanitize_wsl_linux_path);
        let path_dirs = path_dirs
            .into_iter()
            .filter_map(|dir| sanitize_wsl_linux_path(&dir))
            .take(64)
            .collect();
        Some(Self {
            distro,
            home,
            path_dirs,
        })
    }

    /// Maps an absolute Linux path to its Windows UNC host path.
    pub fn host_path(&self, linux_path: &str) -> PathBuf {
        wsl_unc_from_linux(&self.distro, linux_path)
    }
}
