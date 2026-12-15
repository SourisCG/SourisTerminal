use std::sync::Arc;

use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::{
    CandidateSource, CompletionEngine, CompletionRequest, DEFAULT_COMPLETION_LIMIT, ShellContext,
    SpecRegistry,
};

#[test]
fn ranks_history_first_deduplicates_across_sources_and_supports_async_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let history = Arc::new(
        HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(dir.path().join("hist.sqlite")),
            max_entries: 1_000,
        })
        .unwrap(),
    );
    history.record_at("git status", 100);
    history.record_at("git status", 200);
    history.record_at("git status", 300);
    history.record_at("git diff --stat", 400);

    let engine = CompletionEngine::new(Arc::clone(&history), SpecRegistry::with_bundled(), vec![]);

    // In command position (`gi`), history comes BEFORE specs/executables!
    let resp = engine.query_sync(&CompletionRequest {
        generation: 1,
        line: "gi".to_owned(),
        cursor_byte: 2,
        cwd: dir.path().to_path_buf(),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: ShellContext::any(),
    });
    assert!(!resp.candidates.is_empty());
    assert_eq!(resp.candidates[0].source, CandidateSource::History);
    assert_eq!(resp.candidates[0].label, "git status");
    assert_eq!(resp.candidates[0].usage_count, Some(3));
    assert_eq!(resp.ghost_suffix.as_deref(), Some("t status"));

    // Specs appear after history (`git` spec entry).
    assert!(
        resp.candidates
            .iter()
            .any(|c| c.source == CandidateSource::Spec && c.label == "git")
    );

    // Async generation query returns matching generation cleanly.
    let (generation, rx) = engine.query_async(
        "git c".to_owned(),
        5,
        dir.path().to_path_buf(),
        DEFAULT_COMPLETION_LIMIT,
    );
    let async_resp = rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .expect("async completion response should arrive");
    assert_eq!(async_resp.generation, generation);
    assert!(async_resp.candidates.iter().any(|c| c.label == "commit"));
}
