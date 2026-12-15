use souris_command_history::{HistoryConfig, HistoryStore};

#[test]
fn persists_entries_across_reopens_and_respects_disabled_mode() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("sub").join("history.sqlite");

    {
        let store = HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(db_path.clone()),
            max_entries: 1_000,
        })
        .unwrap();
        store.record_at("cargo test", 1_000);
        store.record_at("cargo test", 2_000);
        store.record_at("git status", 3_000);
        store.flush();
    }

    assert!(db_path.is_file());

    // Reopen from disk and verify counts & recency survived.
    let reopened = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(db_path),
        max_entries: 1_000,
    })
    .unwrap();
    let entry = reopened.get("cargo test").expect("persisted command");
    assert_eq!(entry.usage_count, 2);
    assert_eq!(entry.first_used_at, 1_000);
    assert_eq!(entry.last_used_at, 2_000);
    assert_eq!(
        reopened.recent_commands(10),
        vec!["git status".to_owned(), "cargo test".to_owned()]
    );

    // Disabled store must never create a database file.
    let disabled_path = dir.path().join("never_created.sqlite");
    let disabled = HistoryStore::open(HistoryConfig {
        enabled: false,
        db_path: Some(disabled_path.clone()),
        max_entries: 100,
    })
    .unwrap();
    disabled.record_at("secret command", 9_999);
    disabled.flush();
    assert!(!disabled_path.exists());
    assert!(disabled.recent_commands(10).is_empty());
    assert!(disabled.search_prefix("secret", 10).is_empty());
}
