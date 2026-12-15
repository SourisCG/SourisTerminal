//! Selection range inside the line editor buffer.

/// Active text selection defined by anchor and moving head byte offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    /// Creates a selection spanning `anchor` to `head`.
    pub const fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    /// Returns `(start, end)` ordered so `start <= end`.
    pub const fn range(self) -> (usize, usize) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Returns `true` when the selection covers zero bytes.
    pub const fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}
