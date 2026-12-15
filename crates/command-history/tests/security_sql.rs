use souris_command_history::{HistoryConfig, HistoryStore};

#[test]
fn parameterized_sql_handles_injection_payloads_safely_and_enforces_unix_0600() {
    let dir = tempfile::tempdir().unwrap();
    let hist_dir = dir.path().join("private_hist");
    let db_path = hist_dir.join("history.sqlite");

    let store = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(db_path.clone()),
        max_entries: 1_000,
    })
    .unwrap();

    let payload = "echo 'hello'; DROP TABLE command_history; --";
    store.record_at(payload, 1_000);
    store.record_at("ls -la", 2_000);
    store.flush();

    assert_eq!(store.len(), 2);
    assert_eq!(store.get(payload).unwrap().command, payload);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir_mode = std::fs::metadata(&hist_dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700, "history directory must be 0700 on Unix");

        let file_mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o600, "history SQLite file must be 0600 on Unix");
    }
}
