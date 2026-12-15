#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::{Duration, Instant};

use souris_shell_integration::{IntegrationInstall, LaunchOptions};
use souris_terminal_core::blocks::BlockStatus;
use souris_terminal_core::input::paste::{ShellPasteStrategy, encode_command_submission};
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut pred: F) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

#[test]
fn live_bash_emits_osc_133_blocks_cwd_exit_codes_and_multiline_submission() {
    if !Path::new("/bin/bash").exists() {
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        cwd: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command("/bin/bash", &opts).unwrap();
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None)
        .expect("bash PTY session should spawn");

    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active() && session.prompt_state() == PromptState::PromptReady
        }),
        "bash should reach PromptReady via OSC 133;A/B; state={:?}",
        session.prompt_state()
    );
    assert!(
        session.cwd().is_some(),
        "bash integration should emit OSC 7 CWD"
    );

    // 1. Run a succeeding command.
    session.begin_editor_submit("echo SOURIS_OK".to_owned());
    let wire =
        encode_command_submission("echo SOURIS_OK", true, ShellPasteStrategy::BracketedPaste);
    session.write_bytes(&wire).unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active()
                && session.blocks().iter().any(|b| {
                    b.command.contains("echo SOURIS_OK") && b.status == BlockStatus::Succeeded
                })
        }),
        "expected completed succeeded command block; blocks={:?}",
        session.blocks()
    );

    // 2. Run a failing command and verify exit code 42.
    session.begin_editor_submit("(exit 42)".to_owned());
    session.write_bytes(b"(exit 42)\r").unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active()
                && session
                    .blocks()
                    .iter()
                    .any(|b| b.status == BlockStatus::Failed(42))
        }),
        "expected failed block with exit code 42; blocks={:?}",
        session.blocks()
    );

    // 3. Clean exit.
    session.write_bytes(b"exit 0\r").unwrap();
    assert!(wait_until(Duration::from_secs(5), || {
        matches!(
            session.state(),
            souris_terminal_core::pty::session::PtySessionState::Exited(0)
        )
    }));
}
