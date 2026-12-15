//! Pure terminal grid layout calculations (expanded in Phases 2 & 4).

/// Viewport dimensions mapped to terminal columns and rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridDimensions {
    pub cols: usize,
    pub rows: usize,
}
