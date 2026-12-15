//! Theme definitions loaded from JSON palettes (`assets/themes/`).

use gpui::{Hsla, Rgba};
use serde::{Deserialize, Serialize};

const DARK_THEME_JSON: &str = include_str!("../../../assets/themes/souris-dark.json");
const LIGHT_THEME_JSON: &str = include_str!("../../../assets/themes/souris-light.json");

/// High-level theme appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeAppearance {
    Dark,
    Light,
}

/// Built-in theme presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreset {
    #[default]
    Dark,
    Light,
}

impl ThemePreset {
    /// Toggles between dark and light themes.
    pub const fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    /// Theme identifier string matching configuration files.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "souris-dark",
            Self::Light => "souris-light",
        }
    }

    /// Parses a preset identifier, defaulting to [`Self::Dark`].
    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "light" | "souris-light" => Self::Light,
            _ => Self::Dark,
        }
    }
}

/// Serialized color palette loaded from `assets/themes/*.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeDefinition {
    pub name: String,
    pub id: String,
    pub appearance: ThemeAppearance,
    pub background: String,
    pub surface: String,
    pub surface_elevated: String,
    pub border: String,
    pub foreground: String,
    pub foreground_muted: String,
    pub accent: String,
    pub accent_foreground: String,
    pub cursor: String,
    pub selection: String,
    pub success: String,
    pub warning: String,
    pub error: String,
    pub ansi: [String; 16],
}

/// Resolved GPUI theme colors ready for GPU rendering.
#[derive(Debug, Clone)]
pub struct Theme {
    pub preset: ThemePreset,
    pub definition: ThemeDefinition,
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub border: Hsla,
    pub foreground: Hsla,
    pub foreground_muted: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub cursor: Hsla,
    pub selection: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub ansi: [Hsla; 16],
}

impl Theme {
    /// Loads a built-in bundled theme preset.
    pub fn load_preset(preset: ThemePreset) -> Result<Self, serde_json::Error> {
        let json = match preset {
            ThemePreset::Dark => DARK_THEME_JSON,
            ThemePreset::Light => LIGHT_THEME_JSON,
        };
        let def: ThemeDefinition = serde_json::from_str(json)?;
        Ok(Self::from_definition(preset, def))
    }

    /// Builds a resolved [`Theme`] from a parsed [`ThemeDefinition`].
    pub fn from_definition(preset: ThemePreset, def: ThemeDefinition) -> Self {
        let ansi = std::array::from_fn(|i| parse_hex_color(&def.ansi[i]));
        Self {
            preset,
            background: parse_hex_color(&def.background),
            surface: parse_hex_color(&def.surface),
            surface_elevated: parse_hex_color(&def.surface_elevated),
            border: parse_hex_color(&def.border),
            foreground: parse_hex_color(&def.foreground),
            foreground_muted: parse_hex_color(&def.foreground_muted),
            accent: parse_hex_color(&def.accent),
            accent_foreground: parse_hex_color(&def.accent_foreground),
            cursor: parse_hex_color(&def.cursor),
            selection: parse_hex_color(&def.selection),
            success: parse_hex_color(&def.success),
            warning: parse_hex_color(&def.warning),
            error: parse_hex_color(&def.error),
            ansi,
            definition: def,
        }
    }
}

/// Parses `#RRGGBB` or `#RRGGBBAA` hex color strings into GPUI `Hsla`.
pub fn parse_hex_color(hex: &str) -> Hsla {
    let clean = hex.trim().trim_start_matches('#');
    let parsed = u32::from_str_radix(clean, 16).unwrap_or(0xff00ff);
    let (r, g, b, a) = if clean.len() == 8 {
        (
            ((parsed >> 24) & 0xff) as f32 / 255.0,
            ((parsed >> 16) & 0xff) as f32 / 255.0,
            ((parsed >> 8) & 0xff) as f32 / 255.0,
            (parsed & 0xff) as f32 / 255.0,
        )
    } else {
        (
            ((parsed >> 16) & 0xff) as f32 / 255.0,
            ((parsed >> 8) & 0xff) as f32 / 255.0,
            (parsed & 0xff) as f32 / 255.0,
            1.0,
        )
    };
    Rgba { r, g, b, a }.into()
}
