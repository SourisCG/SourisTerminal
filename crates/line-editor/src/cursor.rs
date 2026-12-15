//! Cursor byte/column tracking (expanded in Phase 3).

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub byte_offset: usize,
}
