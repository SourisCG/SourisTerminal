//! Pure-Rust Unicode/grapheme line editor for SourisTerminal prompts.
//!
//! Completely decoupled from GPUI so all editing, undo/redo, kill ring,
//! Unicode cell wrapping, IME preedit, and Up/Down history navigation rules
//! can be exhaustively verified headlessly.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod commands;
pub mod cursor;
pub mod kill_ring;
pub mod selection;
pub mod session_history;
pub mod undo;
pub mod wrap;

use crate::buffer::TextBuffer;
use crate::cursor::Cursor;
use crate::kill_ring::KillRing;
use crate::selection::Selection;
use crate::session_history::{HistoryBrowseState, RecencyHistorySource, SessionHistory};
use crate::undo::{EditSnapshot, UndoStack};
use crate::wrap::{WrappedLine, cursor_visual_position, wrap_text_to_cells};

/// Direction for vertical navigation (Up/Down).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalDirection {
    Up,
    Down,
}

/// Outcome returned when handling Up/Down arrow keys in the prompt editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalKeyOutcome {
    /// Completion popup is open and took priority over history and cursor motion.
    PopupNavigated(VerticalDirection),
    /// Recalled a command from recency history (or restored empty buffer).
    HistoryNavigated,
    /// Moved cursor across lines inside a multiline buffer.
    CursorMovedLine,
    /// No action taken (e.g. non-empty single-line edited buffer, or history empty).
    NoOp,
}

/// Active IME preedit (composition) string displayed inline at the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImePreedit {
    pub text: String,
}

/// Pure-Rust prompt line editor state.
#[derive(Debug, Clone)]
pub struct LineEditor {
    pub(crate) buffer: TextBuffer,
    pub(crate) cursor: Cursor,
    pub(crate) selection: Option<Selection>,
    pub(crate) undo: UndoStack,
    pub(crate) kill_ring: KillRing,
    pub(crate) history_browse: HistoryBrowseState,
    pub(crate) session_history: SessionHistory,
    pub(crate) preedit: Option<ImePreedit>,
    pub(crate) last_action_was_yank: Option<(usize, usize)>,
}

impl Default for LineEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl LineEditor {
    /// Creates an empty prompt line editor.
    pub fn new() -> Self {
        Self {
            buffer: TextBuffer::new(),
            cursor: Cursor::default(),
            selection: None,
            undo: UndoStack::default(),
            kill_ring: KillRing::default(),
            history_browse: HistoryBrowseState::default(),
            session_history: SessionHistory::default(),
            preedit: None,
            last_action_was_yank: None,
        }
    }

    /// Returns the current buffer text.
    pub fn text(&self) -> &str {
        self.buffer.as_str()
    }

    /// Returns `true` if the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Returns the current cursor byte offset.
    pub fn cursor_offset(&self) -> usize {
        self.cursor.byte_offset
    }

    /// Returns the active selection, if any.
    pub const fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// Returns the currently selected text slice, if any.
    pub fn selected_text(&self) -> Option<&str> {
        let sel = self.selection?;
        if sel.is_empty() {
            return None;
        }
        let (start, end) = sel.range();
        Some(&self.buffer.as_str()[start..end])
    }

    /// Returns `true` when currently browsing an unmodified recalled history entry.
    pub const fn is_browsing_history(&self) -> bool {
        self.history_browse.is_browsing()
    }

    /// Returns the active IME composition preedit, if any.
    pub fn preedit(&self) -> Option<&str> {
        self.preedit.as_deref()
    }

    /// Sets or updates the active IME composition preedit string.
    pub fn set_preedit(&mut self, text: String) {
        if text.is_empty() {
            self.preedit = None;
        } else {
            self.preedit = Some(ImePreedit { text });
        }
    }

    /// Commits IME text into the buffer and clears any preedit state.
    pub fn commit_ime(&mut self, text: &str) {
        self.preedit = None;
        self.insert_str(text);
    }

