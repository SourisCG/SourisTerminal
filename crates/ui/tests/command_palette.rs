use souris_ui::command_palette::{
    COMMAND_PALETTE_MAX_VISIBLE_ROWS, CommandPaletteState, PaletteAction, PaletteEntry,
    filter_palette,
};

fn entries() -> Vec<PaletteEntry> {
    vec![
        PaletteEntry {
            action: PaletteAction::NewTab,
            label: "New tab".to_owned(),
            shortcut: Some("Ctrl+Shift+T".to_owned()),
        },
        PaletteEntry {
            action: PaletteAction::FindBlocks,
            label: "Find in blocks".to_owned(),
            shortcut: Some("Ctrl+F".to_owned()),
        },
        PaletteEntry {
            action: PaletteAction::HistorySearch,
            label: "Search history".to_owned(),
            shortcut: Some("Ctrl+R".to_owned()),
        },
        PaletteEntry {
            action: PaletteAction::ClearBlocks,
            label: "Clear blocks".to_owned(),
            shortcut: Some("Ctrl+Shift+K".to_owned()),
        },
    ]
}

#[test]
fn filters_palette_entries_case_insensitively_by_all_terms() {
    let entries = entries();
    assert_eq!(filter_palette(&entries, "").len(), 4);
    assert_eq!(
        filter_palette(&entries, "blocks"),
        vec![PaletteAction::FindBlocks, PaletteAction::ClearBlocks]
    );
    assert_eq!(
        filter_palette(&entries, "clear blocks"),
        vec![PaletteAction::ClearBlocks]
    );
    assert!(filter_palette(&entries, "missing").is_empty());
}

#[test]
fn palette_state_opens_navigates_and_clamps_scroll() {
    let entries = entries();
    let mut state = CommandPaletteState::default();
    state.open(entries.clone());
    assert!(state.open);
    assert_eq!(state.selected_action(), Some(PaletteAction::NewTab));
    state.update_query("blocks".to_owned(), &entries);
    assert_eq!(state.filtered.len(), 2);
    state.select_next();
    assert_eq!(state.selected_action(), Some(PaletteAction::ClearBlocks));
    state.select_next();
    assert_eq!(state.selected_action(), Some(PaletteAction::FindBlocks));
    assert_eq!(state.action_at(1), Some(PaletteAction::ClearBlocks));
    assert_eq!(state.action_at(99), None);

    let many: Vec<PaletteEntry> = (0..20)
        .map(|idx| PaletteEntry {
            action: if idx % 2 == 0 {
                PaletteAction::NewTab
            } else {
                PaletteAction::ClearBlocks
            },
            label: format!("Action {idx}"),
            shortcut: None,
        })
        .collect();
    state.open(many.clone());
    for _ in 0..15 {
        state.select_next();
    }
    assert_eq!(state.selected, 15);
    assert!(state.scroll_offset > 15 - COMMAND_PALETTE_MAX_VISIBLE_ROWS);

    // Localized label refresh preserves the query and clamps selection.
    state.update_query("Action 1".to_owned(), &many);
    state.set_entries(many);
    assert!(state.filtered.len() > 1);
    state.close();
    assert!(!state.open);
    assert!(state.filtered.is_empty());
    assert_eq!(state.selected_action(), None);
}
