use souris_terminal_core::blocks::parse_git_head;
use souris_terminal_core::prompt::detect_password_prompt;

#[test]
fn detects_common_password_prompts_and_rejects_noise() {
    for prompt in [
        "[sudo] password for souris:",
        "Password:",
        "Enter passphrase for key '/home/user/.ssh/id_ed25519':",
        "contraseña para souris:",
        "[sudo] contraseña para souris:",
        "Current password: ",
    ] {
        assert!(
            detect_password_prompt(prompt).is_some(),
            "expected password prompt: {prompt}"
        );
    }
    for non_prompt in [
        "Updating and loading repositories:",
        "Souris ~/project git:(main)",
        "Password changed successfully",
        "user@host:~$ ",
        "Install 42 packages? [y/N]:",
        "",
    ] {
        assert!(
            detect_password_prompt(non_prompt).is_none(),
            "unexpected password prompt: {non_prompt}"
        );
    }
}

#[test]
fn parses_git_head_for_branches_detached_and_worktrees() {
    assert_eq!(
        parse_git_head("ref: refs/heads/main\n").as_deref(),
        Some("main")
    );
    assert_eq!(
        parse_git_head("ref: refs/heads/feature/ui-refresh\n").as_deref(),
        Some("feature/ui-refresh")
    );
    assert_eq!(
        parse_git_head("0123456789abcdef0123456789abcdef01234567\n").as_deref(),
        Some("0123456")
    );
    assert_eq!(parse_git_head("garbage"), None);

    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let nested = repo.join("a/b");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/test-branch\n").unwrap();
    assert_eq!(
        souris_terminal_core::blocks::git_branch_for_cwd(&nested.to_string_lossy()).as_deref(),
        Some("test-branch")
    );
}

#[cfg(unix)]
#[test]
fn live_pty_password_prompt_is_detected_submitted_and_cleared() {
    use std::time::{Duration, Instant};

    use souris_terminal_core::pty::command::PtyCommandSpec;
    use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

    let spec = PtyCommandSpec::new("/bin/bash").with_args([
        "-c",
        "read -s -p 'Password: ' pw; if [ \"$pw\" = 's3cret' ]; then echo GOT_OK; else echo BAD; fi",
    ]);
    let mut session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) && session.password_prompt().is_none() {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.password_prompt().as_deref(), Some("Password:"));

    session.mark_password_submitted();
    session.write_bytes(b"s3cret\r").unwrap();
    assert!(session.password_prompt().is_none());

    let mut saw_ok = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(snap) = session.take_snapshot(true) {
            let text: String = snap
                .lines
                .iter()
                .map(|r| r.cells.iter().map(|c| c.ch).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            if text.contains("GOT_OK") {
                saw_ok = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(saw_ok, "submitted password should reach the program");
    session.shutdown();
}
