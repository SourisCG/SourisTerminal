use souris_ui::panes::splits::{
    LayoutRect, MAX_SPLIT_RATIO, MIN_SPLIT_RATIO, PaneId, SplitAxis, SplitNode, SplitStep,
    split_ratio_from_pointer,
};
use souris_ui::panes::tabs::{TabManager, hidden_tab_indices, visible_tab_window};

#[test]
fn split_paths_resize_only_the_addressed_nested_split_and_clamp() {
    let mut tree = SplitNode::Leaf(PaneId(1));
    assert!(tree.split_pane(PaneId(1), SplitAxis::Horizontal, PaneId(2)));
    assert_eq!(tree.ratio_at_path(&[]), Some(0.5));

    assert!(tree.split_pane(PaneId(2), SplitAxis::Vertical, PaneId(3)));
    let nested = [SplitStep::Second];
    assert_eq!(tree.ratio_at_path(&nested), Some(0.5));

    assert!(tree.set_ratio_at_path(&nested, 0.7));
    assert_eq!(tree.ratio_at_path(&[]), Some(0.5));
    assert_eq!(tree.ratio_at_path(&nested), Some(0.7));

    assert!(tree.set_ratio_at_path(&nested, 9.0));
    assert_eq!(tree.ratio_at_path(&nested), Some(MAX_SPLIT_RATIO));
    assert!(tree.set_ratio_at_path(&nested, -1.0));
    assert_eq!(tree.ratio_at_path(&nested), Some(MIN_SPLIT_RATIO));
    assert!(tree.reset_ratio_at_path(&nested));
    assert_eq!(tree.ratio_at_path(&nested), Some(0.5));
    assert!(!tree.set_ratio_at_path(&[SplitStep::First, SplitStep::Second], 0.4));
    assert!(!tree.set_ratio_at_path(&nested, f32::NAN));
}

#[test]
fn pointer_to_split_ratio_maps_both_axes_and_clamps_at_edges() {
    let bounds = LayoutRect {
        x: 10.0,
        y: 20.0,
        width: 1000.0,
        height: 500.0,
    };
    let mid_x = 10.0 + (1000.0 - 6.0) * 0.5 + 3.0;
    let mid_y = 20.0 + (500.0 - 6.0) * 0.5 + 3.0;
    assert!(
        (split_ratio_from_pointer(SplitAxis::Horizontal, bounds, mid_x, 0.0) - 0.5).abs() < 0.001
    );
    assert!(
        (split_ratio_from_pointer(SplitAxis::Vertical, bounds, 0.0, mid_y) - 0.5).abs() < 0.001
    );
    assert_eq!(
        split_ratio_from_pointer(SplitAxis::Horizontal, bounds, -500.0, 0.0),
        MIN_SPLIT_RATIO
    );
    assert_eq!(
        split_ratio_from_pointer(SplitAxis::Vertical, bounds, 0.0, 5000.0),
        MAX_SPLIT_RATIO
    );
    let empty = LayoutRect {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };
    assert_eq!(
        split_ratio_from_pointer(SplitAxis::Horizontal, empty, 0.0, 0.0),
        MIN_SPLIT_RATIO
    );
}

#[test]
fn closes_specific_split_pane_while_preserving_active_focus_until_needed() {
    let (mut manager, _tab, p1) = TabManager::new();
    let p2 = manager.split_active(SplitAxis::Horizontal).unwrap();
    let p3 = manager.split_active(SplitAxis::Vertical).unwrap();
    assert_eq!(manager.active_pane(), p3);

    // Closing a non-active pane keeps focus on p3 and collapses its parent split.
    assert_eq!(manager.close_pane(p1), Some(p1));
    assert_eq!(manager.active_pane(), p3);
    assert_eq!(manager.active_tab().root.pane_ids(), vec![p2, p3]);

    // Closing the active pane focuses the surviving sibling.
    assert_eq!(manager.close_pane(p3), Some(p3));
    assert_eq!(manager.active_pane(), p2);
    assert_eq!(manager.active_tab().root.pane_ids(), vec![p2]);

    // The last pane of a tab cannot be closed via the per-pane action.
    assert_eq!(manager.close_pane(p2), None);
    assert_eq!(manager.active_pane(), p2);
}

#[test]
fn closing_nested_active_pane_rewires_focus_to_replacement_leaf() {
    let (mut manager, _tab, p1) = TabManager::new();
    let p2 = manager.split_active(SplitAxis::Vertical).unwrap();
    let p3 = manager.split_active(SplitAxis::Horizontal).unwrap();
    assert_eq!(manager.active_pane(), p3);
    assert_eq!(manager.close_pane(p3), Some(p3));
    assert!(matches!(manager.active_pane(), PaneId(1) | PaneId(2)));
    assert_eq!(manager.active_tab().root.pane_ids().len(), 2);
    assert!(manager.active_tab().root.contains(manager.active_pane()));
    let _ = p1;
    let _ = p2;
}

#[test]
fn selecting_an_overflow_tab_promotes_it_to_front_and_hides_the_last() {
    let (mut manager, first_tab, _p1) = TabManager::new();
    let mut tab_ids = vec![first_tab];
    for _ in 0..5 {
        let (tab_id, _pane_id) = manager.add_tab();
        tab_ids.push(tab_id);
    }
    // Active is the last added tab; the visible window ends at it.
    let total = manager.tabs().len();
    let visible = 4;
    assert_eq!(
        visible_tab_window(total, manager.active_index(), visible),
        (2, 6)
    );
    assert_eq!(
        hidden_tab_indices(total, manager.active_index(), visible),
        vec![0, 1]
    );

    // Promote a hidden tab to the front.
    assert!(manager.promote_tab_to_front(1));
    assert_eq!(manager.active_index(), 0);
    assert_eq!(manager.tabs()[0].id, tab_ids[1]);
    assert_eq!(manager.tabs().len(), total);
    assert_eq!(
        visible_tab_window(total, manager.active_index(), visible),
        (0, 4)
    );
    assert_eq!(
        hidden_tab_indices(total, manager.active_index(), visible),
        vec![4, 5]
    );
    assert_eq!(manager.active_pane(), manager.active_tab().active_pane);
    assert!(!manager.promote_tab_to_front(999));
}
