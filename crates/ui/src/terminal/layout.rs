//! Pure-function terminal grid geometry calculations (viewport ↔ cells).

use crate::terminal::metrics::CellMetrics;

/// Viewport dimensions mapped to terminal columns and rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridDimensions {
    pub cols: usize,
    pub rows: usize,
}

impl GridDimensions {
    /// Computes terminal `(cols, rows)` from logical viewport pixels and cell metrics.
    ///
    /// Always clamps to a minimum of `1×1`.
    pub fn from_viewport(
        viewport_width: f32,
        viewport_height: f32,
        padding_x: f32,
        padding_y: f32,
        metrics: CellMetrics,
    ) -> Self {
        let usable_w = (viewport_width - padding_x * 2.0).max(0.0);
        let usable_h = (viewport_height - padding_y * 2.0).max(0.0);
        let cols = if metrics.cell_width > 0.0 {
            (usable_w / metrics.cell_width).floor() as usize
        } else {
            1
        };
        let rows = if metrics.cell_height > 0.0 {
            (usable_h / metrics.cell_height).floor() as usize
        } else {
            1
        };
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
        }
    }

    /// Converts a viewport-relative pointer coordinate `(x, y)` into clamped `(col, row)`.
    pub fn pixel_to_cell(
        self,
        local_x: f32,
        local_y: f32,
        padding_x: f32,
        padding_y: f32,
        metrics: CellMetrics,
    ) -> (usize, usize) {
        let x = (local_x - padding_x).max(0.0);
        let y = (local_y - padding_y).max(0.0);
        let col = if metrics.cell_width > 0.0 {
            ((x / metrics.cell_width).floor() as usize).min(self.cols.saturating_sub(1))
        } else {
            0
        };
        let row = if metrics.cell_height > 0.0 {
            ((y / metrics.cell_height).floor() as usize).min(self.rows.saturating_sub(1))
        } else {
            0
        };
        (col, row)
    }

    /// Returns total grid pixel size `(width_px, height_px)` rounded for XTWINOPS/PTY.
    pub fn pixel_size(self, metrics: CellMetrics) -> (u16, u16) {
        let w = (self.cols as f32 * metrics.cell_width)
            .round()
            .clamp(1.0, f32::from(u16::MAX)) as u16;
        let h = (self.rows as f32 * metrics.cell_height)
            .round()
            .clamp(1.0, f32::from(u16::MAX)) as u16;
        (w, h)
    }
}
