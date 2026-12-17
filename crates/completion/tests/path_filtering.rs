use std::fs;
use std::sync::Arc;

use souris_command_history::HistoryStore;
use souris_completion::{
    CandidateSource, CompletionEngine, CompletionRequest, DEFAULT_COMPLETION_LIMIT, ShellContext,
    SpecRegistry,
};

fn engine() -> CompletionEngine {
    CompletionEngine::new(
        Arc::new(HistoryStore::disabled()),
        SpecRegistry::with_bundled(),
        vec![],
    )
}

fn query(
    engine: &CompletionEngine,
    cwd: &std::path::Path,
    line: &str,
) -> souris_completion::CompletionResponse {
    engine.query_sync(&CompletionRequest {
        generation: 1,
        line: line.to_owned(),
        cursor_byte: line.len(),
        cwd: cwd.to_path_buf(),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: ShellContext::any(),
    })
}

#[test]
fn unknown_commands_do_not_fall_back_to_directory_listings() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::create_dir(dir.path().join("docs")).unwrap();
    fs::write(dir.path().join("README.md"), "").unwrap();

    let engine = engine();
    for line in [
        "mystery ",
        "mystery src",
        "mystery README",
        "mystery http://example",
    ] {
        let response = query(&engine, dir.path(), line);
        assert!(
            response
                .candidates
                .iter()
                .all(|candidate| candidate.source != CandidateSource::Path),
            "unexpected path candidates for `{line}`: {:?}",
            response.candidates
        );
    }
}

#[test]
fn explicit_paths_and_file_or_directory_specs_still_complete_paths() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("README.md"), "").unwrap();

    let engine = engine();

    let explicit = query(&engine, dir.path(), "mystery ./");
    assert!(explicit.candidates.iter().any(|candidate| {
        candidate.source == CandidateSource::Path && candidate.insert_text.starts_with("./")
    }));

    let ls = query(&engine, dir.path(), "ls ");
    assert!(ls.candidates.iter().any(
        |candidate| candidate.source == CandidateSource::Path && candidate.label == "README.md"
    ));
    assert!(ls.candidates.iter().any(|candidate| candidate.source == CandidateSource::Path && candidate.label == "src/"));

    let cd = query(&engine, dir.path(), "cd ");
    assert!(cd.candidates.iter().any(|candidate| candidate.source == CandidateSource::Path && candidate.label == "src/"));
    assert!(
        cd.candidates
            .iter()
            .all(|candidate| !(candidate.source == CandidateSource::Path
                && candidate.label == "README.md"))
    );
}

#[test]
fn string_and_executable_spec_args_do_not_mix_in_path_folders() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("README.md"), "").unwrap();

    let engine = engine();
    for line in [
        "git commit -m ",
        "git commit -m src",
        "git diff --extcmd ba",
    ] {
        let response = query(&engine, dir.path(), line);
        assert!(
            response
                .candidates
                .iter()
                .all(|candidate| candidate.source != CandidateSource::Path),
            "unexpected path candidates for `{line}`: {:?}",
            response.candidates
        );
    }
}
