//! Selection range inside the line editor buffer.

use unicode_segmentation::UnicodeSegmentation;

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

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | '~')
}

/// Returns the word range around `byte_idx` using terminal-style word boundaries.
pub fn word_range_at(text: &str, byte_idx: usize) -> Option<(usize, usize)> {
    if text.is_empty() {
        return None;
    }
    let mut idx = byte_idx.min(text.len());
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    let mut spans = Vec::new();
    for (off, g) in text.grapheme_indices(true) {
        spans.push((
            off,
            off + g.len(),
            g.chars().next().is_some_and(is_word_char),
        ));
    }
    let mut target = if idx >= text.len() {
        spans.len().saturating_sub(1)
    } else {
        let mut found = 0;
        for (i, &(start, _, _)) in spans.iter().enumerate() {
            if idx >= start {
                found = i;
            }
        }
        found
    };
    if spans.is_empty() {
        return None;
    }
    target = target.min(spans.len() - 1);
    let category = spans[target].2;
    let mut left = target;
    while left > 0 && spans[left - 1].2 == category {
        left -= 1;
    }
    let mut right = target;
    while right + 1 < spans.len() && spans[right + 1].2 == category {
        right += 1;
    }
    let start = spans[left].0;
    let end = spans[right].1;
    Some((start, end))
}
