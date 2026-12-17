//! Configurable initial terminal grid size (columns × rows) and window sizing math.
//!
//! Defaults follow Konsole's current default initial terminal size: 110 columns × 28 rows.

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::terminal::metrics::CellMetrics;

/// Minimum allowed terminal columns in `[window]`.
pub const MIN_WINDOW_COLUMNS: usize = 20;
/// Maximum allowed terminal columns in `[window]`.
pub const MAX_WINDOW_COLUMNS: usize = 500;
/// Minimum allowed terminal rows in `[window]`.
pub const MIN_WINDOW_ROWS: usize = 5;
/// Maximum allowed terminal rows in `[window]`.
pub const MAX_WINDOW_ROWS: usize = 200;

/// Konsole-compatible default terminal columns (Konsole default since 2020).
pub const DEFAULT_WINDOW_COLUMNS: usize = 110;
/// Konsole-compatible default terminal rows (Konsole default since 2020).
pub const DEFAULT_WINDOW_ROWS: usize = 28;

/// Initial window/terminal size configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    /// Terminal columns shown at startup.
    pub columns: usize,
    /// Terminal rows shown at startup.
    pub rows: usize,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            columns: DEFAULT_WINDOW_COLUMNS,
            rows: DEFAULT_WINDOW_ROWS,
        }
    }
}

impl WindowConfig {
    /// Returns a clamped copy with values within supported bounds.
    pub fn sanitized(self) -> Self {
        Self {
            columns: self.columns.clamp(MIN_WINDOW_COLUMNS, MAX_WINDOW_COLUMNS),
            rows: self.rows.clamp(MIN_WINDOW_ROWS, MAX_WINDOW_ROWS),
        }
    }

    /// Parses and validates user-entered column/row values.
    pub fn from_inputs(columns: &str, rows: &str) -> Option<Self> {
        let columns = columns.trim().parse::<usize>().ok()?;
        let rows = rows.trim().parse::<usize>().ok()?;
        if !(MIN_WINDOW_COLUMNS..=MAX_WINDOW_COLUMNS).contains(&columns)
            || !(MIN_WINDOW_ROWS..=MAX_WINDOW_ROWS).contains(&rows)
        {
            return None;
        }
        Some(Self { columns, rows })
    }
}

/// Fixed in-app chrome heights/widths used before actual layout is measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowChrome {
    pub titlebar_height: f32,
    pub statusbar_height: f32,
    pub dock_height: f32,
    pub pane_border: f32,
    pub horizontal_chrome: f32,
    pub grid_padding_x: f32,
    pub grid_padding_y: f32,
}

impl Default for WindowChrome {
    fn default() -> Self {
        Self {
            titlebar_height: 38.0,
            statusbar_height: 24.0,
            dock_height: 70.0,
            pane_border: 2.0,
            horizontal_chrome: 4.0,
            grid_padding_x: 8.0,
            grid_padding_y: 6.0,
        }
    }
}

/// Computes the logical window content size needed for `columns × rows` cells.
pub fn window_content_size_for_grid(
    columns: usize,
    rows: usize,
    metrics: CellMetrics,
    chrome: WindowChrome,
) -> (f32, f32) {
    let columns = columns.max(1) as f32;
    let rows = rows.max(1) as f32;
    let terminal_w = columns * metrics.cell_width + 2.0 * chrome.grid_padding_x;
    let terminal_h = rows * metrics.cell_height + 2.0 * chrome.grid_padding_y;
    let vertical_chrome =
        chrome.titlebar_height + chrome.statusbar_height + chrome.dock_height + chrome.pane_border;
    (
        terminal_w + chrome.horizontal_chrome,
        terminal_h + vertical_chrome,
    )
}

/// Callback used by the Settings tab to persist `[window]` changes into `config.toml`.
#[derive(Clone)]
pub struct WindowSettingsPersister {
    callback: Arc<dyn Fn(&WindowConfig) + Send + Sync>,
}

impl WindowSettingsPersister {
    /// Creates a persister from a callback invoked whenever window settings change.
    pub fn new(callback: Arc<dyn Fn(&WindowConfig) + Send + Sync>) -> Self {
        Self { callback }
    }

    /// Persists the given window configuration.
    pub fn persist(&self, window: &WindowConfig) {
        (self.callback)(window);
    }
}

impl fmt::Debug for WindowSettingsPersister {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WindowSettingsPersister")
            .finish_non_exhaustive()
    }
}

/// Clamps a desired window content size to display bounds and minimum window size.
pub fn clamp_window_content_size(
    width: f32,
    height: f32,
    max_width: Option<f32>,
    max_height: Option<f32>,
    min_width: f32,
    min_height: f32,
) -> (f32, f32) {
    let mut clamped_w = width.max(min_width);
    let mut clamped_h = height.max(min_height);
    if let Some(max_w) = max_width
        && max_w > 0.0
    {
        clamped_w = clamped_w.min((max_w - 24.0).max(min_width));
    }
    if let Some(max_h) = max_height
        && max_h > 0.0
    {
        clamped_h = clamped_h.min((max_h - 48.0).max(min_height));
    }
    (clamped_w, clamped_h)
}
