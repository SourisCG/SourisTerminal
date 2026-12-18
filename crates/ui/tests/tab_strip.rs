use std::time::{Duration, Instant};

use souris_ui::layout::responsive::{
    TAB_INACTIVE_MAX_WIDTH, TAB_MAX_WIDTH, TAB_MIN_WIDTH, tab_title_truncated,
    tab_width_for_title_width,
};
use souris_ui::tab_strip::{
    AnimatedStrip, StripRect, TAB_ACCENT_DOT_SIZE, TAB_FOOT, TAB_ITEM_HEIGHT, TAB_ITEM_TOP,
    TAB_ITEMS_START_X, TAB_MOTION_DURATION, TAB_RADIUS, TAB_STRIP_HEIGHT, TAB_STRIP_INSET_X,
    ease_out_cubic, lerp_strip_rect, tab_drag_insertion_index,
};

#[test]
fn first_layout_snaps_and_reorder_interpolates_between_slots() {
    let mut strip = AnimatedStrip::<u8>::default();
    let start = Instant::now();
    let initial = strip.prepare(
        start,
        &[
            (1, StripRect::new(4.0, 110.0)),
            (2, StripRect::new(114.0, 110.0)),
            (3, StripRect::new(224.0, 110.0)),
        ],
    );
    assert!(initial.iter().all(|(_, motion)| motion.from == motion.to));
    assert_eq!(strip.target_rect(&1), Some(StripRect::new(4.0, 110.0)));

    let reorder_at = start + Duration::from_millis(20);
    let reordered = strip.prepare(
        reorder_at,
        &[
            (2, StripRect::new(4.0, 110.0)),
            (3, StripRect::new(114.0, 110.0)),
            (1, StripRect::new(224.0, 110.0)),
        ],
    );
    let tab1 = reordered
        .iter()
        .find(|(key, _)| *key == 1)
        .map(|(_, motion)| *motion)
        .expect("tab 1 motion must exist");
    assert_eq!(tab1.from, StripRect::new(4.0, 110.0));
    assert_eq!(tab1.to, StripRect::new(224.0, 110.0));
    assert_eq!(tab1.rect_at(reorder_at), tab1.from);

    let halfway = reorder_at + TAB_MOTION_DURATION / 2;
    let mid = strip.rect_at(&1, halfway).unwrap();
    assert!(mid.x > tab1.from.x && mid.x < tab1.to.x);
    let finished = reorder_at + TAB_MOTION_DURATION + Duration::from_millis(1);
    assert_eq!(strip.rect_at(&1, finished), Some(tab1.to));
}

#[test]
fn new_keys_expand_from_zero_width_and_removed_keys_disappear() {
    let mut strip = AnimatedStrip::<u8>::default();
    let start = Instant::now();
    let _ = strip.prepare(start, &[(1, StripRect::new(4.0, 100.0))]);

    let now = start + Duration::from_millis(30);
    let prepared = strip.prepare(
        now,
        &[
            (1, StripRect::new(4.0, 100.0)),
            (2, StripRect::new(104.0, 120.0)),
        ],
    );
    let added = prepared
        .iter()
        .find(|(key, _)| *key == 2)
        .map(|(_, motion)| *motion)
        .unwrap();
    assert_eq!(added.from, StripRect::new(104.0, 0.0));
    assert_eq!(added.to, StripRect::new(104.0, 120.0));
    let mid = added.rect_at(now + TAB_MOTION_DURATION / 2);
    assert!(mid.width > 0.0 && mid.width < 120.0);
    assert_eq!(added.rect_at(now + TAB_MOTION_DURATION), added.to);

    let _ = strip.prepare(
        now + Duration::from_millis(50),
        &[(2, StripRect::new(4.0, 120.0))],
    );
    assert_eq!(strip.target_rect(&1), None);
    assert_eq!(strip.rect_at(&1, now + Duration::from_millis(50)), None);
}

#[test]
fn interrupted_motion_starts_from_current_visual_position() {
    let mut strip = AnimatedStrip::<u8>::default();
    let start = Instant::now();
    let _ = strip.prepare(start, &[(1, StripRect::new(0.0, 100.0))]);
    let move1 = start + Duration::from_millis(10);
    let _ = strip.prepare(move1, &[(1, StripRect::new(200.0, 100.0))]);
    let interrupt = move1 + Duration::from_millis(60);
    let visual_before = strip.rect_at(&1, interrupt).unwrap();
    let interrupted = strip.prepare(interrupt, &[(1, StripRect::new(40.0, 100.0))]);
    let motion = interrupted[0].1;
    assert!((motion.from.x - visual_before.x).abs() < 0.01);
    assert_eq!(motion.to, StripRect::new(40.0, 100.0));
}

