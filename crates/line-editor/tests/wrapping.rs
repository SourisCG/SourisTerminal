use souris_line_editor::LineEditor;
use souris_line_editor::wrap::{cursor_visual_position, wrap_text_to_cells};

#[test]
fn wraps_long_and_wide_lines_by_terminal_cells_with_first_line_indent() {
    let wrapped = wrap_text_to_cells("abcdefghij", 6, 2);
    // Row 0 has indent 2 -> fits 4 chars ("abcd"), row 1 fits 6 chars ("efghij").
    assert_eq!(wrapped.len(), 2);
    assert_eq!(wrapped[0].text, "abcd");
    assert_eq!(wrapped[0].cell_width, 6);
    assert_eq!(wrapped[1].text, "efghij");
    assert_eq!(wrapped[1].cell_width, 6);

    // Wide CJK chars must not split mid-cell across columns.
    let cjk = wrap_text_to_cells("你好世界", 5, 0);
    assert_eq!(cjk.len(), 2);
    assert_eq!(cjk[0].text, "你好");
    assert_eq!(cjk[0].cell_width, 4);
    assert_eq!(cjk[1].text, "世界");
    assert_eq!(cjk[1].cell_width, 4);

    // Cursor mapping across wrapped lines.
    assert_eq!(cursor_visual_position("abcdefghij", 4, &wrapped, 2), (0, 6));
    assert_eq!(cursor_visual_position("abcdefghij", 6, &wrapped, 2), (1, 2));
}

#[test]
fn multiline_explicit_newlines_map_visual_cursor_accurately() {
    let mut ed = LineEditor::new();
    ed.insert_str("line1");
    ed.insert_newline();
    ed.insert_str("line2");
    let rows = ed.wrap_lines(80, 2);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].text, "line1");
    assert_eq!(rows[1].text, "line2");
    assert_eq!(ed.visual_cursor(80, 2), (1, 5));
}
