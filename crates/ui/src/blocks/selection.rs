//! Multi-block stream text selection model and plain-text extraction.

use souris_line_editor::wrap::{byte_range_for_cell_cols, display_width, grapheme_spans};
use souris_terminal_core::blocks::{BlockId, CommandBlock};
use souris_terminal_core::engine::CellSnapshot;

/// Kind of selectable line within a command block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamLineKind {
    /// Highlighted command line shown in the block header row.
    Command,
    /// One captured output row index.
    OutputRow(usize),
}

/// Stable identifier for a selectable line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamLineKey {
    pub block_id: BlockId,
    pub kind: StreamLineKind,
}

/// Selection endpoint inside the flattened multi-block stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamPoint {
    pub block_id: BlockId,
    pub kind: StreamLineKind,
    pub col: usize,
}

impl StreamPoint {
    pub const fn key(self) -> StreamLineKey {
        StreamLineKey {
            block_id: self.block_id,
            kind: self.kind,
        }
    }
}

/// Active selection spanning one or more command blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSelection {
    pub anchor: StreamPoint,
    pub head: StreamPoint,
}

impl StreamSelection {
    pub const fn start(point: StreamPoint) -> Self {
        Self {
            anchor: point,
            head: point,
        }
    }

    pub const fn new(anchor: StreamPoint, head: StreamPoint) -> Self {
        Self { anchor, head }
    }
}

/// Returns the command text as displayed in the block header row.
pub fn command_display_text(block: &CommandBlock, max_cmd_chars: usize) -> String {
    if max_cmd_chars == 0 {
        return String::new();
    }
    let count = block.command.chars().count();
    if count <= max_cmd_chars {
        return block.command.clone();
    }
    let mut out: String = block
        .command
        .chars()
        .take(max_cmd_chars.saturating_sub(1))
        .collect();
    out.push('…');
    out
}

/// Flattens visible selectable lines of all blocks in display order.
pub fn line_keys(blocks: &[CommandBlock]) -> Vec<StreamLineKey> {
    let mut keys = Vec::new();
    for block in blocks {
        keys.push(StreamLineKey {
            block_id: block.id,
            kind: StreamLineKind::Command,
        });
        if !block.collapsed {
            for row in 0..block.output_rows.len() {
                keys.push(StreamLineKey {
                    block_id: block.id,
                    kind: StreamLineKind::OutputRow(row),
                });
            }
        }
    }
    keys
}

/// Returns the selectable cell width of `key`, if it is currently visible.
pub fn line_cell_len(
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
    key: StreamLineKey,
) -> Option<usize> {
    let block = blocks.iter().find(|b| b.id == key.block_id)?;
    match key.kind {
        StreamLineKind::Command => Some(display_width(&command_display_text(block, max_cmd_chars))),
        StreamLineKind::OutputRow(row) => {
            if block.collapsed {
                None
            } else {
                block.output_rows.get(row).map(Vec::len)
            }
        }
    }
}

/// Extracts cells `start_col..=end_col` from one line, trimming trailing whitespace.
pub fn extract_line_cols(
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
    key: StreamLineKey,
    start_col: usize,
    end_col: usize,
) -> Option<String> {
    let block = blocks.iter().find(|b| b.id == key.block_id)?;
    match key.kind {
        StreamLineKind::Command => {
            let text = command_display_text(block, max_cmd_chars);
            let range = byte_range_for_cell_cols(&text, start_col, end_col);
            Some(text[range].trim_end().to_owned())
        }
        StreamLineKind::OutputRow(row) => {
            if block.collapsed {
                return None;
            }
            let cells = block.output_rows.get(row)?;
            if cells.is_empty() {
                return Some(String::new());
            }
            let start = start_col.min(cells.len().saturating_sub(1));
            let end = end_col.min(cells.len().saturating_sub(1));
            if start > end {
                return Some(String::new());
            }
            let mut buf = String::new();
            for cell in &cells[start..=end] {
                if cell.wide_spacer {
                    continue;
                }
                buf.push(cell.ch);
                for &zw in &cell.zerowidth {
                    buf.push(zw);
                }
            }
            Some(buf.trim_end().to_owned())
        }
    }
}

fn point_order(keys: &[StreamLineKey], point: StreamPoint) -> Option<(usize, StreamPoint)> {
    keys.iter()
        .position(|key| *key == point.key())
        .map(|index| (index, point))
}

/// Orders selection endpoints top-to-bottom, left-to-right.
pub fn ordered_points(
    selection: StreamSelection,
    keys: &[StreamLineKey],
) -> Option<(usize, StreamPoint, usize, StreamPoint)> {
    let (ai, a) = point_order(keys, selection.anchor)?;
    let (hi, h) = point_order(keys, selection.head)?;
    if ai < hi || (ai == hi && a.col <= h.col) {
        Some((ai, a, hi, h))
    } else {
        Some((hi, h, ai, a))
    }
}

/// Returns `true` when both endpoints still point to visible lines.
pub fn selection_is_valid(selection: StreamSelection, keys: &[StreamLineKey]) -> bool {
    ordered_points(selection, keys).is_some()
}

