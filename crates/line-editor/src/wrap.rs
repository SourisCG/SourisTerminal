//! Terminal cell-width wrapping helpers (expanded in Phase 3).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedLine {
    pub text: String,
    pub cell_width: usize,
}
