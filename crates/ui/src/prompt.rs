//! User-configurable SourisTerminal prompt identity (ignores shell prompt visuals).

use std::fmt;
use std::sync::Arc;

use gpui::Hsla;
use serde::{Deserialize, Serialize};

use crate::theme::{Theme, parse_hex_color};

/// Default prompt name shown in the dock and as the base tab title.
pub const DEFAULT_PROMPT_NAME: &str = "Souris";
/// Default prompt color (matches the Souris dark theme accent).
pub const DEFAULT_PROMPT_COLOR: &str = "#89b4fa";
/// Default input prompt symbol.
pub const DEFAULT_PROMPT_SYMBOL: &str = "❯";

/// Configurable prompt identity owned by SourisTerminal, independent of the
/// user's shell prompt profile (`PS1`, oh-my-posh, starship, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptConfig {
    /// Display name (e.g. "Souris").
    pub name: String,
    /// Prompt color in `#RRGGBB` or `#RRGGBBAA` hex form.
    pub color: String,
    /// Prompt symbol shown before command input (e.g. "❯").
    pub symbol: String,
    /// Show the current working directory in the dock context strip.
    pub show_cwd: bool,
    /// Show the current Git branch in the dock context strip.
    pub show_branch: bool,
}

impl Default for PromptConfig {
    fn default() -> Self {
        Self {
            name: DEFAULT_PROMPT_NAME.to_owned(),
            color: DEFAULT_PROMPT_COLOR.to_owned(),
            symbol: DEFAULT_PROMPT_SYMBOL.to_owned(),
            show_cwd: true,
            show_branch: true,
        }
    }
}

impl PromptConfig {
    /// Returns a sanitized copy with bounded lengths and valid color fallback.
    pub fn sanitized(mut self) -> Self {
        self.name = sanitize_prompt_text(&self.name, 32);
        if self.name.is_empty() {
            self.name = DEFAULT_PROMPT_NAME.to_owned();
        }
        self.symbol = sanitize_prompt_text(&self.symbol, 4);
        if self.symbol.is_empty() {
            self.symbol = DEFAULT_PROMPT_SYMBOL.to_owned();
        }
        self.color =
            normalize_hex_color(&self.color).unwrap_or_else(|| DEFAULT_PROMPT_COLOR.to_owned());
        self
    }

    /// Returns the color to paint the prompt name/symbol, falling back to the
    /// active theme accent when the configured hex is invalid.
    pub fn resolved_color(&self, theme: &Theme) -> Hsla {
        normalize_hex_color(&self.color)
            .map(|hex| parse_hex_color(&hex))
            .unwrap_or(theme.accent)
    }

    /// Returns the display name, falling back to the default when empty.
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            DEFAULT_PROMPT_NAME
        } else {
            &self.name
        }
    }

    /// Returns the display symbol, falling back to the default when empty.
    pub fn display_symbol(&self) -> &str {
        if self.symbol.trim().is_empty() {
            DEFAULT_PROMPT_SYMBOL
        } else {
            &self.symbol
        }
    }
}

/// Validates and normalizes `#RRGGBB` / `#RRGGBBAA` hex colors.
pub fn normalize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if body.len() != 6 && body.len() != 8 {
        return None;
    }
    if !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("#{}", body.to_ascii_lowercase()))
}

fn sanitize_prompt_text(raw: &str, max_chars: usize) -> String {
    raw.trim()
        .chars()
        .filter(|&c| !c.is_control() && !is_bidi(c))
        .take(max_chars)
        .collect()
}

fn is_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{200E}' | '\u{200F}'
    )
}

/// Callback used by the Settings tab to persist prompt changes into `config.toml`.
#[derive(Clone)]
pub struct SettingsPersister {
    callback: Arc<dyn Fn(&PromptConfig) + Send + Sync>,
}

impl SettingsPersister {
    /// Creates a persister from a callback invoked whenever prompt settings change.
    pub fn new(callback: Arc<dyn Fn(&PromptConfig) + Send + Sync>) -> Self {
        Self { callback }
    }

    /// Persists the given prompt configuration.
    pub fn persist(&self, prompt: &PromptConfig) {
        (self.callback)(prompt);
    }
}

impl fmt::Debug for SettingsPersister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsPersister").finish_non_exhaustive()
    }
}

/// Splits a password buffer into masked characters before and after the cursor.
pub fn masked_password_parts(text: &str, cursor_byte: usize) -> (usize, usize) {
    let mut clamped = cursor_byte.min(text.len());
    while clamped > 0 && !text.is_char_boundary(clamped) {
        clamped -= 1;
    }
    let total = text.chars().count();
    let before = text[..clamped].chars().count();
    (before, total.saturating_sub(before))
}
