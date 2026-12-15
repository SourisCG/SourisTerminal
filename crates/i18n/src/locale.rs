//! Locale identifiers, system locale detection, and fallback resolution.

use std::fmt;
use std::str::FromStr;

use unic_langid::LanguageIdentifier;

/// Supported UI locales bundled with SourisTerminal.
///
/// Adding a new locale requires adding its `.ftl` catalog under `locales/`,
/// adding a variant here, and registering it in [`Locale::ALL`] and
/// `catalog::raw_catalog`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locale {
    /// English (fallback locale).
    En,
    /// Spanish.
    Es,
}

impl Locale {
    /// Default fallback locale used when a requested locale or message is missing.
    pub const FALLBACK: Self = Self::En;

    /// Every locale bundled with the application.
    pub const ALL: &'static [Self] = &[Self::En, Self::Es];

    /// BCP-47 tag string for this locale.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    /// Parses a BCP-47 tag (such as `"es-MX"`, `"es_ES.UTF-8"`, or `"en-US"`)
    /// into the closest supported locale, returning `None` if unsupported.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return None;
        }
        // Strip POSIX encoding/variant suffixes like ".UTF-8" or "@euro".
        let cleaned = trimmed
            .split(['.', '@'])
            .next()
            .unwrap_or(trimmed)
            .replace('_', "-");
        let lang = cleaned.split('-').next()?.to_ascii_lowercase();
        match lang.as_str() {
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    /// Resolves a BCP-47 tag to a supported locale, falling back to [`Self::FALLBACK`].
    pub fn resolve_or_fallback(tag: &str) -> Self {
        Self::from_tag(tag).unwrap_or(Self::FALLBACK)
    }

    /// Detects the active system locale via `sys-locale`, falling back to English.
    pub fn detect_system() -> Self {
        sys_locale::get_locale()
            .as_deref()
            .and_then(Self::from_tag)
            .unwrap_or(Self::FALLBACK)
    }

    /// Returns the `unic_langid::LanguageIdentifier` for Fluent bundle creation.
    pub fn language_id(self) -> LanguageIdentifier {
        self.tag()
            .parse()
            .expect("built-in locale tag must be a valid BCP-47 language identifier")
    }

    /// Returns the next locale in [`Self::ALL`] for quick UI toggling.
    pub const fn next(self) -> Self {
        match self {
            Self::En => Self::Es,
            Self::Es => Self::En,
        }
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self::FALLBACK
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}

impl FromStr for Locale {
    type Err = ParseLocaleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_tag(s).ok_or_else(|| ParseLocaleError(s.to_owned()))
    }
}

/// Error returned when parsing an unsupported locale tag.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported locale tag: {0}")]
pub struct ParseLocaleError(pub String);
