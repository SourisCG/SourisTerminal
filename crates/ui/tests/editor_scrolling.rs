use souris_ui::editor::scroll::{
    MAX_COMPOSER_VISIBLE_ROWS, clamp_composer_scroll_offset, composer_row_at_content_y,
    composer_scrollbar_geometry, composer_top_row, ensure_composer_row_visible,
    max_composer_content_height, max_composer_scroll_offset,
};

#[test]
fn composer_viewport_caps_visible_rows_and_geometry() {
    assert_eq!(MAX_COMPOSER_VISIBLE_ROWS, 8);
    assert_eq!(max_composer_content_height(1, 23.0), 23.0);
    assert_eq!(max_composer_content_height(8, 23.0), 8.0 * 23.0 + 7.0 * 2.0);
    assert_eq!(max_composer_scroll_offset(20, 8, 25.0), 12.0 * 25.0);
    assert_eq!(max_composer_scroll_offset(4, 8, 25.0), 0.0);
}

#[test]
fn composer_auto_follow_keeps_caret_row_visible_without_fighting_manual_scroll() {
    // Caret already visible: keep the user's manual scroll offset.
    assert_eq!(ensure_composer_row_visible(100.0, 5, 20, 8, 25.0), 100.0);
    // Caret moves above the viewport: scroll up minimally.
    assert_eq!(ensure_composer_row_visible(100.0, 3, 20, 8, 25.0), 75.0);
    // Caret moves below the viewport: scroll down minimally.
    assert_eq!(ensure_composer_row_visible(0.0, 10, 20, 8, 25.0), 75.0);
    // Clamp to bounds.
    assert_eq!(ensure_composer_row_visible(999.0, 19, 20, 8, 25.0), 300.0);
    assert_eq!(ensure_composer_row_visible(0.0, 0, 5, 8, 25.0), 0.0);
    assert_eq!(clamp_composer_scroll_offset(-10.0, 20, 8, 25.0), 0.0);
    assert_eq!(clamp_composer_scroll_offset(500.0, 20, 8, 25.0), 300.0);
    assert_eq!(clamp_composer_scroll_offset(f32::NAN, 20, 8, 25.0), 0.0);
}

#[test]
fn composer_hit_testing_and_scrollbar_account_for_scroll_offset() {
    assert_eq!(composer_row_at_content_y(10.0, 25.0, 20), 0);
    assert_eq!(composer_row_at_content_y(85.0, 25.0, 20), 3);
    assert_eq!(composer_row_at_content_y(9999.0, 25.0, 20), 19);

    assert_eq!(composer_top_row(75.0, 20, 8, 25.0), 3);
    let geom = composer_scrollbar_geometry(20, 8, 75.0, 25.0);
    assert!(geom.visible);
    assert!(geom.thumb_top_ratio > 0.0 && geom.thumb_top_ratio < 1.0);
    assert!(geom.thumb_height_ratio < 1.0);
    assert!(!composer_scrollbar_geometry(4, 8, 0.0, 25.0).visible);
}
