use souris_command_history::{HistoryConfig, HistoryStore};

#[test]
fn clear_removes_memory_and_persisted_rows() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("history.sqlite");
    {
        let store = HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(db_path.clone()),
            max_entries: 1_000,
        })
        .unwrap();
        store.record_at("git status", 1_000);
        store.record_at("cargo test", 2_000);
        store.flush();
        assert_eq!(store.len(), 2);

        store.clear();
        assert!(store.is_empty());
        store.flush();
    }

    let reopened = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(db_path),
        max_entries: 1_000,
    })
    .unwrap();
    assert!(reopened.is_empty());
    assert!(reopened.recent_commands(10).is_empty());
}

#[test]
fn set_max_entries_prunes_oldest_in_memory_and_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("history.sqlite");
    {
        let store = HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(db_path.clone()),
            max_entries: 100,
        })
        .unwrap();
        for (idx, command) in ["one", "two", "three", "four"].iter().enumerate() {
            store.record_at(command, (idx as i64 + 1) * 1_000);
        }
        store.set_max_entries(2);
        assert_eq!(
            store.recent_commands(10),
            vec!["four".to_owned(), "three".to_owned()]
        );
        store.flush();
    }

    let reopened = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(db_path),
        max_entries: 100,
    })
    .unwrap();
    assert_eq!(
        reopened.recent_commands(10),
        vec!["four".to_owned(), "three".to_owned()]
    );
    assert!(reopened.get("one").is_none());
    assert!(reopened.get("two").is_none());
}

#[test]
fn enabled_toggle_is_live_with_lazy_database_open_and_history_retention() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("lazy.sqlite");
    let store = HistoryStore::open(HistoryConfig {
        enabled: false,
        db_path: Some(db_path.clone()),
        max_entries: 1_000,
    })
    .unwrap();
    assert!(!store.is_enabled());
    assert!(!db_path.exists());
    store.record_at("ignored while disabled", 1_000);
    assert!(store.recent_commands(10).is_empty());

    store.set_enabled(true).unwrap();
    assert!(store.is_enabled());
    assert!(db_path.exists());
    store.record_at("git status", 2_000);
    store.flush();
    assert_eq!(store.recent_commands(10), vec!["git status".to_owned()]);

    store.set_enabled(false).unwrap();
    store.record_at("ignored again", 3_000);
    assert!(store.recent_commands(10).is_empty());
    store.set_enabled(true).unwrap();
    store.record_at("cargo test", 4_000);
    store.flush();
    assert_eq!(
        store.recent_commands(10),
        vec!["cargo test".to_owned(), "git status".to_owned()]
    );
}

#[test]
fn clear_works_even_when_opened_disabled_with_existing_database() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("preexisting.sqlite");
    {
        let store = HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(db_path.clone()),
            max_entries: 1_000,
        })
        .unwrap();
        store.record_at("old command", 1_000);
        store.flush();
    }

    let disabled = HistoryStore::open(HistoryConfig {
        enabled: false,
        db_path: Some(db_path.clone()),
        max_entries: 1_000,
    })
    .unwrap();
    disabled.clear();
    disabled.flush();
    drop(disabled);

    let reopened = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(db_path),
        max_entries: 1_000,
    })
    .unwrap();
    assert!(reopened.is_empty());
}

#[test]
fn default_history_config_retains_ten_thousand_entries() {
    assert_eq!(HistoryConfig::default().max_entries, 10_000);
}
