use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::CompletionContext;
use souris_completion::sources::history::query_history;

#[test]
fn history_source_matches_full_literal_prefix_by_frequency_and_computes_ghost_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let store = HistoryStore::open(HistoryConfig {
        enabled: true,
        db_path: Some(dir.path().join("h.sqlite")),
        max_entries: 1_000,
    })
    .unwrap();

    store.record_at("git commit -m 'init'", 100);
    store.record_at("git commit -m 'init'", 200);
    store.record_at("git commit -m 'init'", 300);
    store.record_at("git checkout main", 400);

    let ctx = CompletionContext::parse("git c", 5);
    let results = query_history(&store, &ctx, 10);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].label, "git commit -m 'init'");
    assert_eq!(results[0].usage_count, Some(3));
    assert_eq!(
        results[0].ghost_suffix("git c").as_deref(),
        Some("ommit -m 'init'")
    );
    assert_eq!(results[1].label, "git checkout main");
    assert_eq!(results[1].usage_count, Some(1));
}
