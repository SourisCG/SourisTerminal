use souris_line_editor::LineEditor;

#[test]
fn local_undo_and_redo_preserve_text_and_cursor_positions() {
    let mut ed = LineEditor::new();
    ed.insert_str("echo ");
    ed.insert_str("hello");
    ed.insert_str(" world");
    assert_eq!(ed.text(), "echo hello world");

    assert!(ed.undo());
    assert_eq!(ed.text(), "echo hello");
    assert_eq!(ed.cursor_offset(), 10);

    assert!(ed.undo());
    assert_eq!(ed.text(), "echo ");
    assert_eq!(ed.cursor_offset(), 5);

    assert!(ed.redo());
    assert_eq!(ed.text(), "echo hello");

    // New edit after undo clears redo stack.
    ed.insert_str("!");
    assert_eq!(ed.text(), "echo hello!");
    assert!(!ed.redo());

    assert!(ed.undo());
    assert_eq!(ed.text(), "echo hello");
}
