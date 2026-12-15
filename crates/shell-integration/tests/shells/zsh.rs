#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::{Duration, Instant};

use souris_shell_integration::{IntegrationInstall, LaunchOptions};
use souris_terminal_core::blocks::BlockStatus;
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

fn find_zsh() -> Option<&'static str> {
    ["/usr/bin/zsh", "/bin/zsh"]
        .into_iter()
        .find(|p| Path::new(p).exists())
}

#[test]
fn live_zsh_emits_osc_133_markers_and_command_blocks_when_installed() {
    let Some(zsh) = find_zsh() else {
        // Zsh is optional on the host; CI installs/tests applicable shells cleanly.
        return;
    };

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        cwd: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command(zsh, &opts).unwrap();
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if session.editor_active() && session.prompt_state() == PromptState::PromptReady {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(session.prompt_state(), PromptState::PromptReady);

    session.begin_editor_submit("echo SOURIS_ZSH".to_owned());
    session.write_bytes(b"echo SOURIS_ZSH\r").unwrap();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if session.editor_active()
            && session
                .blocks()
                .iter()
                .any(|b| b.status == BlockStatus::Succeeded)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        session
            .blocks()
            .iter()
            .any(|b| b.status == BlockStatus::Succeeded)
    );
    let _ = session.write_bytes(b"exit 0\r");
}

#[test]
fn zsh_integration_respects_zshenv_changing_zdotdir() {
    let Some(zsh) = find_zsh() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".zshenv"),
        "export ZDOTDIR=\"$HOME/custom-zdot\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(home.path().join("custom-zdot")).unwrap();
    std::fs::write(
        home.path().join("custom-zdot/.zshrc"),
        "PROMPT='custom-zsh> '\nalias zsh_alias='echo ZSH_OK'\n",
    )
    .unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        cwd: Some(tmp.path().to_path_buf()),
        skip_user_rc: false,
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (mut spec, _guard) = IntegrationInstall::prepare_command(zsh, &opts).unwrap();
    spec.env.insert(
        "HOME".to_owned(),
        home.path().to_string_lossy().into_owned(),
    );
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if session.editor_active() && session.prompt_state() == PromptState::PromptReady {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(session.prompt_state(), PromptState::PromptReady);

    session.begin_editor_submit("zsh_alias".to_owned());
    session.write_bytes(b"zsh_alias\r").unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if session.editor_active()
            && session
                .blocks()
                .iter()
                .any(|b| b.status == BlockStatus::Succeeded)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        session
            .blocks()
            .iter()
            .any(|b| b.status == BlockStatus::Succeeded),
        "zsh profile from custom ZDOTDIR must run; blocks={:?}",
        session.blocks()
    );
    let _ = session.write_bytes(b"exit 0\r");
}