#[test]
fn easing_lerp_and_drag_insertion_helpers_are_monotonic() {
    assert_eq!(ease_out_cubic(0.0), 0.0);
    assert_eq!(ease_out_cubic(1.0), 1.0);
    assert!(ease_out_cubic(0.25) > 0.25);
    assert!(ease_out_cubic(0.75) > 0.75);

    let from = StripRect::new(10.0, 50.0);
    let to = StripRect::new(110.0, 150.0);
    let half = lerp_strip_rect(from, to, 0.5);
    assert!((half.x - 60.0).abs() < 0.001);
    assert!((half.width - 100.0).abs() < 0.001);

    let centers = [50.0, 160.0, 270.0];
    assert_eq!(tab_drag_insertion_index(10.0, &centers), 0);
    assert_eq!(tab_drag_insertion_index(100.0, &centers), 1);
    assert_eq!(tab_drag_insertion_index(220.0, &centers), 2);
    assert_eq!(tab_drag_insertion_index(400.0, &centers), 3);
}

#[test]
fn measured_title_widths_clamp_to_compact_chrome_bounds() {
    assert_eq!(tab_width_for_title_width(0.0, false), TAB_MIN_WIDTH);
    assert_eq!(
        tab_width_for_title_width(10_000.0, false),
        TAB_INACTIVE_MAX_WIDTH
    );
    assert_eq!(tab_width_for_title_width(10_000.0, true), TAB_MAX_WIDTH);
    let medium = tab_width_for_title_width(48.0, false);
    assert!(medium > TAB_MIN_WIDTH && medium < TAB_INACTIVE_MAX_WIDTH);
    assert!(tab_title_truncated(300.0, 160.0));
    assert!(!tab_title_truncated(40.0, 160.0));
}

#[test]
fn settling_new_tab_snaps_width_changes_without_restarting_motion() {
    let mut strip = AnimatedStrip::<u8>::default();
    let start = Instant::now();
    let _ = strip.prepare(
        start,
        &[
            (1, StripRect::new(18.0, 100.0)),
            (2, StripRect::new(118.0, 30.0)),
        ],
    );

    let created = start + Duration::from_millis(30);
    let first = strip.prepare_with_snap(
        created,
        &[
            (1, StripRect::new(18.0, 100.0)),
            (9, StripRect::new(118.0, 140.0)),
            (2, StripRect::new(268.0, 30.0)),
        ],
        |key| matches!(key, 9 | 2),
    );
    let new_tab = first
        .iter()
        .find(|(key, _)| *key == 9)
        .map(|(_, motion)| *motion)
        .unwrap();
    assert_eq!(new_tab.from, StripRect::new(118.0, 140.0));
    assert_eq!(new_tab.to, StripRect::new(118.0, 140.0));
    let motion_generation = new_tab.generation;

    // Title/cwd updates during shell startup snap while preserving the element ID.
    let updated_at = created + Duration::from_millis(40);
    let updated = strip.prepare_with_snap(
        updated_at,
        &[
            (1, StripRect::new(18.0, 100.0)),
            (9, StripRect::new(118.0, 176.0)),
            (2, StripRect::new(304.0, 30.0)),
        ],
        |key| matches!(key, 9 | 2),
    );
    let snapped = updated
        .iter()
        .find(|(key, _)| *key == 9)
        .map(|(_, motion)| *motion)
        .unwrap();
    assert_eq!(snapped.from, StripRect::new(118.0, 176.0));
    assert_eq!(snapped.to, StripRect::new(118.0, 176.0));
    assert_eq!(snapped.generation, motion_generation);
    assert_eq!(
        strip.rect_at(&9, updated_at),
        Some(StripRect::new(118.0, 176.0))
    );
    let plus = updated
        .iter()
        .find(|(key, _)| *key == 2)
        .map(|(_, motion)| *motion)
        .unwrap();
    assert_eq!(plus.from, plus.to);

    // Once settled, subsequent title changes animate normally.
    let settled_at = updated_at + Duration::from_millis(60);
    let settled = strip.prepare(
        settled_at,
        &[
            (1, StripRect::new(18.0, 100.0)),
            (9, StripRect::new(118.0, 200.0)),
            (2, StripRect::new(328.0, 30.0)),
        ],
    );
    let animated = settled
        .iter()
        .find(|(key, _)| *key == 9)
        .map(|(_, motion)| *motion)
        .unwrap();
    assert_eq!(animated.from, StripRect::new(118.0, 176.0));
    assert_eq!(animated.to, StripRect::new(118.0, 200.0));
    assert_ne!(animated.generation, motion_generation);
}

#[test]
fn flat_warp_tab_metrics_fill_strip_without_chrome_silhouette_features() {
    assert_eq!(TAB_STRIP_HEIGHT, 32.0);
    assert_eq!(TAB_ITEM_TOP + TAB_ITEM_HEIGHT, TAB_STRIP_HEIGHT);
    assert_eq!(TAB_FOOT, 0.0);
    assert_eq!(TAB_RADIUS, 0.0);
    assert_eq!(TAB_ACCENT_DOT_SIZE, 0.0);
    assert_eq!(TAB_ITEMS_START_X, TAB_STRIP_INSET_X);
}
