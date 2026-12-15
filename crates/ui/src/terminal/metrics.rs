//! Cell metrics derived from font size, scale factor, and zoom (expanded in Phases 2 & 4).

/// Computed terminal cell dimensions in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub cell_width: f32,
    pub cell_height: f32,
    pub scale_factor: f32,
}
