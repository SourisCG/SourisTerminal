//! Deletion and Emacs kill/yank operations on [`crate::LineEditor`].

use crate::LineEditor;

/// Deletes active selection or the single grapheme cluster before the cursor.
pub fn backspace(editor: &mut LineEditor) -> bool {
    if editor.has_nonempty_selection() {
        editor.push_undo_snapshot();
        editor.cancel_history_browsing();
        editor.delete_selection_inner();
        editor.last_action_was_yank = None;
        return true;
    }
    if editor.cursor.byte_offset == 0 {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    let prev = editor
        .buffer
        .prev_grapheme_boundary(editor.cursor.byte_offset);
    editor.buffer.remove_range(prev, editor.cursor.byte_offset);
    editor.cursor.byte_offset = prev;
    editor.last_action_was_yank = None;
    true
}

/// Deletes active selection or the single grapheme cluster after the cursor.
pub fn delete_forward(editor: &mut LineEditor) -> bool {
    if editor.has_nonempty_selection() {
        editor.push_undo_snapshot();
        editor.cancel_history_browsing();
        editor.delete_selection_inner();
        editor.last_action_was_yank = None;
        return true;
    }
    if editor.cursor.byte_offset >= editor.buffer.len_bytes() {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    let next = editor
        .buffer
        .next_grapheme_boundary(editor.cursor.byte_offset);
    editor.buffer.remove_range(editor.cursor.byte_offset, next);
    editor.last_action_was_yank = None;
    true
}

/// Deletes from the cursor backward to the previous word boundary and saves to the kill ring.
pub fn delete_word_backward(editor: &mut LineEditor) -> bool {
    if editor.has_nonempty_selection() {
        editor.push_undo_snapshot();
        editor.cancel_history_browsing();
        editor.delete_selection_inner();
        editor.last_action_was_yank = None;
        return true;
    }
    let start = editor.buffer.prev_word_boundary(editor.cursor.byte_offset);
    if start == editor.cursor.byte_offset {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.selection = None;
    let removed = editor.buffer.remove_range(start, editor.cursor.byte_offset);
    editor.cursor.byte_offset = start;
    editor.kill_ring.push(removed);
    editor.last_action_was_yank = None;
    true
}

/// Deletes from the cursor forward to the next word boundary and saves to the kill ring.
pub fn delete_word_forward(editor: &mut LineEditor) -> bool {
    if editor.has_nonempty_selection() {
        editor.push_undo_snapshot();
        editor.cancel_history_browsing();
        editor.delete_selection_inner();
        editor.last_action_was_yank = None;
        return true;
    }
    let end = editor.buffer.next_word_boundary(editor.cursor.byte_offset);
    if end <= editor.cursor.byte_offset {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.selection = None;
    let removed = editor.buffer.remove_range(editor.cursor.byte_offset, end);
    editor.kill_ring.push(removed);
    editor.last_action_was_yank = None;
    true
}

/// Kills text from cursor to the end of the current logical line (`Ctrl+K`) into the kill ring.
pub fn kill_to_line_end(editor: &mut LineEditor) -> bool {
    let end = editor.buffer.line_end(editor.cursor.byte_offset);
    let kill_end = if end == editor.cursor.byte_offset && end < editor.buffer.len_bytes() {
        // At end of a line followed by '\n': kill the newline itself.
        end + 1
    } else {
        end
    };
    if kill_end <= editor.cursor.byte_offset {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.selection = None;
    let removed = editor
        .buffer
        .remove_range(editor.cursor.byte_offset, kill_end);
    editor.kill_ring.push(removed);
    editor.last_action_was_yank = None;
    true
}

/// Kills text from the start of the current logical line to the cursor (`Ctrl+U`) into the kill ring.
pub fn kill_to_line_start(editor: &mut LineEditor) -> bool {
    let start = editor.buffer.line_start(editor.cursor.byte_offset);
    if start >= editor.cursor.byte_offset {
        return false;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.selection = None;
    let removed = editor.buffer.remove_range(start, editor.cursor.byte_offset);
    editor.cursor.byte_offset = start;
    editor.kill_ring.push(removed);
    editor.last_action_was_yank = None;
    true
}

/// Inserts the most recent entry from the kill ring (`Ctrl+Y`).
pub fn yank(editor: &mut LineEditor) -> bool {
    let Some(text) = editor.kill_ring.yank().map(ToOwned::to_owned) else {
        return false;
    };
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.delete_selection_inner();
    let start = editor.cursor.byte_offset;
    let end = editor.buffer.insert_str(start, &text);
    editor.cursor.byte_offset = end;
    editor.last_action_was_yank = Some((start, end));
    true
}

/// Replaces the immediately preceding yank with the next older kill ring entry (`Alt+Y`).
pub fn yank_pop(editor: &mut LineEditor) -> bool {
    let Some((start, end)) = editor.last_action_was_yank else {
        return false;
    };
    let Some(text) = editor.kill_ring.yank_pop().map(ToOwned::to_owned) else {
        return false;
    };
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.buffer.remove_range(start, end);
    let new_end = editor.buffer.insert_str(start, &text);
    editor.cursor.byte_offset = new_end;
    editor.last_action_was_yank = Some((start, new_end));
    true
}