    /// Clears the active IME preedit string.
    pub fn clear_preedit(&mut self) {
        self.preedit = None;
    }

    /// Returns a reference to the built-in in-memory session history.
    pub const fn session_history(&self) -> &SessionHistory {
        &self.session_history
    }

    /// Records a submitted command in the built-in session history.
    pub fn record_session_command(&mut self, command: &str) {
        self.session_history.record(command);
    }

    /// Inserts `text` at the cursor.
    pub fn insert_str(&mut self, text: &str) {
        commands::insert::insert_str(self, text);
    }

    /// Inserts a newline (`\n`) at the cursor.
    pub fn insert_newline(&mut self) {
        commands::insert::insert_newline(self);
    }

    /// Deletes selection or grapheme before cursor.
    pub fn backspace(&mut self) -> bool {
        commands::delete::backspace(self)
    }

    /// Deletes selection or grapheme after cursor.
    pub fn delete_forward(&mut self) -> bool {
        commands::delete::delete_forward(self)
    }

    /// Deletes word backward into kill ring.
    pub fn delete_word_backward(&mut self) -> bool {
        commands::delete::delete_word_backward(self)
    }

    /// Kills to end of current logical line into kill ring (`Ctrl+K`).
    pub fn kill_to_line_end(&mut self) -> bool {
        commands::delete::kill_to_line_end(self)
    }

    /// Kills to start of current logical line into kill ring (`Ctrl+U`).
    pub fn kill_to_line_start(&mut self) -> bool {
        commands::delete::kill_to_line_start(self)
    }

    /// Yanks the newest entry from the kill ring (`Ctrl+Y`).
    pub fn yank(&mut self) -> bool {
        commands::delete::yank(self)
    }

    /// Cycles the previous yank through older kill ring entries (`Alt+Y`).
    pub fn yank_pop(&mut self) -> bool {
        commands::delete::yank_pop(self)
    }

    /// Moves cursor left one grapheme.
    pub fn move_left(&mut self, extend_selection: bool) {
        commands::motion::move_left(self, extend_selection);
    }

    /// Moves cursor right one grapheme.
    pub fn move_right(&mut self, extend_selection: bool) {
        commands::motion::move_right(self, extend_selection);
    }

    /// Moves cursor left one word.
    pub fn move_word_left(&mut self, extend_selection: bool) {
        commands::motion::move_word_left(self, extend_selection);
    }

    /// Moves cursor right one word.
    pub fn move_word_right(&mut self, extend_selection: bool) {
        commands::motion::move_word_right(self, extend_selection);
    }

    /// Moves cursor to the start of the whole buffer.
    pub fn move_buffer_start(&mut self, extend_selection: bool) {
        commands::motion::move_buffer_start(self, extend_selection);
    }

    /// Moves cursor to the end of the whole buffer.
    pub fn move_buffer_end(&mut self, extend_selection: bool) {
        commands::motion::move_buffer_end(self, extend_selection);
    }

    /// Moves cursor to start of line.
    pub fn move_line_start(&mut self, extend_selection: bool) {
        commands::motion::move_line_start(self, extend_selection);
    }

    /// Moves cursor to end of line.
    pub fn move_line_end(&mut self, extend_selection: bool) {
        commands::motion::move_line_end(self, extend_selection);
    }

    /// Moves cursor vertically up one visual wrapped row.
    pub fn move_visual_up(&mut self, max_cols: usize, extend_selection: bool) -> bool {
        commands::motion::move_visual_up(self, max_cols, extend_selection)
    }

    /// Moves cursor vertically down one visual wrapped row.
    pub fn move_visual_down(&mut self, max_cols: usize, extend_selection: bool) -> bool {
        commands::motion::move_visual_down(self, max_cols, extend_selection)
    }

