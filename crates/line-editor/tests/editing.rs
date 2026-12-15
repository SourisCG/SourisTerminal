use souris_line_editor::LineEditor;

#[test]
fn inserts_deletes_moves_by_grapheme_and_word_and_handles_selection_and_ime() {
    let mut ed = LineEditor::new();
    ed.insert_str("git commit -m \"hi\"");
    assert_eq!(ed.text(), "git commit -m \"hi\"");
    assert_eq!(ed.cursor_offset(), ed.text().len());

    // Word motion & word deletion.
    ed.move_word_left(false);
    ed.move_word_left(false);
    assert!(ed.cursor_offset() < ed.text().len());

    ed.move_line_start(false);
    assert_eq!(ed.cursor_offset(), 0);
    ed.move_word_right(true);
    assert_eq!(ed.selected_text(), Some("git"));

    // Typing replaces active selection.
    ed.insert_str("cargo");
    assert_eq!(ed.text(), "cargo commit -m \"hi\"");

    // IME preedit splicing and commit.
    ed.move_line_end(false);
    ed.set_preedit("日本語".to_owned());
    assert_eq!(ed.preedit(), Some("日本語"));
    assert_eq!(
        ed.display_text_with_preedit(),
        "cargo commit -m \"hi\"日本語"
    );
    ed.commit_ime("テスト");
    assert_eq!(ed.preedit(), None);
    assert_eq!(ed.text(), "cargo commit -m \"hi\"テスト");

    // Backspace removes full grapheme cluster (including combining accents or ZWJ emoji).
    ed.clear();
    ed.insert_str("a\u{0301}👨‍👩‍👧‍👦b");
    assert!(ed.backspace());
    assert_eq!(ed.text(), "a\u{0301}👨‍👩‍👧‍👦");
    assert!(ed.backspace());
    assert_eq!(ed.text(), "a\u{0301}");
    assert!(ed.backspace());
    assert_eq!(ed.text(), "");
}

#[test]
fn select_all_and_delete_forward_and_replace_range() {
    let mut ed = LineEditor::new();
    ed.insert_str("echo foo bar");
    ed.move_line_start(false);
    assert!(ed.delete_forward());
    assert_eq!(ed.text(), "cho foo bar");

    ed.replace_range(0, 3, "echo");
    assert_eq!(ed.text(), "echo foo bar");

    ed.select_all();
    assert_eq!(ed.selected_text(), Some("echo foo bar"));
    assert!(ed.backspace());
    assert!(ed.is_empty());
}
