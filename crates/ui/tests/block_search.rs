use souris_terminal_core::blocks::{BlockId, CommandBlock};
use souris_terminal_core::engine::CellSnapshot;
use souris_ui::block_search::{
    BLOCK_SEARCH_MAX_MATCHES, BlockSearchState, SearchLineKind, find_matches,
};

fn row(text: &str) -> Vec<CellSnapshot> {
    text.chars()
        .map(|ch| CellSnapshot {
            ch,
            ..Default::default()
        })
        .collect()
}

fn sample_blocks() -> Vec<CommandBlock> {
    let mut first = CommandBlock::start(
        BlockId(1),
        "git status",
        Some("/tmp".to_owned()),
        Vec::new(),
        0,
    );
    first.set_output(vec![row("On branch main"), row("nothing to commit")], 0);
    let mut second = CommandBlock::start(BlockId(2), "cargo test", None, Vec::new(), 0);
    second.set_output(vec![row("running 9 tests")], 0);
    second.collapsed = true;
    vec![first, second]
}

#[test]
fn finds_matches_in_commands_and_expanded_output_with_cell_columns() {
    let blocks = sample_blocks();
    let matches = find_matches(&blocks, 80, "branch");
    assert_eq!(matches.len(), 1);
    assert_eq!(
        matches[0],
        souris_ui::block_search::BlockSearchMatch {
            block_id: BlockId(1),
            kind: SearchLineKind::OutputRow(0),
            start_col: 3,
            end_col: 8,
        }
    );

    let command_matches = find_matches(&blocks, 80, "GIT");
    assert!(command_matches.iter().any(|m| {
        m.block_id == BlockId(1)
            && m.kind == SearchLineKind::Command
            && (m.start_col, m.end_col) == (0, 2)
    }));

    // Collapsed block output is hidden from search while its command stays searchable.
    let collapsed = find_matches(&blocks, 80, "running");
    assert!(collapsed.is_empty());
    assert!(
        find_matches(&blocks, 80, "cargo")
            .iter()
            .any(|m| m.block_id == BlockId(2))
    );
    assert!(find_matches(&blocks, 80, "").is_empty());
    assert!(find_matches(&blocks, 80, "zzz").is_empty());
}

#[test]
fn search_state_updates_navigates_and_caps_matches() {
    let blocks = sample_blocks();
    let mut state = BlockSearchState::default();
    state.open();
    assert!(state.open);
    state.update_query("t".to_owned(), &blocks, 80);
    assert!(!state.matches.is_empty());
    let first = state.selected_match();
    state.select_next();
    assert_ne!(state.selected_match(), first);
    state.select_prev();
    assert_eq!(state.selected_match(), first);

    let many = vec![CommandBlock::start(
        BlockId(9),
        &"match ".repeat(BLOCK_SEARCH_MAX_MATCHES / 2 + 20),
        None,
        Vec::new(),
        0,
    )];
    assert!(find_matches(&many, 4_000, "match").len() <= BLOCK_SEARCH_MAX_MATCHES);

    state.close();
    assert!(!state.open);
    assert!(state.matches.is_empty());
    assert_eq!(state.selected_match(), None);
}
