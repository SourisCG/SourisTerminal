use souris_line_editor::wrap::{display_width, grapheme_cell_width};

#[test]
fn computes_cell_width_for_ascii_cjk_combining_and_zwj_emoji() {
    assert_eq!(display_width("hello"), 5);
    // CJK wide characters occupy 2 cells each.
    assert_eq!(display_width("你好"), 4);
    // Combining acute accent adds 0 width to base 'e'.
    assert_eq!(grapheme_cell_width("e\u{0301}"), 1);
    assert_eq!(display_width("cafe\u{0301}"), 4);
    // ZWJ emoji cluster occupies 2 cells.
    assert_eq!(grapheme_cell_width("👨‍👩‍👧‍👦"), 2);
    // Tab advances 4 cells.
    assert_eq!(grapheme_cell_width("\t"), 4);
}
