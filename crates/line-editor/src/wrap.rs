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

/// Returns grapheme byte spans and display cell widths for `text`.
pub fn grapheme_spans(text: &str) -> Vec<(usize, usize, usize)> {
    text.grapheme_indices(true)
        .map(|(start, grapheme)| (start, start + grapheme.len(), grapheme_cell_width(grapheme)))
        .collect()
}

/// Maps a visual cell column to the nearest grapheme byte boundary in `text`.
pub fn byte_offset_for_cell_col(text: &str, cell_col: usize) -> usize {
    if cell_col == 0 {
        return 0;
    }
    let mut col = 0usize;
    for (start, end, width) in grapheme_spans(text) {
        if cell_col < col + width {
            let half = width.div_ceil(2);
            return if cell_col.saturating_sub(col) >= half {
                end
            } else {
                start
            };
        }
        col += width;
    }
    text.len()
}

/// Maps a byte offset into `text` to its visual cell column.
pub fn cell_col_for_byte_offset(text: &str, byte_offset: usize) -> usize {
    let target = byte_offset.min(text.len());
    let mut col = 0usize;
    for (start, end, width) in grapheme_spans(text) {
        if target <= start {
            return col;
        }
        if target < end {
            return col;
        }
        col += width;
    }
    col
}

/// Returns the byte range covering the display cells `start_col..=end_col`.
pub fn byte_range_for_cell_cols(
    text: &str,
    start_col: usize,
    end_col: usize,
) -> std::ops::Range<usize> {
    let spans = grapheme_spans(text);
    if spans.is_empty() {
        return 0..0;
    }
    let mut col = 0usize;
    let mut start_byte = text.len();
    let mut end_byte = 0usize;
    for (start, end, width) in spans {
        let next_col = col + width;
        if next_col > start_col && col <= end_col {
            start_byte = start_byte.min(start);
            end_byte = end_byte.max(end);
        }
        col = next_col;
    }
    if start_byte > end_byte {
        0..0
    } else {
        start_byte..end_byte
    }
}

/// Maps a visual `(row, cell_col)` point inside wrapped lines to a byte offset in `text`.
pub fn byte_offset_at_visual_point(
    text: &str,
    wrapped: &[WrappedLine],
    row: usize,
    cell_col: usize,
    first_line_indent: usize,
) -> usize {
    if wrapped.is_empty() {
        return 0;
    }
    let idx = row.min(wrapped.len().saturating_sub(1));
    let line = &wrapped[idx];
    let indent = if idx == 0 { first_line_indent } else { 0 };
    let line_start = line.byte_start.min(text.len());
    let line_end = line.byte_end.min(text.len());
    if cell_col <= indent || line_start >= line_end {
        return line_start;
    }
    let mut col = indent;
    let line_text = &text[line_start..line_end];
    for (offset, grapheme) in line_text.grapheme_indices(true) {
        let width = grapheme_cell_width(grapheme);
        if cell_col < col + width {
            let half = width.div_ceil(2);
            return if cell_col.saturating_sub(col) >= half {
                line_start + offset + grapheme.len()
            } else {
                line_start + offset
            };
        }
        col += width;
    }
    line_end
}