/// Returns the raw inclusive column interval selected on `key` (end may be `usize::MAX`).
pub fn selected_cols_for_key(
    selection: StreamSelection,
    keys: &[StreamLineKey],
    key: StreamLineKey,
) -> Option<(usize, usize)> {
    let (start_idx, start, end_idx, end) = ordered_points(selection, keys)?;
    let idx = keys.iter().position(|candidate| *candidate == key)?;
    if idx < start_idx || idx > end_idx {
        return None;
    }
    if start_idx == end_idx {
        Some((start.col, end.col))
    } else if idx == start_idx {
        Some((start.col, usize::MAX))
    } else if idx == end_idx {
        Some((0, end.col))
    } else {
        Some((0, usize::MAX))
    }
}

/// Extracts plain text for a selection spanning any number of blocks.
pub fn extract_text(
    selection: StreamSelection,
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
) -> String {
    let keys = line_keys(blocks);
    let Some((start_idx, start, end_idx, end)) = ordered_points(selection, &keys) else {
        return String::new();
    };
    let mut lines = Vec::new();
    for (idx, key) in keys
        .iter()
        .enumerate()
        .take(end_idx.saturating_add(1))
        .skip(start_idx)
    {
        let key = *key;
        let (start_col, end_col) = if start_idx == end_idx {
            (start.col, end.col)
        } else if idx == start_idx {
            (start.col, usize::MAX)
        } else if idx == end_idx {
            (0, end.col)
        } else {
            (0, usize::MAX)
        };
        if let Some(line) = extract_line_cols(blocks, max_cmd_chars, key, start_col, end_col) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | '~')
}

fn select_word_in_cells(
    cells: &[CellSnapshot],
    col: usize,
    key: StreamLineKey,
) -> Option<StreamSelection> {
    if cells.is_empty() {
        return None;
    }
    let col = col.min(cells.len() - 1);
    let target_is_word = is_word_char(cells[col].ch);
    let mut left = col;
    while left > 0 && is_word_char(cells[left - 1].ch) == target_is_word {
        left -= 1;
    }
    let mut right = col;
    while right + 1 < cells.len() && is_word_char(cells[right + 1].ch) == target_is_word {
        right += 1;
    }
    Some(StreamSelection::new(
        StreamPoint {
            block_id: key.block_id,
            kind: key.kind,
            col: left,
        },
        StreamPoint {
            block_id: key.block_id,
            kind: key.kind,
            col: right,
        },
    ))
}

/// Selects the word under a stream point (double-click behavior).
pub fn select_word_at(
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
    point: StreamPoint,
) -> Option<StreamSelection> {
    let block = blocks.iter().find(|b| b.id == point.block_id)?;
    match point.kind {
        StreamLineKind::Command => {
            let text = command_display_text(block, max_cmd_chars);
            if text.is_empty() {
                return None;
            }
            let spans = grapheme_spans(&text);
            let mut col = 0usize;
            let mut target = spans.len().saturating_sub(1);
            for (i, &(_, _, width)) in spans.iter().enumerate() {
                if point.col < col + width {
                    target = i;
                    break;
                }
                col += width;
            }
            let category = text[spans[target].0..spans[target].1]
                .chars()
                .next()
                .is_some_and(is_word_char);
            let mut left = target;
            while left > 0 {
                let start = spans[left - 1].0;
                let end = spans[left - 1].1;
                let prev_cat = text[start..end].chars().next().is_some_and(is_word_char);
                if prev_cat != category {
                    break;
                }
                left -= 1;
            }
            let mut right = target;
            while right + 1 < spans.len() {
                let start = spans[right + 1].0;
                let end = spans[right + 1].1;
                let next_cat = text[start..end].chars().next().is_some_and(is_word_char);
                if next_cat != category {
                    break;
                }
                right += 1;
            }
            let start_col: usize = spans[..left].iter().map(|s| s.2).sum();
            let end_col = spans[..=right]
                .iter()
                .map(|s| s.2)
                .sum::<usize>()
                .saturating_sub(1);
            Some(StreamSelection::new(
                StreamPoint {
                    block_id: point.block_id,
                    kind: point.kind,
                    col: start_col,
                },
                StreamPoint {
                    block_id: point.block_id,
                    kind: point.kind,
                    col: end_col,
                },
            ))
        }
        StreamLineKind::OutputRow(row) => {
            if block.collapsed {
                return None;
            }
            let cells = block.output_rows.get(row)?;
            select_word_in_cells(cells, point.col, point.key())
        }
    }
}

/// Selects the whole logical line under a stream point (triple-click behavior).
pub fn select_line_at(
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
    point: StreamPoint,
) -> Option<StreamSelection> {
    let len = line_cell_len(blocks, max_cmd_chars, point.key())?;
    let head_col = len.saturating_sub(1);
    Some(StreamSelection::new(
        StreamPoint {
            block_id: point.block_id,
            kind: point.kind,
            col: 0,
        },
        StreamPoint {
            block_id: point.block_id,
            kind: point.kind,
            col: head_col,
        },
    ))
}