    /// Moves the cursor to `byte_offset`, optionally extending the active selection.
    pub fn place_cursor(&mut self, byte_offset: usize, extend_selection: bool) {
        let clamped = self.buffer.clamp_to_boundary(byte_offset);
        if extend_selection {
            let anchor = self
                .selection
                .map_or(self.cursor.byte_offset, |selection| selection.anchor);
            if anchor == clamped {
                self.selection = None;
            } else {
                self.selection = Some(Selection::new(anchor, clamped));
            }
        } else {
            self.selection = None;
        }
        self.cursor.byte_offset = clamped;
        self.last_action_was_yank = None;
    }

    /// Sets a selection between two byte offsets and places the cursor at the head.
    pub fn set_selection(&mut self, anchor: usize, head: usize) {
        let anchor = self.buffer.clamp_to_boundary(anchor);
        let head = self.buffer.clamp_to_boundary(head);
        self.cursor.byte_offset = head;
        self.selection = (anchor != head).then_some(Selection::new(anchor, head));
        self.last_action_was_yank = None;
    }

    /// Clears any active selection while keeping the cursor in place.
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// Selects the word containing `byte_offset` (double-click behavior).
    pub fn select_word_at(&mut self, byte_offset: usize) {
        let Some((start, end)) = selection::word_range_at(self.buffer.as_str(), byte_offset) else {
            self.place_cursor(byte_offset, false);
            return;
        };
        self.set_selection(start, end);
    }

    /// Selects the logical line containing `byte_offset` (triple-click behavior).
    pub fn select_line_at(&mut self, byte_offset: usize) {
        let clamped = self.buffer.clamp_to_boundary(byte_offset);
        let start = self.buffer.line_start(clamped);
        let end = self.buffer.line_end(clamped);
        if start == end {
            self.place_cursor(start, false);
        } else {
            self.set_selection(start, end);
        }
    }

    /// Maps a visual wrapped `(row, cell_col)` point to a byte offset in the buffer.
    pub fn hit_test_visual(&self, max_cols: usize, row: usize, cell_col: usize) -> usize {
        let text = self.buffer.as_str();
        let wrapped = wrap::wrap_text_to_cells(text, max_cols.max(1), 0);
        wrap::byte_offset_at_visual_point(text, &wrapped, row, cell_col, 0)
    }

    /// Cuts the active selection and returns the removed text.
    pub fn cut_selection(&mut self) -> Option<String> {
        let selection = self.selection?;
        if selection.is_empty() {
            return None;
        }
        let (start, end) = selection.range();
        let removed = self.buffer.as_str()[start..end].to_owned();
        self.push_undo_snapshot();
        self.cancel_history_browsing();
        self.delete_selection_inner();
        self.kill_ring.push(removed.clone());
        self.last_action_was_yank = None;
        Some(removed)
    }

    /// Deletes from the cursor forward to the next word boundary into the kill ring.
    pub fn delete_word_forward(&mut self) -> bool {
        commands::delete::delete_word_forward(self)
    }

    /// Selects the entire prompt buffer.
    pub fn select_all(&mut self) {
        let len = self.buffer.len_bytes();
        if len == 0 {
            self.selection = None;
            self.cursor.byte_offset = 0;
        } else {
            self.selection = Some(Selection::new(0, len));
            self.cursor.byte_offset = len;
        }
        self.last_action_was_yank = None;
    }

    /// Replaces the current buffer text with `text` and moves cursor to the end
    /// (used when accepting a completion candidate).
    pub fn replace_all(&mut self, text: &str) {
        self.push_undo_snapshot();
        self.cancel_history_browsing();
        self.buffer.set_text(text);
        self.cursor.byte_offset = self.buffer.len_bytes();
        self.selection = None;
        self.last_action_was_yank = None;
    }

