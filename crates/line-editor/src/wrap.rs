//! Terminal cell-width wrapping for Unicode text (ASCII, CJK wide, emoji, combining marks).

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Single visually wrapped row produced by [`wrap_text_to_cells`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedLine {
    pub text: String,
    pub byte_start: usize,
    pub byte_end: usize,
    pub cell_width: usize,
}

/// Computes the terminal display cell width of a UTF-8 string (grapheme-aware).
pub fn display_width(text: &str) -> usize {
    text.graphemes(true).map(grapheme_cell_width).sum()
}

/// Computes the terminal display cell width of a single Unicode grapheme cluster.
pub fn grapheme_cell_width(grapheme: &str) -> usize {
    if grapheme == "\t" {
        return 4;
    }
    if grapheme == "\n" || grapheme == "\r" {
        return 0;
    }
    // ZWJ sequences and emoji presentation clusters generally occupy 2 terminal cells.
    if grapheme.contains('\u{200d}') || grapheme.contains('\u{fe0f}') {
        return 2;
    }
    UnicodeWidthStr::width(grapheme)
}

/// Wraps `text` to fit within `max_cols` terminal cells per row, with an optional
/// `first_line_indent` (e.g., width of an inline prompt on row 0).
pub fn wrap_text_to_cells(
    text: &str,
    max_cols: usize,
    first_line_indent: usize,
) -> Vec<WrappedLine> {
    let limit = max_cols.max(1);
    let mut rows = Vec::new();
    let mut cur_text = String::new();
    let mut cur_start = 0usize;
    let mut cur_width = first_line_indent.min(limit.saturating_sub(1));

    for (byte_idx, g) in text.grapheme_indices(true) {
        if g == "\n" {
            rows.push(WrappedLine {
                text: std::mem::take(&mut cur_text),
                byte_start: cur_start,
                byte_end: byte_idx,
                cell_width: cur_width,
            });
            cur_start = byte_idx + g.len();
            cur_width = 0;
            continue;
        }

        let gw = grapheme_cell_width(g);
        if cur_width + gw > limit && !cur_text.is_empty() {
            rows.push(WrappedLine {
                text: std::mem::take(&mut cur_text),
                byte_start: cur_start,
                byte_end: byte_idx,
                cell_width: cur_width,
            });
            cur_start = byte_idx;
            cur_width = 0;
        }

        cur_text.push_str(g);
        cur_width += gw;
    }

    rows.push(WrappedLine {
        text: cur_text,
        byte_start: cur_start,
        byte_end: text.len(),
        cell_width: cur_width,
    });

    rows
}

/// Maps a byte offset inside `text` to its visual `(row, cell_col)` within `wrapped`.
pub fn cursor_visual_position(
    text: &str,
    byte_offset: usize,
    wrapped: &[WrappedLine],
    first_line_indent: usize,
) -> (usize, usize) {
    let target = byte_offset.min(text.len());
    for (row_idx, line) in wrapped.iter().enumerate() {
        if target >= line.byte_start && target <= line.byte_end {
            let prefix = &text[line.byte_start..target];
            let indent = if row_idx == 0 { first_line_indent } else { 0 };
            return (row_idx, indent + display_width(prefix));
        }
    }
    let last_idx = wrapped.len().saturating_sub(1);
    let last_w = wrapped.last().map_or(0, |l| l.cell_width);
    (last_idx, last_w)
}
