//! Inline ghost-text suffix calculation for the prompt composer.

use souris_completion::CompletionCandidate;

/// Computes the inline ghost-text suffix to display after the cursor.
///
/// Ghost text is only shown when the cursor is at the end of a non-empty buffer
/// and the active candidate extends the current line literally.
pub fn compute_ghost_text(
    buffer_text: &str,
    cursor_byte: usize,
    active_candidate: Option<&CompletionCandidate>,
) -> Option<String> {
    if buffer_text.is_empty() || cursor_byte != buffer_text.len() {
        return None;
    }
    active_candidate?.ghost_suffix(buffer_text)
}
