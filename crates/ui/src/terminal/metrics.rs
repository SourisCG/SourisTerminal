//! Terminal cell metrics derived from font size, line height, DPI scale factor, and zoom.

/// Minimum zoom multiplier (50%).
pub const MIN_ZOOM: f32 = 0.5;
/// Maximum zoom multiplier (300%).
pub const MAX_ZOOM: f32 = 3.0;
/// Single zoom step increment (10%).
pub const ZOOM_STEP: f32 = 0.1;

/// Computed terminal cell dimensions in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub font_size: f32,
    pub cell_width: f32,
    pub cell_height: f32,
    pub baseline_offset: f32,
    pub scale_factor: f32,
    pub zoom: f32,
}

impl CellMetrics {
    /// Computes pixel-snapped cell metrics from base font size, aspect advance ratio,
    /// line-height multiplier, monitor DPI scale factor, and zoom level.
    pub fn compute(
        base_font_size: f32,
        advance_ratio: f32,
        line_height_multiplier: f32,
        scale_factor: f32,
        zoom: f32,
    ) -> Self {
        let clamped_zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let safe_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let font_size = (base_font_size.clamp(6.0, 72.0) * clamped_zoom).clamp(6.0, 96.0);
        // Snap cell dimensions to whole device pixels to keep glyph edges crisp on high-DPI displays.
        let raw_w = (font_size * advance_ratio.clamp(0.4, 1.2)).max(4.0);
        let raw_h = (font_size * line_height_multiplier.clamp(1.0, 2.0)).max(8.0);
        let cell_width = (raw_w * safe_scale).round().max(1.0) / safe_scale;
        let cell_height = (raw_h * safe_scale).round().max(1.0) / safe_scale;
        let baseline_offset = (cell_height * 0.8).min(cell_height);

        Self {
            font_size,
            cell_width,
            cell_height,
            baseline_offset,
            scale_factor: safe_scale,
            zoom: clamped_zoom,
        }
    }

    /// Computes cell metrics from a measured glyph advance (`measured_width`) and
    /// line height (`measured_height`) returned by GPUI's `TextSystem`.
    pub fn from_measured(
        font_size: f32,
        measured_width: f32,
        measured_height: f32,
        scale_factor: f32,
        zoom: f32,
    ) -> Self {
        let safe_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let cell_width = (measured_width.max(4.0) * safe_scale).round().max(1.0) / safe_scale;
        let cell_height = (measured_height.max(8.0) * safe_scale).round().max(1.0) / safe_scale;
        Self {
            font_size,
            cell_width,
            cell_height,
            baseline_offset: cell_height * 0.8,
            scale_factor: safe_scale,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
        }
    }

    /// Zoom percentage rounded to the nearest integer (e.g. `100`, `120`).
    pub fn zoom_percent(self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }
}

/// Minimum horizontal scale used when fitting block output without wrapping.
pub const MIN_BLOCK_OUTPUT_SCALE: f32 = 0.35;

/// Computes the horizontal scale factor that fits `natural_cols` terminal cells
/// into `available_width` logical pixels without reflowing lines.
pub fn compute_block_output_scale(
    base_cell_width: f32,
    natural_cols: usize,
    available_width: f32,
) -> f32 {
    if base_cell_width <= 0.0 || natural_cols == 0 || available_width <= 0.0 {
        return 1.0;
    }
    let natural_width = natural_cols as f32 * base_cell_width;
    (available_width / natural_width).clamp(MIN_BLOCK_OUTPUT_SCALE, 1.0)
}

/// Returns cell metrics scaled uniformly for block-output rendering.
pub fn scale_cell_metrics(base: CellMetrics, scale: f32) -> CellMetrics {
    let scale = scale.clamp(MIN_BLOCK_OUTPUT_SCALE, 1.0);
    CellMetrics {
        font_size: (base.font_size * scale).max(4.0),
        cell_width: (base.cell_width * scale).max(1.0),
        cell_height: (base.cell_height * scale).max(2.0),
        baseline_offset: base.baseline_offset * scale,
        scale_factor: base.scale_factor,
        zoom: base.zoom,
    }
}

/// Keeps block-stream logical columns stable: they grow with the viewport or
/// existing captured blocks but never shrink when the window narrows.
pub fn stabilize_logical_cols(
    current: Option<usize>,
    fit_cols: usize,
    max_block_cols: usize,
) -> usize {
    let base = fit_cols.max(max_block_cols).max(1);
    current.map_or(base, |existing| existing.max(base))
}
