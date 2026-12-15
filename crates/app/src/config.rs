//! Application configuration loaded from TOML with safe defaults.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use souris_terminal_core::policy::clipboard::ClipboardPolicy;

/// Root user configuration stored at `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Explicit locale override (`"auto"`, `"en"`, `"es"`).
    pub locale: String,
    /// Theme preset id (`"souris-dark"` or `"souris-light"`).
    pub theme: String,
    /// Font family preference.
    pub font_family: String,
    /// Base font size in logical pixels.
    pub font_size: f32,
    /// Maximum scrollback lines retained per terminal pane.
    pub scrollback_lines: usize,
    /// Whether persistent SQLite command history is enabled.
    pub history_enabled: bool,
    /// Maximum entries retained in persistent command history.
    pub history_max_entries: usize,
    /// Allow PTY applications to write to the system clipboard via OSC 52.
    pub osc52_allow_write: bool,
    /// Allow PTY applications to read the system clipboard via OSC 52 (denied by default).
    pub osc52_allow_read: bool,
    /// Optional explicit shell executable override.
    pub shell: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            locale: "auto".to_owned(),
            theme: "souris-dark".to_owned(),
            font_family: default_font_family().to_owned(),
            font_size: 14.0,
            scrollback_lines: 10_000,
            history_enabled: true,
            history_max_entries: 100_000,
            osc52_allow_write: true,
            osc52_allow_read: false,
            shell: None,
        }
    }
}

/// Errors encountered while reading or parsing configuration files.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read config file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse TOML configuration: {0}")]
    Parse(#[from] toml::de::Error),
}

impl AppConfig {
    /// Returns the platform-standard configuration directory (`~/.config/souris-terminal`
    /// on Linux, `%APPDATA%\SourisTerminal` on Windows).
    pub fn config_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            ProjectDirs::from("", "", "SourisTerminal").map(|d| d.config_dir().to_path_buf())
        }
        #[cfg(not(target_os = "windows"))]
        {
            ProjectDirs::from("", "", "souris-terminal").map(|d| d.config_dir().to_path_buf())
        }
    }

    /// Returns the default `config.toml` file path.
    pub fn default_path() -> Option<PathBuf> {
        Self::config_dir().map(|dir| dir.join("config.toml"))
    }

    /// Parses configuration from a TOML string and clamps out-of-range values.
    pub fn from_toml_str(input: &str) -> Result<Self, ConfigError> {
        let mut cfg: Self = toml::from_str(input)?;
        cfg.sanitize();
        Ok(cfg)
    }

    /// Loads configuration from `path`, returning [`Self::default`] if the file does not exist.
    pub fn load_or_default(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        Self::from_toml_str(&text)
    }

    /// Derives the OSC 52 [`ClipboardPolicy`] from configuration.
    pub fn clipboard_policy(&self) -> ClipboardPolicy {
        ClipboardPolicy {
            allow_write: self.osc52_allow_write,
            allow_read: self.osc52_allow_read,
            ..ClipboardPolicy::default()
        }
    }

    fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(8.0, 48.0);
        self.scrollback_lines = self.scrollback_lines.clamp(100, 1_000_000);
        self.history_max_entries = self.history_max_entries.clamp(100, 1_000_000);
    }
}

fn default_font_family() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Cascadia Mono"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "DejaVu Sans Mono"
    }
}
