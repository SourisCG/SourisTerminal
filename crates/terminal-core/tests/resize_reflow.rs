use souris_terminal_core::engine::{RioAdapter, TerminalEngine};

#[test]
fn reflows_wrapped_lines_when_resizing_viewport() {
    let mut engine = RioAdapter::new(20, 6, 100);
    engine.advance(b"0123456789abcdefghij\r\n");
    let wide = engine.snapshot();
    assert_eq!(wide.row_text(0).as_deref(), Some("0123456789abcdefghij"));

    // Shrink width to 10 cols -> the 20-char line reflows into two 10-col rows.
    engine.resize(10, 6);
    let narrow = engine.snapshot();
    assert_eq!(narrow.cols, 10);
    if narrow.history_size > 0 {
        engine.scroll_display(narrow.history_size as i32);
        let scrolled = engine.snapshot();
        assert_eq!(scrolled.row_text(0).as_deref(), Some("0123456789"));
        assert_eq!(scrolled.row_text(1).as_deref(), Some("abcdefghij"));
        engine.scroll_to_bottom();
    } else {
        assert_eq!(narrow.row_text(0).as_deref(), Some("0123456789"));
        assert_eq!(narrow.row_text(1).as_deref(), Some("abcdefghij"));
    }

    // Expand back to 20 cols -> line unwraps cleanly back into a single row
    // (either visible or at the top of scrollback).
    engine.resize(20, 6);
    let restored = engine.snapshot();
    if restored.history_size > 0 {
        engine.scroll_display(restored.history_size as i32);
    }
    let full_view = engine.snapshot();
    let lines: Vec<String> = (0..full_view.rows)
        .filter_map(|r| full_view.row_text(r))
        .collect();
    assert!(
        lines.iter().any(|line| line == "0123456789abcdefghij"),
        "expected re-joined 20-col line after expanding, got lines={lines:?}"
    );
}

#[test]
fn alt_screen_preserves_primary_buffer_across_resize_and_sync_output() {
    let mut engine = RioAdapter::new(40, 10, 100);
    engine.advance(b"PRIMARY_CONTENT\r\n");

    // Enter alt-screen, home cursor (standard TUI sequence), and begin DEC 2026 sync output.
    engine.advance(b"\x1b[?1049h\x1b[H\x1b[?2026hALT_SCREEN_TUI");
    assert!(engine.is_alt_screen());
    assert!(engine.is_synchronized_output());

    // End DEC 2026 synchronized output.
    engine.advance(b"\x1b[?2026l");
    assert!(!engine.is_synchronized_output());

    // Resize width on alt-screen.
    engine.resize(30, 10);
    let alt_snap = engine.snapshot();
    assert!(alt_snap.modes.alt_screen);
    assert_eq!(alt_snap.cols, 30);
    assert_eq!(alt_snap.rows, 10);
    assert_eq!(alt_snap.row_text(0).as_deref(), Some("ALT_SCREEN_TUI"));

    // Shrink height on alt-screen without producing NUL characters.
    engine.resize(30, 8);
    let shrunk = engine.snapshot();
    assert_eq!(shrunk.rows, 8);
    for r in 0..shrunk.rows {
        let text = shrunk.row_text(r).unwrap();
        assert!(!text.contains('\0'), "row {r} contained NUL byte");
    }

    // Leave alt-screen -> primary content is intact.
    engine.advance(b"\x1b[?1049l");
    assert!(!engine.is_alt_screen());
    let back = engine.snapshot();
    assert!(
        (0..back.rows)
            .filter_map(|r| back.row_text(r))
            .any(|line| line.contains("PRIMARY_CONTENT")),
        "primary buffer content must survive alt-screen resize"
    );
}
