use std::fs;
use std::sync::Arc;

use souris_command_history::HistoryStore;
use souris_completion::{
    CandidateKind, CandidateSource, CompletionContext, CompletionEngine, CompletionRequest,
    DEFAULT_COMPLETION_LIMIT, ShellContext, SpecRegistry, git_branch_argument_context,
};

fn init_repo(root: &std::path::Path) {
    let git = root.join(".git");
    fs::create_dir_all(git.join("refs/heads/feature")).unwrap();
    fs::create_dir_all(git.join("refs/remotes/origin/feature")).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(git.join("refs/heads/main"), "abc\n").unwrap();
    fs::write(git.join("refs/heads/feature/login"), "abc\n").unwrap();
    fs::write(git.join("refs/remotes/origin/topic"), "abc\n").unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("README.md"), "").unwrap();
}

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
fn detects_git_branch_argument_positions_and_new_branch_exclusions() {
    let ctx = |line: &str| CompletionContext::parse(line, line.len());
    assert!(git_branch_argument_context(&ctx("git checkout fe")).is_some());
    assert!(git_branch_argument_context(&ctx("git -C repo switch ma")).is_some());
    assert!(git_branch_argument_context(&ctx("git --no-pager switch ")).is_some());
    assert!(git_branch_argument_context(&ctx("git merge fe")).is_some());
    assert!(git_branch_argument_context(&ctx("git rebase --onto main fe")).is_some());
    assert!(git_branch_argument_context(&ctx("git branch -d fe")).is_some());
    assert!(git_branch_argument_context(&ctx("git branch -m old")).is_some());
    assert!(git_branch_argument_context(&ctx("git branch -m old new")).is_none());
    assert!(git_branch_argument_context(&ctx("git switch -c new-branch")).is_none());
    assert!(git_branch_argument_context(&ctx("git checkout -b new-branch")).is_none());
    assert!(git_branch_argument_context(&ctx("git checkout -- src")).is_none());
    assert!(git_branch_argument_context(&ctx("git branch new-branch")).is_none());
    assert!(git_branch_argument_context(&ctx("git status ")).is_none());
    assert!(git_branch_argument_context(&ctx("ls fe")).is_none());
}

#[test]
fn completes_local_and_remote_branches_and_suppresses_path_noise() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let engine = engine();

    let checkout = query(&engine, dir.path(), "git checkout fe");
    assert!(
        checkout
            .candidates
            .iter()
            .any(|c| c.source == CandidateSource::GitBranch
                && c.kind == CandidateKind::Branch
                && c.label == "feature/login"),
        "expected branch candidate: {:?}",
        checkout.candidates
    );
    assert!(
        checkout
            .candidates
            .iter()
            .all(|c| c.source != CandidateSource::Path),
        "branch position must not mix filesystem paths: {:?}",
        checkout.candidates
    );
    assert_eq!(checkout.ghost_suffix.as_deref(), Some("ature/login"));

    // Remote-only branch in switch position inserts the local tracking name.
    let switch_remote = query(&engine, dir.path(), "git switch top");
    let topic = switch_remote
        .candidates
        .iter()
        .find(|c| c.label == "origin/topic")
        .expect("remote branch candidate");
    assert_eq!(topic.source, CandidateSource::GitBranch);
    assert_eq!(topic.insert_text, "topic");

    // Checkout remote insertion keeps the remote-qualified ref.
    let checkout_remote = query(&engine, dir.path(), "git checkout origin/top");
    let topic = checkout_remote
        .candidates
        .iter()
        .find(|c| c.label == "origin/topic")
        .expect("remote branch candidate");
    assert_eq!(topic.insert_text, "origin/topic");
}

#[test]
fn ranks_current_local_before_other_locals_and_remotes_and_keeps_path_after_double_dash() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let engine = engine();

    let listed = query(&engine, dir.path(), "git switch ");
    let sources: Vec<CandidateSource> = listed.candidates.iter().map(|c| c.source).collect();
    assert!(sources.first() == Some(&CandidateSource::GitBranch));
    let branch_labels: Vec<&str> = listed
        .candidates
        .iter()
        .filter(|c| c.source == CandidateSource::GitBranch)
        .map(|c| c.label.as_str())
        .collect();
    let main_pos = branch_labels
        .iter()
        .position(|label| *label == "main")
        .unwrap();
    let login_pos = branch_labels
        .iter()
        .position(|label| *label == "feature/login")
        .unwrap();
    let remote_pos = branch_labels
        .iter()
        .position(|label| *label == "origin/topic")
        .unwrap();
    assert!(main_pos < login_pos && login_pos < remote_pos);

    let paths = query(&engine, dir.path(), "git checkout -- s");
    assert!(
        paths
            .candidates
            .iter()
            .any(|c| c.source == CandidateSource::Path && c.label == "src/"),
        "paths should still complete after --: {:?}",
        paths.candidates
    );
    assert!(
        paths
            .candidates
            .iter()
            .all(|c| c.source != CandidateSource::GitBranch)
    );
}

#[test]
fn async_worker_also_returns_git_branch_candidates() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let engine = engine();
    let line = "git merge fe".to_owned();
    let (_generation, rx) = engine.query_async(
        line.clone(),
        line.len(),
        dir.path().to_path_buf(),
        DEFAULT_COMPLETION_LIMIT,
    );
    let response = rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .expect("async branch completion should arrive");
    assert!(
        response
            .candidates
            .iter()
            .any(|c| { c.source == CandidateSource::GitBranch && c.label == "feature/login" })
    );
}
