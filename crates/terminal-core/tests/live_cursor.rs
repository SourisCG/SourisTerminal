use souris_terminal_core::engine::{RioAdapter, TerminalEngine};

#[test]
fn absolute_cursor_snapshot_tracks_hidden_visibility_and_position() {
    let mut engine = RioAdapter::new(80, 10, 100);
    engine.advance(b"\x1b[?25l\x1b[2;3H");
    let cursor = engine.cursor_snapshot_absolute();
    assert!(!cursor.visible);
    assert_eq!(cursor.col, 2);
    assert_eq!(cursor.row, 1);
    engine.advance(b"\x1b[?25h");
    assert!(engine.cursor_snapshot_absolute().visible);
}
