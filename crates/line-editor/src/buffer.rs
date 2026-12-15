//! Grapheme-aware UTF-8 text buffer for the custom prompt line editor.

use unicode_segmentation::UnicodeSegmentation;

/// UTF-8 string buffer with Unicode grapheme-cluster navigation helpers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TextBuffer {
    content: String,
}

impl TextBuffer {
    /// Creates an empty text buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a text buffer initialized with `text`.
    pub fn from_text(text: impl Into<String>) -> Self {
        Self {
            content: text.into(),
        }
    }

    /// Returns the buffer text as a string slice.
    pub fn as_str(&self) -> &str {
        &self.content
    }

    /// Returns the buffer length in UTF-8 bytes.
    pub fn len_bytes(&self) -> usize {
        self.content.len()
    }

    /// Returns `true` when the buffer contains no characters.
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// Returns `true` when the buffer contains at least one newline character.
    pub fn is_multiline(&self) -> bool {
        self.content.contains('\n')
    }

    /// Replaces the entire buffer contents.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.content = text.into();
    }

    /// Clears all text in the buffer.
    pub fn clear(&mut self) {
        self.content.clear();
    }

    /// Inserts `text` at valid UTF-8 byte index `byte_idx` and returns the new byte offset.
    pub fn insert_str(&mut self, byte_idx: usize, text: &str) -> usize {
        let clamped = self.clamp_to_boundary(byte_idx);
        self.content.insert_str(clamped, text);
        clamped + text.len()
    }

    /// Removes byte range `start..end` (clamped to char boundaries) and returns the removed text.
    pub fn remove_range(&mut self, start: usize, end: usize) -> String {
        let s = self.clamp_to_boundary(start);
        let e = self.clamp_to_boundary(end);
        if s >= e {
            return String::new();
        }
        self.content.drain(s..e).collect()
    }

    /// Clamps `byte_idx` downward to the nearest valid UTF-8 character boundary.
    pub fn clamp_to_boundary(&self, byte_idx: usize) -> usize {
        let mut idx = byte_idx.min(self.content.len());
        while idx > 0 && !self.content.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    }

    /// Returns the byte offset of the previous grapheme cluster before `byte_idx`.
    pub fn prev_grapheme_boundary(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        if idx == 0 {
            return 0;
        }
        let mut last = 0;
        for (offset, _) in self.content[..idx].grapheme_indices(true) {
            last = offset;
        }
        last
    }

    /// Returns the byte offset of the next grapheme cluster after `byte_idx`.
    pub fn next_grapheme_boundary(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        if idx >= self.content.len() {
            return self.content.len();
        }
        if let Some(g) = self.content[idx..].graphemes(true).next() {
            idx + g.len()
        } else {
            self.content.len()
        }
    }

    /// Returns the start byte offset of the logical line containing `byte_idx`.
    pub fn line_start(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        self.content[..idx].rfind('\n').map_or(0, |nl| nl + 1)
    }

    /// Returns the end byte offset (before `\n` or EOF) of the logical line containing `byte_idx`.
    pub fn line_end(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        self.content[idx..]
            .find('\n')
            .map_or(self.content.len(), |rel| idx + rel)
    }

    /// Returns `(line_index, column_graphemes)` for `byte_idx`.
    pub fn line_and_col(&self, byte_idx: usize) -> (usize, usize) {
        let idx = self.clamp_to_boundary(byte_idx);
        let prefix = &self.content[..idx];
        let line_idx = prefix.bytes().filter(|&b| b == b'\n').count();
        let line_start = self.line_start(idx);
        let col = self.content[line_start..idx].graphemes(true).count();
        (line_idx, col)
    }

    /// Returns the previous word boundary before `byte_idx`.
    pub fn prev_word_boundary(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        let graphemes: Vec<(usize, &str)> = self.content[..idx].grapheme_indices(true).collect();
        let mut i = graphemes.len();
        while i > 0 && is_whitespace_grapheme(graphemes[i - 1].1) {
            i -= 1;
        }
        if i == 0 {
            return 0;
        }
        let target_word = is_word_grapheme(graphemes[i - 1].1);
        while i > 0
            && !is_whitespace_grapheme(graphemes[i - 1].1)
            && is_word_grapheme(graphemes[i - 1].1) == target_word
        {
            i -= 1;
        }
        graphemes.get(i).map_or(0, |(off, _)| *off)
    }

    /// Returns the next word boundary after `byte_idx`.
    pub fn next_word_boundary(&self, byte_idx: usize) -> usize {
        let idx = self.clamp_to_boundary(byte_idx);
        let tail = &self.content[idx..];
        let graphemes: Vec<(usize, &str)> = tail.grapheme_indices(true).collect();
        let mut i = 0;
        while i < graphemes.len() && is_whitespace_grapheme(graphemes[i].1) {
            i += 1;
        }
        if i >= graphemes.len() {
            return self.content.len();
        }
        let target_word = is_word_grapheme(graphemes[i].1);
        while i < graphemes.len()
            && !is_whitespace_grapheme(graphemes[i].1)
            && is_word_grapheme(graphemes[i].1) == target_word
        {
            i += 1;
        }
        graphemes
            .get(i)
            .map_or(self.content.len(), |(off, _)| idx + *off)
    }
}

fn is_whitespace_grapheme(g: &str) -> bool {
    g.chars().all(char::is_whitespace)
}

fn is_word_grapheme(g: &str) -> bool {
    g.chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}
