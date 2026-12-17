//! Grapheme, word, line, and multiline vertical cursor motion operations.

use unicode_segmentation::UnicodeSegmentation;

use crate::LineEditor;
use crate::selection::Selection;
use crate::wrap::{byte_offset_at_visual_point, cursor_visual_position, wrap_text_to_cells};

/// Moves cursor one grapheme cluster left.
pub fn move_left(editor: &mut LineEditor, extend_selection: bool) {
    let target = if !extend_selection && editor.has_nonempty_selection() {
        editor.selection.unwrap().range().0
    } else {
        editor
            .buffer
            .prev_grapheme_boundary(editor.cursor.byte_offset)
    };
    move_to(editor, target, extend_selection);
}

/// Moves cursor one grapheme cluster right.
pub fn move_right(editor: &mut LineEditor, extend_selection: bool) {
    let target = if !extend_selection && editor.has_nonempty_selection() {
        editor.selection.unwrap().range().1
    } else {
        editor
            .buffer
            .next_grapheme_boundary(editor.cursor.byte_offset)
    };
    move_to(editor, target, extend_selection);
}

/// Moves cursor to the previous word boundary.
pub fn move_word_left(editor: &mut LineEditor, extend_selection: bool) {
    let target = editor.buffer.prev_word_boundary(editor.cursor.byte_offset);
    move_to(editor, target, extend_selection);
}

/// Moves cursor to the next word boundary.
pub fn move_word_right(editor: &mut LineEditor, extend_selection: bool) {
    let target = editor.buffer.next_word_boundary(editor.cursor.byte_offset);
    move_to(editor, target, extend_selection);
}

/// Moves cursor to the start of the current logical line (`Home` / `Ctrl+A`).
pub fn move_line_start(editor: &mut LineEditor, extend_selection: bool) {
    let target = editor.buffer.line_start(editor.cursor.byte_offset);
    move_to(editor, target, extend_selection);
}

/// Moves cursor to the end of the current logical line (`End` / `Ctrl+E`).
pub fn move_line_end(editor: &mut LineEditor, extend_selection: bool) {
    let target = editor.buffer.line_end(editor.cursor.byte_offset);
    move_to(editor, target, extend_selection);
}

/// Moves cursor up one logical line in a multiline buffer, preserving column where possible.
///
/// Returns `true` if the cursor moved to a previous line.
pub fn move_line_up(editor: &mut LineEditor, extend_selection: bool) -> bool {
    let cur_start = editor.buffer.line_start(editor.cursor.byte_offset);
    if cur_start == 0 {
        return false;
    }
    let (_, col) = editor.buffer.line_and_col(editor.cursor.byte_offset);
    let prev_end = cur_start - 1; // byte index of '\n'
    let prev_start = editor.buffer.line_start(prev_end);
    let target = byte_offset_for_grapheme_col(&editor.buffer.as_str()[prev_start..prev_end], col)
        + prev_start;
    move_to(editor, target, extend_selection);
    true
}

/// Moves cursor down one logical line in a multiline buffer, preserving column where possible.
///
/// Returns `true` if the cursor moved to a subsequent line.
pub fn move_line_down(editor: &mut LineEditor, extend_selection: bool) -> bool {
    let cur_end = editor.buffer.line_end(editor.cursor.byte_offset);
    if cur_end >= editor.buffer.len_bytes() {
        return false;
    }
    let (_, col) = editor.buffer.line_and_col(editor.cursor.byte_offset);
    let next_start = cur_end + 1;
    let next_end = editor.buffer.line_end(next_start);
    let target = byte_offset_for_grapheme_col(&editor.buffer.as_str()[next_start..next_end], col)
        + next_start;
    move_to(editor, target, extend_selection);
    true
}

fn byte_offset_for_grapheme_col(line: &str, col: usize) -> usize {
    for (idx, (byte_off, _)) in line.grapheme_indices(true).enumerate() {
        if idx == col {
            return byte_off;
        }
    }
    line.len()
}

fn move_to(editor: &mut LineEditor, target: usize, extend_selection: bool) {
    let clamped = editor.buffer.clamp_to_boundary(target);
    if extend_selection {
        let anchor = editor
            .selection
            .map_or(editor.cursor.byte_offset, |s| s.anchor);
        editor.selection = Some(Selection::new(anchor, clamped));
    } else {
        editor.selection = None;
    }
    editor.cursor.byte_offset = clamped;
    editor.last_action_was_yank = None;
}

/// Moves cursor up one visual wrapped row, preserving the visual column when possible.
pub fn move_visual_up(editor: &mut LineEditor, max_cols: usize, extend_selection: bool) -> bool {
    let text = editor.buffer.as_str();
    let wrapped = wrap_text_to_cells(text, max_cols.max(1), 0);
    let (row, col) = cursor_visual_position(text, editor.cursor.byte_offset, &wrapped, 0);
    if row == 0 {
        return false;
    }
    let target = byte_offset_at_visual_point(text, &wrapped, row - 1, col, 0);
    move_to(editor, target, extend_selection);
    true
}

/// Moves cursor down one visual wrapped row, preserving the visual column when possible.
pub fn move_visual_down(editor: &mut LineEditor, max_cols: usize, extend_selection: bool) -> bool {
    let text = editor.buffer.as_str();
    let wrapped = wrap_text_to_cells(text, max_cols.max(1), 0);
    let (row, col) = cursor_visual_position(text, editor.cursor.byte_offset, &wrapped, 0);
    if row + 1 >= wrapped.len() {
        return false;
    }
    let target = byte_offset_at_visual_point(text, &wrapped, row + 1, col, 0);
    move_to(editor, target, extend_selection);
    true
}

/// Moves cursor to the start of the buffer.
pub fn move_buffer_start(editor: &mut LineEditor, extend_selection: bool) {
    move_to(editor, 0, extend_selection);
}

/// Moves cursor to the end of the buffer.
pub fn move_buffer_end(editor: &mut LineEditor, extend_selection: bool) {
    let end = editor.buffer.len_bytes();
    move_to(editor, end, extend_selection);
}
