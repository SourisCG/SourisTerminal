//! Grapheme-aware UTF-8 text buffer (expanded in Phase 3).

/// Minimal UTF-8 text buffer placeholder.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TextBuffer {
    content: String,
}

impl TextBuffer {
    pub fn as_str(&self) -> &str {
        &self.content
    }
}
