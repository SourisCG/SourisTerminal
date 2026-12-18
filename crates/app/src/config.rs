//! Application configuration loaded from TOML with safe defaults, validation,
//! and restrictive Unix permissions (`0700` dir, `0600` file) on save.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use souris_terminal_core::policy::clipboard::ClipboardPolicy;
use souris_terminal_core::wsl::sanitize_wsl_distro;
use souris_ui::history_config::{
    DEFAULT_HISTORY_MAX_ENTRIES, HistorySettings, MAX_HISTORY_MAX_ENTRIES, MIN_HISTORY_MAX_ENTRIES,
};
use souris_ui::prompt::PromptConfig;
use souris_ui::terminal_config::TerminalConfig;
use souris_ui::window_config::WindowConfig;

use crate::keybindings::Keymap;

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
    /// Opt-in inline suggestions from recency history while typing (off by default).
    pub history_autosuggest: bool,
    /// Allow PTY applications to write to the system clipboard via OSC 52.
    pub osc52_allow_write: bool,
    /// Allow PTY applications to read the system clipboard via OSC 52 (denied by default).
    pub osc52_allow_read: bool,
    /// Require explicit confirmation before opening `file://` OSC 8 hyperlinks.
    pub osc8_confirm_file_links: bool,
    /// Optional explicit shell executable override.
    pub shell: Option<String>,
    /// Optional WSL distribution name used when `shell` launches `wsl.exe`.
    pub wsl_distro: Option<String>,
    /// SourisTerminal-owned prompt identity (ignores shell prompt visuals).
    pub prompt: PromptConfig,
    /// Initial terminal grid size (Konsole-compatible 80x24 default).
    pub window: WindowConfig,
    /// Startup directory behavior for new tabs and split panes.
    pub terminal: TerminalConfig,
    /// Configurable application keybindings.
    pub keymap: Keymap,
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
            history_max_entries: DEFAULT_HISTORY_MAX_ENTRIES,
            history_autosuggest: false,
            osc52_allow_write: true,
            osc52_allow_read: false,
            osc8_confirm_file_links: true,
            shell: None,
            wsl_distro: None,
            prompt: PromptConfig::default(),
            window: WindowConfig::default(),
            terminal: TerminalConfig::default(),
            keymap: Keymap::default(),
        }
    }
}

/// Errors encountered while reading, parsing, or writing configuration files.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read or write config file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse TOML configuration: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("failed to serialize TOML configuration: {0}")]
    Serialize(#[from] toml::ser::Error),
}

impl AppConfig {
    /// Returns the platform-standard configuration directory (`~/.config/souris-terminal`
    /// on Linux, `%APPDATA%\SourisTerminal\config` on Windows).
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

    /// Returns the history behavior configuration used by ↑/↓ navigation.
    pub fn history_settings(&self) -> HistorySettings {
        HistorySettings {
            enabled: self.history_enabled,
            max_entries: self.history_max_entries,
            autosuggest: self.history_autosuggest,
        }
        .sanitized()
    }

    /// Returns the OS window title, which follows the configured profile name
    /// (`Souris` by default) rather than a separate hardcoded app title.
    pub fn window_title(&self) -> String {
        self.prompt.clone().sanitized().display_name().to_owned()
    }

    /// Parses configuration from a TOML string and clamps out-of-range values.
    pub fn from_toml_str(input: &str) -> Result<Self, ConfigError> {
        let mut cfg: Self = toml::from_str(input)?;
        cfg.sanitize();
        Ok(cfg)
    }

    /// Serializes this configuration into a pretty-printed TOML string.
    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Loads configuration from `path`, returning [`Self::default`] if the file does not exist.
    pub fn load_or_default(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        Self::from_toml_str(&text)
    }

    /// Saves configuration to `path` with restrictive Unix permissions (`0700` dir, `0600` file).
    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        let serialized = self.to_toml_string()?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(parent)?;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
            }
            #[cfg(not(unix))]
            {
                fs::create_dir_all(parent)?;
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut file = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(serialized.as_bytes())?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        #[cfg(not(unix))]
        {
            let mut file = fs::File::create(path)?;
            file.write_all(serialized.as_bytes())?;
        }

        Ok(())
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
        self.history_max_entries = self
            .history_max_entries
            .clamp(MIN_HISTORY_MAX_ENTRIES, MAX_HISTORY_MAX_ENTRIES);
        self.prompt = self.prompt.clone().sanitized();
        self.window = self.window.sanitized();
        self.terminal = self.terminal.sanitized();
        self.wsl_distro = self.wsl_distro.as_deref().and_then(sanitize_wsl_distro);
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
