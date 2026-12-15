use souris_line_editor::LineEditor;

#[test]
fn kill_to_end_kill_to_start_yank_and_yank_pop_cycle() {
    let mut ed = LineEditor::new();
    ed.insert_str("alpha beta gamma");
    ed.move_word_left(false);
    assert!(ed.kill_to_line_end());
    assert_eq!(ed.text(), "alpha beta ");

    ed.move_line_start(false);
    ed.move_word_right(false);
    assert!(ed.kill_to_line_start());
    assert_eq!(ed.text(), " beta ");

    ed.move_line_end(false);
    assert!(ed.yank());
    assert_eq!(ed.text(), " beta alpha");

    // Alt+Y cycles previous kill ("gamma").
    assert!(ed.yank_pop());
    assert_eq!(ed.text(), " beta gamma");
}
