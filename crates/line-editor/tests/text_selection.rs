use souris_line_editor::wrap::{
    byte_offset_at_visual_point, byte_range_for_cell_cols, cell_col_for_byte_offset, display_width,
    wrap_text_to_cells,
};
use souris_line_editor::{LineEditor, VerticalDirection, VerticalKeyOutcome};

#[test]
fn visual_hit_testing_handles_ascii_cjk_and_wrapped_rows() {
    let text = "abcdefghij";
    let wrapped = wrap_text_to_cells(text, 6, 0);
    assert_eq!(byte_offset_at_visual_point(text, &wrapped, 0, 0, 0), 0);
    assert_eq!(byte_offset_at_visual_point(text, &wrapped, 0, 3, 0), 3);
    assert_eq!(byte_offset_at_visual_point(text, &wrapped, 1, 0, 0), 6);
    assert_eq!(byte_offset_at_visual_point(text, &wrapped, 1, 4, 0), 10);
    assert_eq!(byte_offset_at_visual_point(text, &wrapped, 9, 0, 0), 6);

    let cjk = "你好世界";
    let wrapped = wrap_text_to_cells(cjk, 5, 0);
    assert_eq!(byte_offset_at_visual_point(cjk, &wrapped, 0, 0, 0), 0);
    assert_eq!(byte_offset_at_visual_point(cjk, &wrapped, 0, 1, 0), 3);
    assert_eq!(byte_offset_at_visual_point(cjk, &wrapped, 0, 2, 0), 3);
    assert_eq!(byte_offset_at_visual_point(cjk, &wrapped, 1, 1, 0), 9);

    assert_eq!(cell_col_for_byte_offset(cjk, 3), 2);
    assert_eq!(byte_range_for_cell_cols(cjk, 0, 1), 0..3);
    assert_eq!(byte_range_for_cell_cols(cjk, 2, 3), 3..6);
    assert_eq!(display_width("a你b"), 4);
}

#[test]
fn selection_api_supports_select_all_word_line_and_cut() {
    let mut ed = LineEditor::new();
    ed.insert_str("git commit -m hi");
    ed.select_all();
    assert_eq!(ed.selected_text(), Some("git commit -m hi"));
    assert_eq!(ed.cursor_offset(), ed.text().len());

    ed.select_word_at(5);
    assert_eq!(ed.selected_text(), Some("commit"));
    ed.place_cursor(2, true);
    assert_eq!(ed.selected_text(), Some("t "));
    ed.place_cursor(1, false);
    assert_eq!(ed.selected_text(), None);

    ed.select_word_at(0);
    assert_eq!(ed.cut_selection().as_deref(), Some("git"));
    assert_eq!(ed.text(), " commit -m hi");
    assert_eq!(ed.cursor_offset(), 0);

    ed.insert_str("one\ntwo\nthree");
    ed.select_line_at(ed.text().find("two").unwrap() + 1);
    assert_eq!(ed.selected_text(), Some("two"));
    ed.select_all();
    ed.delete_word_forward();
    assert!(ed.is_empty());

    ed.insert_str("alpha beta gamma");
    ed.place_cursor(5, false);
    ed.delete_word_forward();
    assert_eq!(ed.text(), "alpha gamma");
    ed.delete_word_backward();
    assert_eq!(ed.text(), " gamma");
}

#[test]
fn visual_up_down_navigates_wrapped_rows_and_extends_with_shift() {
    let mut ed = LineEditor::new();
    ed.insert_str("abcdefghij");
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Up, false, None, Some(6), false),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.cursor_offset(), 4);
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Down, false, None, Some(6), false),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.cursor_offset(), 10);

    ed.place_cursor(0, false);
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Down, false, None, Some(6), true),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.selected_text(), Some("abcdef"));

    let mut ed = LineEditor::new();
    ed.insert_str("line1\nline2");
    ed.place_cursor(6, false);
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Up, false, None, Some(80), true),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.selected_text(), Some("line1\n"));
}

#[test]
fn visual_navigation_does_not_override_history_from_empty_prompt() {
    let mut ed = LineEditor::new();
    ed.record_session_command("echo server");
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Up, false, None, Some(6), false),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "echo server");
    assert_eq!(
        ed.handle_vertical_key_with_cols(VerticalDirection::Up, true, None, Some(6), false),
        VerticalKeyOutcome::PopupNavigated(VerticalDirection::Up)
    );
}
