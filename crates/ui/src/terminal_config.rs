//! Startup directory behavior for new tabs and split panes.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Where a newly opened terminal (new tab or split pane) starts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartDirectory {
    /// Inherit the active pane's current working directory (Warp-style).
    #[default]
    Current,
    /// Start in the user's home directory (or the platform default folder on Windows).
    Home,
}

/// New-terminal startup settings persisted under `[terminal]` in `config.toml`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalConfig {
    pub start_directory: StartDirectory,
}

impl TerminalConfig {
    /// Returns a normalized copy (currently all values are valid).
    pub const fn sanitized(self) -> Self {
        self
    }
}

/// Resolves the startup directory for `mode`, validating candidate directories.
pub fn resolve_start_directory(
    mode: StartDirectory,
    active_cwd: Option<&Path>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    let valid = |path: &Path| path.is_dir();
    match mode {
        StartDirectory::Current => active_cwd
            .filter(|path| valid(path))
            .or_else(|| home_dir.filter(|path| valid(path)))
            .map(Path::to_path_buf),
        StartDirectory::Home => home_dir
            .filter(|path| valid(path))
            .or_else(|| active_cwd.filter(|path| valid(path)))
            .map(Path::to_path_buf),
    }
}

/// Callback used by the Settings tab to persist `[terminal]` changes into `config.toml`.
#[derive(Clone)]
pub struct TerminalSettingsPersister {
    callback: Arc<dyn Fn(&TerminalConfig) + Send + Sync>,
}

impl TerminalSettingsPersister {
    /// Creates a persister from a callback invoked whenever terminal startup settings change.
    pub fn new(callback: Arc<dyn Fn(&TerminalConfig) + Send + Sync>) -> Self {
        Self { callback }
    }

    /// Persists the given terminal configuration.
    pub fn persist(&self, config: &TerminalConfig) {
        (self.callback)(config);
    }
}

impl fmt::Debug for TerminalSettingsPersister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerminalSettingsPersister")
            .finish_non_exhaustive()
    }
}