    /// Replaces byte range `start..end` with `replacement` (used for token-level completion).
    pub fn replace_range(&mut self, start: usize, end: usize, replacement: &str) {
        self.push_undo_snapshot();
        self.cancel_history_browsing();
        self.selection = None;
        let s = self.buffer.clamp_to_boundary(start);
        let e = self.buffer.clamp_to_boundary(end);
        self.buffer.remove_range(s, e);
        let new_cursor = self.buffer.insert_str(s, replacement);
        self.cursor.byte_offset = new_cursor;
        self.last_action_was_yank = None;
    }

    /// Undoes the last edit operation.
    pub fn undo(&mut self) -> bool {
        let current = self.current_snapshot();
        let Some(prev) = self.undo.undo(current) else {
            return false;
        };
        self.cancel_history_browsing();
        self.buffer.set_text(prev.text);
        self.cursor.byte_offset = self.buffer.clamp_to_boundary(prev.cursor);
        self.selection = None;
        self.last_action_was_yank = None;
        true
    }

    /// Redoes the last undone edit operation.
    pub fn redo(&mut self) -> bool {
        let current = self.current_snapshot();
        let Some(next) = self.undo.redo(current) else {
            return false;
        };
        self.cancel_history_browsing();
        self.buffer.set_text(next.text);
        self.cursor.byte_offset = self.buffer.clamp_to_boundary(next.cursor);
        self.selection = None;
        self.last_action_was_yank = None;
        true
    }

    /// Handles **Up** / **Down** arrow keys with exact shell-history + popup + multiline semantics:
    ///
    /// 1. If `popup_open` is `true`, the completion popup always wins (`PopupNavigated`).
    /// 2. If the buffer is empty OR currently browsing an unmodified recalled history entry:
    ///    - `Up` loads the previous command in recency order (`last_used_at` DESC, deduplicated).
    ///    - `Down` loads the next newer command, or restores the empty buffer past the newest.
    /// 3. Otherwise (user typed text manually or edited a recalled entry):
    ///    - In multiline input, moves cursor vertically between lines (`CursorMovedLine`).
    ///    - In single-line input, does nothing (`NoOp`).
    ///
    /// Pass `external_history: Some(source)` when persistent history is enabled, or `None`
    /// to automatically fall back to the built-in in-memory `SessionHistory`.
    pub fn handle_vertical_key(
        &mut self,
        direction: VerticalDirection,
        popup_open: bool,
        external_history: Option<&dyn RecencyHistorySource>,
    ) -> VerticalKeyOutcome {
        self.handle_vertical_key_with_cols(direction, popup_open, external_history, None, false)
    }

    /// Handles Up/Down with optional visual-wrap columns and selection extension.
    pub fn handle_vertical_key_with_cols(
        &mut self,
        direction: VerticalDirection,
        popup_open: bool,
        external_history: Option<&dyn RecencyHistorySource>,
        wrap_cols: Option<usize>,
        extend_selection: bool,
    ) -> VerticalKeyOutcome {
        if popup_open {
            return VerticalKeyOutcome::PopupNavigated(direction);
        }

        let eligible_for_history = self.buffer.is_empty() || self.history_browse.is_browsing();
        if eligible_for_history {
            match direction {
                VerticalDirection::Up => {
                    let recalled = match external_history {
                        Some(src) => self.history_browse.step_older(src),
                        None => self.history_browse.step_older(&self.session_history),
                    };
                    if let Some(cmd) = recalled {
                        self.buffer.set_text(cmd);
                        self.cursor.byte_offset = self.buffer.len_bytes();
                        self.selection = None;
                        self.last_action_was_yank = None;
                        return VerticalKeyOutcome::HistoryNavigated;
                    }
                    return VerticalKeyOutcome::NoOp;
                }
                VerticalDirection::Down => {
                    if let Some(step) = self.history_browse.step_newer() {
                        match step {
                            Some(cmd) => self.buffer.set_text(cmd),
                            None => self.buffer.clear(),
                        }
                        self.cursor.byte_offset = self.buffer.len_bytes();
                        self.selection = None;
                        self.last_action_was_yank = None;
                        return VerticalKeyOutcome::HistoryNavigated;
                    }
                    return VerticalKeyOutcome::NoOp;
                }
            }
        }

        // User typed manually or edited a recalled entry -> never navigate history.
        let moved = if let Some(cols) = wrap_cols {
            match direction {
                VerticalDirection::Up => self.move_visual_up(cols, extend_selection),
                VerticalDirection::Down => self.move_visual_down(cols, extend_selection),
            }
        } else if self.buffer.is_multiline() {
            match direction {
                VerticalDirection::Up => commands::motion::move_line_up(self, extend_selection),
                VerticalDirection::Down => commands::motion::move_line_down(self, extend_selection),
            }
        } else {
            false
        };
        if moved {
            VerticalKeyOutcome::CursorMovedLine
        } else {
            VerticalKeyOutcome::NoOp
        }
    }

