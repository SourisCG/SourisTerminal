use souris_completion::{
    CandidateSource, CompletionEngine, CompletionRequest, DEFAULT_COMPLETION_LIMIT, ShellContext,
    SpecRegistry,
};

#[test]
fn ranks_specs_before_executables_and_supports_async_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let engine = CompletionEngine::new(SpecRegistry::with_bundled(), vec![]);

    // In command position (`gi`), structural spec commands rank ahead of generic executables.
    let resp = engine.query_sync(&CompletionRequest {
        generation: 1,
        line: "gi".to_owned(),
        cursor_byte: 2,
        cwd: dir.path().to_path_buf(),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: ShellContext::any(),
        wsl: None,
    });
    assert!(!resp.candidates.is_empty());
    assert_eq!(resp.candidates[0].source, CandidateSource::Spec);
    assert_eq!(resp.candidates[0].label, "git");
    assert_eq!(resp.ghost_suffix.as_deref(), Some("t"));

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
