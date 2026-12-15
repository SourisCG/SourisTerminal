use souris_command_history::PrefixIndex;

#[test]
fn counts_usage_tracks_timestamps_and_enforces_retention_cap() {
    let mut idx = PrefixIndex::new(3);
    idx.record("cmd1", 10);
    idx.record("cmd2", 20);
    idx.record("cmd1", 30);
    idx.record("cmd3", 40);

    let c1 = idx.get("cmd1").unwrap();
    assert_eq!(c1.usage_count, 2);
    assert_eq!(c1.first_used_at, 10);
    assert_eq!(c1.last_used_at, 30);

    // Adding a 4th command evicts the oldest by `last_used_at` (`cmd2` at t=20).
    idx.record("cmd4", 50);
    assert_eq!(idx.len(), 3);
    assert!(idx.get("cmd2").is_none());
    assert!(idx.get("cmd1").is_some());
    assert!(idx.get("cmd3").is_some());
    assert!(idx.get("cmd4").is_some());
}
