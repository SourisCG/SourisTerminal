//! Persistent command-history settings and Settings-tab persistence callback.

use std::fmt;
use std::sync::Arc;

/// Default maximum unique commands retained in persistent history.
pub const DEFAULT_HISTORY_MAX_ENTRIES: usize = 10_000;
/// Minimum configurable history retention.
pub const MIN_HISTORY_MAX_ENTRIES: usize = 100;
/// Maximum configurable history retention.
pub const MAX_HISTORY_MAX_ENTRIES: usize = 1_000_000;

/// User-configurable history behavior for ↑/↓ navigation and opt-in
/// inline history autosuggestions (disabled by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistorySettings {
    pub enabled: bool,
    pub max_entries: usize,
    pub autosuggest: bool,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_entries: DEFAULT_HISTORY_MAX_ENTRIES,
            autosuggest: false,
        }
    }
}

impl HistorySettings {
    /// Returns a clamped copy with bounds enforced.
    pub fn sanitized(self) -> Self {
        Self {
            enabled: self.enabled,
            max_entries: self
                .max_entries
                .clamp(MIN_HISTORY_MAX_ENTRIES, MAX_HISTORY_MAX_ENTRIES),
            autosuggest: self.autosuggest,
        }
    }

    /// Parses a user-entered maximum-entries value, enforcing supported bounds.
    pub fn parse_max_entries(input: &str) -> Option<usize> {
        let parsed = input.trim().parse::<usize>().ok()?;
        (MIN_HISTORY_MAX_ENTRIES..=MAX_HISTORY_MAX_ENTRIES)
            .contains(&parsed)
            .then_some(parsed)
    }
}

/// Callback used by Settings to persist history settings into `config.toml`.
#[derive(Clone)]
pub struct HistorySettingsPersister {
    callback: Arc<dyn Fn(HistorySettings) + Send + Sync>,
}

impl HistorySettingsPersister {
    /// Creates a new persister wrapping `callback`.
    pub fn new(callback: Arc<dyn Fn(HistorySettings) + Send + Sync>) -> Self {
        Self { callback }
    }

    /// Persists the supplied settings.
    pub fn persist(&self, settings: &HistorySettings) {
        (self.callback)(*settings);
    }
}

impl fmt::Debug for HistorySettingsPersister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistorySettingsPersister")
            .finish_non_exhaustive()
    }
}
