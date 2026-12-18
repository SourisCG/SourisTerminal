use souris_ui::history_search::{
    HISTORY_SEARCH_MAX_VISIBLE_ROWS, HistorySearchState, autosuggest_suffix, filter_history,
};

fn commands() -> Vec<String> {
    vec![
        "git status".to_owned(),
        "cargo test --workspace".to_owned(),
        "git commit -m fix".to_owned(),
        "cargo build".to_owned(),
        "git log --oneline".to_owned(),
    ]
}

#[test]
fn filters_history_preserving_recency_and_multi_term_queries() {
    let commands = commands();
    assert_eq!(filter_history(&commands, ""), commands);
    assert_eq!(
        filter_history(&commands, "git"),
        vec![
            "git status".to_owned(),
            "git commit -m fix".to_owned(),
            "git log --oneline".to_owned(),
        ]
    );
    assert_eq!(
        filter_history(&commands, "GIT commit"),
        vec!["git commit -m fix".to_owned()]
    );
    assert!(filter_history(&commands, "missing").is_empty());
}

#[test]
fn autosuggest_returns_newest_matching_suffix() {
    let commands = commands();
    assert_eq!(
        autosuggest_suffix(&commands, "git s").as_deref(),
        Some("tatus")
    );
    assert_eq!(autosuggest_suffix(&commands, "git status"), None);
    assert_eq!(autosuggest_suffix(&commands, ""), None);
    assert_eq!(autosuggest_suffix(&commands, "zzz"), None);
}

#[test]
fn history_search_state_navigates_and_scrolls() {
    let commands = commands();
    let mut state = HistorySearchState::default();
    state.open(&commands);
    assert!(state.open);
    assert_eq!(state.matches.len(), 5);
    assert_eq!(state.selected_command(), Some("git status"));

    state.update_query("git".to_owned(), &commands);
    assert_eq!(state.matches.len(), 3);
    assert_eq!(state.selected, 0);
    state.select_next();
    assert_eq!(state.selected_command(), Some("git commit -m fix"));
    state.select_prev();
    assert_eq!(state.selected_command(), Some("git status"));
    state.select_prev();
    assert_eq!(state.selected_command(), Some("git log --oneline"));

    let many: Vec<String> = (0..20).map(|i| format!("cmd {i}")).collect();
    state.open(&many);
    state.set_visible_rows(4);
    assert_eq!(state.visible_rows, HISTORY_SEARCH_MAX_VISIBLE_ROWS.min(4));
    state.scroll_by(99);
    assert_eq!(state.scroll_offset, 16);
    state.scroll_by(-99);
    assert_eq!(state.scroll_offset, 0);
    for _ in 0..10 {
        state.select_next();
    }
    assert_eq!(state.selected, 10);
    assert!(state.scroll_offset >= 7);

    state.close();
    assert!(!state.open);
    assert!(state.matches.is_empty());
    assert_eq!(state.selected_command(), None);
}
