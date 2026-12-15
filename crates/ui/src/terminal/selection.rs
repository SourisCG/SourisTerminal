//! Grid text selection model and plain-text extraction.

use souris_terminal_core::engine::GridSnapshot;

/// Grid coordinate `(col, row)` in viewport space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GridPoint {
    pub row: usize,
    pub col: usize,
}

/// Active rectangular/linear text selection on the visible terminal grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSelection {
    pub anchor: GridPoint,
    pub head: GridPoint,
}

impl GridSelection {
    /// Starts a new selection at `(col, row)`.
    pub const fn start(col: usize, row: usize) -> Self {
        let p = GridPoint { row, col };
        Self { anchor: p, head: p }
    }

    /// Updates the moving endpoint of the selection.
    pub fn extend_to(&mut self, col: usize, row: usize) {
        self.head = GridPoint { row, col };
    }

    /// Returns `(start, end)` ordered top-to-bottom, left-to-right.
    pub fn ordered(self) -> (GridPoint, GridPoint) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// Returns `true` if cell `(col, row)` falls within the selection range.
    pub fn contains(self, col: usize, row: usize) -> bool {
        let (start, end) = self.ordered();
        let p = GridPoint { row, col };
        p >= start && p <= end
    }

    /// Extracts selected text from `snapshot` with trimmed trailing spaces per row.
    pub fn extract_text(self, snapshot: &GridSnapshot) -> String {
        let (start, end) = self.ordered();
        let mut lines = Vec::new();
        for row_idx in start.row..=end.row {
            let Some(row) = snapshot.lines.get(row_idx) else {
                continue;
            };
            let col_start = if row_idx == start.row { start.col } else { 0 };
            let col_end = if row_idx == end.row {
                end.col.min(row.cells.len().saturating_sub(1))
            } else {
                row.cells.len().saturating_sub(1)
            };
            if col_start > col_end || row.cells.is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut buf = String::new();
            for cell in &row.cells[col_start..=col_end] {
                if cell.wide_spacer {
                    continue;
                }
                buf.push(cell.ch);
                for &zw in &cell.zerowidth {
                    buf.push(zw);
                }
            }
            lines.push(buf.trim_end().to_owned());
        }
        lines.join("\n")
    }

    /// Selects the word containing `(col, row)` in `snapshot` (double-click behavior).
    pub fn select_word(snapshot: &GridSnapshot, col: usize, row: usize) -> Option<Self> {
        let line = snapshot.lines.get(row)?;
        if col >= line.cells.len() {
            return None;
        }
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~');
        let target_is_word = is_word(line.cells[col].ch);
        let mut left = col;
        while left > 0 && is_word(line.cells[left - 1].ch) == target_is_word {
            left -= 1;
        }
        let mut right = col;
        while right + 1 < line.cells.len() && is_word(line.cells[right + 1].ch) == target_is_word {
            right += 1;
        }
        Some(Self {
            anchor: GridPoint { row, col: left },
            head: GridPoint { row, col: right },
        })
    }

    /// Selects the entire row (triple-click behavior).
    pub fn select_line(snapshot: &GridSnapshot, row: usize) -> Option<Self> {
        let line = snapshot.lines.get(row)?;
        if line.cells.is_empty() {
            return None;
        }
        Some(Self {
            anchor: GridPoint { row, col: 0 },
            head: GridPoint {
                row,
                col: line.cells.len() - 1,
            },
        })
    }
}
