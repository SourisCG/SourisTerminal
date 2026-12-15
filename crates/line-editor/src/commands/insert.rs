//! Text insertion and clipboard paste operations on [`crate::LineEditor`].

use crate::LineEditor;

/// Inserts UTF-8 text at the cursor, replacing any active selection and
/// terminating any active history browsing session.
pub fn insert_str(editor: &mut LineEditor, text: &str) {
    if text.is_empty() {
        return;
    }
    editor.push_undo_snapshot();
    editor.cancel_history_browsing();
    editor.delete_selection_inner();
    let new_offset = editor.buffer.insert_str(editor.cursor.byte_offset, text);
    editor.cursor.byte_offset = new_offset;
    editor.last_action_was_yank = None;
}

/// Inserts a literal newline into the prompt buffer for multiline editing.
pub fn insert_newline(editor: &mut LineEditor) {
    insert_str(editor, "\n");
}
