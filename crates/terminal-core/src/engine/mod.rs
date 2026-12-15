//! Terminal engine abstraction and snapshot types.

pub mod rio_adapter;
pub mod snapshot;

pub use rio_adapter::RioAdapter;
pub use snapshot::{
    CellSnapshot, CellStyleSnapshot, ColorSpec, CursorShapeKind, CursorSnapshot, GridSnapshot,
    RowSnapshot, TerminalModesSnapshot, UnderlineStyleKind,
};

/// Platform- and engine-agnostic terminal emulation trait.
///
/// Isolates the UI and session layers from the concrete VT backend (`rio-vt`)
/// so the underlying engine can be swapped without modifying UI code.
pub trait TerminalEngine: Send {
    /// Feeds raw PTY output bytes into the VT state machine.
    fn advance(&mut self, bytes: &[u8]);

    /// Resizes the terminal viewport in columns and rows, triggering reflow.
    fn resize(&mut self, cols: usize, rows: usize);

    /// Resizes the terminal viewport with explicit cell pixel dimensions (for XTWINOPS).
    fn resize_with_pixels(&mut self, cols: usize, rows: usize, width_px: u16, height_px: u16) {
        let _ = (width_px, height_px);
        self.resize(cols, rows);
    }

    /// Returns the current viewport dimensions `(cols, rows)`.
    fn dimensions(&self) -> (usize, usize);

    /// Captures a snapshot of the visible grid, styles, cursor, and active modes.
    fn snapshot(&mut self) -> GridSnapshot;

    /// Drains any pending replies that must be written back to the PTY
    /// (DA1/DA2, DSR/CPR, DECRQM, XTWINOPS, OSC 4/10/11/12, kitty keyboard query).
    fn drain_pty_replies(&mut self) -> Vec<Vec<u8>>;

    /// Returns the current sanitized terminal title if set.
    fn title(&self) -> Option<&str>;

    /// Returns the current working directory reported via OSC 7, if any.
    fn cwd(&self) -> Option<&str>;

    /// Returns `true` when the alternate screen buffer is active.
    fn is_alt_screen(&self) -> bool;

    /// Returns `true` when synchronized output (DEC 2026) is currently open.
    fn is_synchronized_output(&self) -> bool;

    /// Checks and clears expired DEC 2026 synchronized output timeouts so hung apps
    /// never freeze screen updates indefinitely. Returns `true` if a timeout fired.
    fn expire_sync_output_if_needed(&mut self) -> bool {
        false
    }

    /// Scrolls the viewport by `delta` lines (positive = up into scrollback).
    fn scroll_display(&mut self, delta: i32);

    /// Scrolls the viewport back to the live bottom line.
    fn scroll_to_bottom(&mut self);

    /// Clears retained scrollback history.
    fn clear_history(&mut self);

    /// Returns the current display scroll offset from the bottom.
    fn display_offset(&self) -> usize;

    /// Returns the total number of scrollback history lines currently retained.
    fn history_size(&self) -> usize;
}
