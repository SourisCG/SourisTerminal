//! Cursor position tracking inside [`crate::buffer::TextBuffer`].

/// Byte-offset cursor clamped to valid grapheme cluster boundaries.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cursor {
    pub byte_offset: usize,
}

impl Cursor {
    /// Creates a cursor at `byte_offset`.
    pub const fn new(byte_offset: usize) -> Self {
        Self { byte_offset }
    }
}
