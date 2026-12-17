use std::time::{Duration, Instant};

use souris_ui::components::scrollbar::compute_scrollbar_geometry;
use souris_ui::layout::responsive::{
    ResizeCoalescer, TAB_INACTIVE_MAX_WIDTH, TAB_MAX_WIDTH, TAB_MIN_WIDTH, TabDensity,
    ViewportBreakpoint, classify_breakpoint, compute_tab_bar_layout, fit_tab_widths,
    header_char_budget, tab_drag_swap_target, tab_natural_width, tab_title_char_budget,
    tab_wheel_step, tab_width_for_title_width,
};
use souris_ui::panes::splits::{
    LayoutRect, MIN_PANE_HEIGHT, MIN_PANE_WIDTH, PaneId, SplitAxis, SplitNode,
};
use souris_ui::panes::tabs::TabManager;

#[test]
fn tab_bar_transitions_smoothly_across_full_compact_and_overflow() {
    assert_eq!(classify_breakpoint(480.0), ViewportBreakpoint::Compact);
    assert_eq!(classify_breakpoint(800.0), ViewportBreakpoint::Medium);
    assert_eq!(classify_breakpoint(1440.0), ViewportBreakpoint::Expanded);

    let full = compute_tab_bar_layout(900.0, 3);
    assert_eq!(full.density, TabDensity::Full);
    assert_eq!(full.visible_tabs, 3);
    assert_eq!(full.hidden_tabs, 0);

    let compact = compute_tab_bar_layout(450.0, 4);
    assert_eq!(compact.density, TabDensity::Compact);
    assert_eq!(compact.visible_tabs, 4);
    assert_eq!(compact.hidden_tabs, 0);

    let overflow = compute_tab_bar_layout(300.0, 8);
    assert_eq!(overflow.density, TabDensity::Overflow);
    assert!(overflow.visible_tabs >= 1 && overflow.visible_tabs < 8);
    assert_eq!(overflow.visible_tabs + overflow.hidden_tabs, 8);
}

#[test]
fn split_tree_enforces_minimum_pane_dimensions_and_clean_close() {
    let (mut mgr, _tab1, p1) = TabManager::new();
    let p2 = mgr.split_active(SplitAxis::Horizontal).unwrap();
    let p3 = mgr.split_active(SplitAxis::Vertical).unwrap();
    assert_eq!(mgr.active_pane(), p3);

    let bounds = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };
    let rects = mgr.active_tab().root.compute_rects(bounds);
    assert_eq!(rects.len(), 3);
    for (_, r) in &rects {
        assert!(
            r.width >= MIN_PANE_WIDTH,
            "pane width {} below min",
            r.width
        );
        assert!(
            r.height >= MIN_PANE_HEIGHT,
            "pane height {} below min",
            r.height
        );
    }

    // Extreme ratio adjustment still clamps within safe minimum pane sizes.
    let mut tree = SplitNode::Leaf(p1);
    tree.split_pane(p1, SplitAxis::Horizontal, p2);
    tree.adjust_ratio_for(p1, -0.99);
    let clamped_rects = tree.compute_rects(bounds);
    assert!(clamped_rects[0].1.width >= MIN_PANE_WIDTH);
    assert!(clamped_rects[1].1.width >= MIN_PANE_WIDTH);

    // Closing panes collapses splits cleanly; closing the sole remaining pane of sole tab is prevented.
    assert_eq!(mgr.close_active_pane(), Some(p3));
    assert_eq!(mgr.close_active_pane(), Some(p2));
    assert_eq!(mgr.active_pane(), p1);
    assert_eq!(mgr.close_active_pane(), None);
}

#[test]
fn resize_coalescer_batches_rapid_drags_and_flushes_final_size() {
    let mut coalescer = ResizeCoalescer::new(Duration::from_millis(32));
    let t0 = Instant::now();

    assert_eq!(coalescer.request(80, 24, t0), Some((80, 24)));
    assert_eq!(
        coalescer.request(82, 24, t0 + Duration::from_millis(5)),
        None
    );
    assert_eq!(
        coalescer.request(90, 28, t0 + Duration::from_millis(12)),
        None
    );
    assert!(coalescer.has_pending());
    assert_eq!(coalescer.flush(t0 + Duration::from_millis(20), false), None);
    assert_eq!(
        coalescer.flush(t0 + Duration::from_millis(40), false),
        Some((90, 28))
    );
    assert!(!coalescer.has_pending());

    assert!(header_char_budget(400.0, 8.0) < header_char_budget(1200.0, 8.0));

    let sb_none = compute_scrollbar_geometry(24, 0, 0);
    assert!(!sb_none.visible);
    let sb_top = compute_scrollbar_geometry(24, 200, 200);
    assert!(sb_top.visible);
    assert!(sb_top.thumb_top_ratio < 0.01);
    let sb_bottom = compute_scrollbar_geometry(24, 200, 0);
    assert!(sb_bottom.visible);
    assert!(sb_bottom.thumb_top_ratio > sb_top.thumb_top_ratio);
    let _ = PaneId(99);
}

