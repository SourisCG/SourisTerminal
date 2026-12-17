//! Pure cell-row reflow used to make captured block output responsive to width changes.

use crate::engine::snapshot::{CellSnapshot, CellStyleSnapshot};

/// Reflows captured terminal rows to fit `cols` columns, preserving styles,
/// wide characters, combining marks, and explicit empty lines.
pub fn reflow_cell_rows(rows: &[Vec<CellSnapshot>], cols: usize) -> Vec<Vec<CellSnapshot>> {
    let cols = cols.max(1);
    let mut out = Vec::new();
    for row in rows {
        let mut end = row.len();
        while end > 0 && is_trimmable_blank(&row[end - 1]) {
            end -= 1;
        }
        if end == 0 {
            out.push(Vec::new());
            continue;
        }
        let mut current: Vec<CellSnapshot> = Vec::new();
        let mut width = 0usize;
        for cell in &row[..end] {
            if cell.wide_spacer {
                continue;
            }
            let cell_width = if cell.wide { 2 } else { 1 };
            if width > 0 && width + cell_width > cols {
                out.push(std::mem::take(&mut current));
                width = 0;
            }
            current.push(cell.clone());
            width += cell_width;
        }
        out.push(current);
    }
    if out.is_empty() {
        out.push(Vec::new());
    }
    out
}

fn is_trimmable_blank(cell: &CellSnapshot) -> bool {
    cell.wide_spacer
        || (cell.ch == ' '
            && cell.zerowidth.is_empty()
            && cell.style == CellStyleSnapshot::default()
            && !cell.wide
            && cell.hyperlink.is_none())
}

/// Returns the widest visible content column across `rows`, trimming trailing
/// default-styled blanks while preserving colored backgrounds and wide glyphs.
pub fn natural_content_cols(rows: &[Vec<CellSnapshot>]) -> usize {
    let mut max_cols = 0usize;
    for row in rows {
        let mut last = 0usize;
        for (idx, cell) in row.iter().enumerate() {
            if cell.wide_spacer {
                continue;
            }
            let visible = cell.ch != ' '
                || !cell.zerowidth.is_empty()
                || cell.style != CellStyleSnapshot::default()
                || cell.hyperlink.is_some();
            if visible {
                last = idx + usize::from(cell.wide) + 1;
            }
        }
        max_cols = max_cols.max(last);
    }
    max_cols
}
