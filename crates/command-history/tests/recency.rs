use souris_command_history::{HistoryConfig, HistoryStore};

#[test]
fn recency_query_for_up_down_is_independent_of_frequency_ranking() {
    let dir = tempfile::tempdir().unwrap();
    let store = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(dir.path().join("history.sqlite")),
        max_entries: 1_000,
    })
    .unwrap();

    // `git status` executed 5 times earlier -> highest frequency.
    for t in 1..=5 {
        store.record_at("git status", t * 100);
    }
    // `echo latest` executed once more recently -> highest recency!
    store.record_at("echo latest", 1_000);
    // `git diff` executed once even more recently.
    store.record_at("git diff", 2_000);

    // Frequency-ranked prefix completion for `git ` puts `git status` (5x) first!
    let prefix_top = store.search_prefix("git ", 5);
    assert_eq!(prefix_top[0].command, "git status");
    assert_eq!(prefix_top[0].usage_count, 5);

    // Up/Down recency query puts `git diff` (t=2000), `echo latest` (t=1000), `git status` (t=500)!
    assert_eq!(
        store.recent_commands(10),
        vec![
            "git diff".to_owned(),
            "echo latest".to_owned(),
            "git status".to_owned(),
        ]
    );
}