#[test]
fn resize_settle_waits_for_quiet_period_after_last_change() {
    use souris_ui::layout::responsive::{RESIZE_SETTLE_QUIET, resize_settle_ready};
    let start = std::time::Instant::now();
    assert!(!resize_settle_ready(start, start));
    assert!(!resize_settle_ready(
        start,
        start + RESIZE_SETTLE_QUIET - std::time::Duration::from_millis(10)
    ));
    assert!(resize_settle_ready(start, start + RESIZE_SETTLE_QUIET));
    assert!(resize_settle_ready(
        start,
        start + RESIZE_SETTLE_QUIET + std::time::Duration::from_millis(100)
    ));
}

#[test]
fn pty_resize_is_deferred_only_when_prompt_grid_is_hidden() {
    use souris_ui::layout::responsive::should_defer_pty_resize;
    assert!(should_defer_pty_resize(true, true));
    assert!(!should_defer_pty_resize(true, false));
    assert!(!should_defer_pty_resize(false, true));
    assert!(!should_defer_pty_resize(false, false));
}

#[test]
fn chrome_style_tab_widths_flex_between_min_and_max_and_truncate_dynamically() {
    let full = compute_tab_bar_layout(900.0, 3);
    assert_eq!(full.density, TabDensity::Full);
    assert_eq!(full.tab_width, TAB_MAX_WIDTH);
    let compact = compute_tab_bar_layout(450.0, 4);
    assert_eq!(compact.density, TabDensity::Compact);
    assert!(compact.tab_width >= 84.0 && compact.tab_width <= 220.0);
    let overflow = compute_tab_bar_layout(300.0, 8);
    assert_eq!(overflow.density, TabDensity::Overflow);
    assert!(overflow.tab_width >= 84.0);
    assert!(tab_title_char_budget(220.0) > tab_title_char_budget(90.0));

    assert_eq!(tab_drag_swap_target(10.0, Some(20.0), Some(80.0)), Some(-1));
    assert_eq!(tab_drag_swap_target(85.0, Some(20.0), Some(80.0)), Some(1));
    assert_eq!(tab_drag_swap_target(50.0, Some(20.0), Some(80.0)), None);
    assert_eq!(tab_wheel_step(0.4), 0);
    assert_eq!(tab_wheel_step(1.0), 1);
    assert_eq!(tab_wheel_step(-1.0), -1);
}

#[test]
fn compact_content_aware_tab_widths_avoid_oversized_short_titles() {
    let short = tab_natural_width(6, 7.0);
    let long = tab_natural_width(80, 7.0);
    assert!((84.0..=120.0).contains(&short));
    assert_eq!(long, TAB_INACTIVE_MAX_WIDTH);
    let fitted = fit_tab_widths(800.0, &[short, short], false);
    assert_eq!(fitted, vec![short, short]);
    let squeezed = fit_tab_widths(320.0, &[short, short, short], true);
    assert!(squeezed.iter().all(|w| *w >= 84.0 && *w <= short));
    assert!(squeezed.iter().sum::<f32>() <= 320.0);
}

#[test]
fn chrome_like_long_title_fits_preserve_compact_widths_and_favor_active_tab() {
    let active = tab_width_for_title_width(240.0, true);
    let inactive = tab_width_for_title_width(240.0, false);
    assert_eq!(active, TAB_MAX_WIDTH);
    assert_eq!(inactive, TAB_INACTIVE_MAX_WIDTH);

    let roomy = fit_tab_widths(900.0, &[active, inactive, inactive], false);
    assert_eq!(roomy, vec![active, inactive, inactive]);

    let squeezed = fit_tab_widths(400.0, &[active, inactive, inactive], false);
    assert!(squeezed.iter().all(|width| *width >= TAB_MIN_WIDTH));
    assert!(squeezed[0] > squeezed[1]);
    assert!(squeezed.iter().sum::<f32>() <= 400.0 + 0.05);
}