    /// Consumes and returns the current command text on submission, recording it into
    /// session history and resetting the prompt buffer, cursor, undo stack, and browsing state.
    pub fn take_submission(&mut self) -> String {
        let cmd = self.buffer.as_str().to_owned();
        if !cmd.trim().is_empty() {
            self.session_history.record(&cmd);
        }
        self.clear();
        cmd
    }

    /// Clears the current prompt buffer, selection, undo stack, IME preedit, and browsing state.
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.cursor.byte_offset = 0;
        self.selection = None;
        self.undo.clear();
        self.history_browse.reset();
        self.preedit = None;
        self.last_action_was_yank = None;
    }

    /// Wraps the current buffer (including any active IME preedit) to terminal columns.
    pub fn wrap_lines(&self, max_cols: usize, first_line_indent: usize) -> Vec<WrappedLine> {
        let composed = self.display_text_with_preedit();
        wrap_text_to_cells(&composed, max_cols, first_line_indent)
    }

    /// Computes the visual `(row, col)` of the cursor after wrapping to `max_cols`.
    pub fn visual_cursor(&self, max_cols: usize, first_line_indent: usize) -> (usize, usize) {
        let composed = self.display_text_with_preedit();
        let preedit_len = self.preedit.as_ref().map_or(0, |p| p.text.len());
        let wrapped = wrap_text_to_cells(&composed, max_cols, first_line_indent);
        cursor_visual_position(
            &composed,
            self.cursor.byte_offset + preedit_len,
            &wrapped,
            first_line_indent,
        )
    }

    /// Returns display text with any active IME preedit spliced at the cursor position.
    pub fn display_text_with_preedit(&self) -> String {
        let Some(pre) = &self.preedit else {
            return self.buffer.as_str().to_owned();
        };
        let mut out = String::with_capacity(self.buffer.len_bytes() + pre.text.len());
        let idx = self.buffer.clamp_to_boundary(self.cursor.byte_offset);
        out.push_str(&self.buffer.as_str()[..idx]);
        out.push_str(&pre.text);
        out.push_str(&self.buffer.as_str()[idx..]);
        out
    }

    pub(crate) fn has_nonempty_selection(&self) -> bool {
        self.selection.is_some_and(|s| !s.is_empty())
    }

    pub(crate) fn delete_selection_inner(&mut self) -> bool {
        let Some(sel) = self.selection.take() else {
            return false;
        };
        if sel.is_empty() {
            return false;
        }
        let (start, end) = sel.range();
        self.buffer.remove_range(start, end);
        self.cursor.byte_offset = start;
        true
    }

    pub(crate) fn push_undo_snapshot(&mut self) {
        let snap = self.current_snapshot();
        self.undo.push(snap);
    }

    pub(crate) fn cancel_history_browsing(&mut self) {
        self.history_browse.reset();
    }

    fn current_snapshot(&self) -> EditSnapshot {
        EditSnapshot {
            text: self.buffer.as_str().to_owned(),
            cursor: self.cursor.byte_offset,
        }
    }
}

impl std::ops::Deref for ImePreedit {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.text
    }
}
