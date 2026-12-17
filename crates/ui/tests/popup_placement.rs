use souris_ui::layout::responsive::{PopupPlacementRequest, compute_popup_placement};

#[test]
fn places_popup_below_cursor_when_space_is_sufficient() {
    let p = compute_popup_placement(PopupPlacementRequest {
        anchor_x: 100.0,
        anchor_y: 120.0,
        anchor_line_height: 18.0,
        viewport_width: 1024.0,
        viewport_height: 768.0,
        desired_width: 320.0,
        item_count: 5,
        item_height: 24.0,
        max_visible_items: 8,
        chrome_height: 0.0,
        margin: 8.0,
    });

    assert!(!p.flipped_above);
    assert!(!p.scrollable);
    assert_eq!(p.x, 100.0);
    assert!(p.y >= 138.0);
    assert_eq!(p.visible_items, 5);
}

#[test]
fn flips_above_cursor_and_clamps_horizontally_near_edges() {
    let p = compute_popup_placement(PopupPlacementRequest {
        anchor_x: 740.0,
        anchor_y: 560.0,
        anchor_line_height: 18.0,
        viewport_width: 800.0,
        viewport_height: 600.0,
        desired_width: 320.0,
        item_count: 6,
        item_height: 24.0,
        max_visible_items: 8,
        chrome_height: 0.0,
        margin: 8.0,
    });

    assert!(p.flipped_above, "popup near bottom edge should flip above");
    assert!(p.y + p.height <= 560.0);
    assert!(p.x + p.width <= 800.0 - 8.0 + 0.01);
}

#[test]
fn clamps_height_and_enables_scrolling_in_compact_viewport() {
    let p = compute_popup_placement(PopupPlacementRequest {
        anchor_x: 20.0,
        anchor_y: 110.0,
        anchor_line_height: 18.0,
        viewport_width: 360.0,
        viewport_height: 240.0,
        desired_width: 480.0,
        item_count: 40,
        item_height: 24.0,
        max_visible_items: 10,
        chrome_height: 0.0,
        margin: 8.0,
    });

    assert!(p.width <= 360.0 - 16.0 + 0.01);
    assert!(p.scrollable);
    assert!(p.visible_items < 40);
    assert!(p.y >= 8.0 && p.y + p.height <= 240.0 - 8.0 + 0.01);
}

#[test]
fn reserves_vertical_chrome_for_popup_footer_and_padding() {
    let p = compute_popup_placement(PopupPlacementRequest {
        anchor_x: 20.0,
        anchor_y: 100.0,
        anchor_line_height: 18.0,
        viewport_width: 800.0,
        viewport_height: 600.0,
        desired_width: 460.0,
        item_count: 40,
        item_height: 28.0,
        max_visible_items: 8,
        chrome_height: 36.0,
        margin: 8.0,
    });
    assert!(p.scrollable);
    assert!(p.visible_items <= 8);
    assert_eq!(p.height, 8.0 * 28.0 + 36.0);
}
