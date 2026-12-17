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

#[test]
fn bash_integration_preserves_osc_133_when_prompt_command_overwrites_ps1() {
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

    assert!(wait_until(Duration::from_secs(5), || {
        session.editor_active()
    }));

    // Simulate a dynamic prompt engine (like oh-my-posh or starship) overwriting PS1 on every prompt.
    let inject = r#"__sim_omp() { PS1='custom-omp> '; }; PROMPT_COMMAND=(__souris_precmd __sim_omp __souris_wrap_ps1)"#;
    session.begin_editor_submit(inject.to_owned());
    session
        .write_bytes(format!("{inject}\r").as_bytes())
        .unwrap();

    assert!(wait_until(Duration::from_secs(5), || {
        session.editor_active() && session.blocks().len() == 1
    }));

    // Next command must STILL produce a clean succeeded block with OSC 133;A/B/C/D!
    session.begin_editor_submit("echo OMP_OK".to_owned());
    session.write_bytes(b"echo OMP_OK\r").unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active()
                && session.blocks().iter().any(|b| {
                    b.command.contains("echo OMP_OK") && b.status == BlockStatus::Succeeded
                })
        }),
        "dynamic PS1 overwrite must still re-wrap 133;A/B/C/D; blocks={:?}",
        session.blocks()
    );

    session.write_bytes(b"exit 0\r").unwrap();
    let _ = wait_until(Duration::from_secs(5), || {
        matches!(
            session.state(),
            souris_terminal_core::pty::session::PtySessionState::Exited(0)
        )
    });
}

#[test]
fn bash_integration_respects_modified_profiles_with_custom_prompt_commands() {
    if !Path::new("/bin/bash").exists() {
        return;
    }

    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".bashrc"),
        r#"# user customizations
alias souris_alias='echo ALIAS_OK'
__custom_prompt() { PS1='custom-user> '; }
PROMPT_COMMAND=(__custom_prompt)
"#,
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
    let (mut spec, _guard) = IntegrationInstall::prepare_command("/bin/bash", &opts).unwrap();
    spec.env.insert(
        "HOME".to_owned(),
        home.path().to_string_lossy().into_owned(),
    );
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();

    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active() && session.prompt_state() == PromptState::PromptReady
        }),
        "customized .bashrc must still reach PromptReady; state={:?}",
        session.prompt_state()
    );

    session.begin_editor_submit("souris_alias".to_owned());
    session.write_bytes(b"souris_alias\r").unwrap();
    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active()
                && session
                    .blocks()
                    .iter()
                    .any(|b| b.status == BlockStatus::Succeeded)
        }),
        "alias from user profile must execute under integrated prompt; blocks={:?}",
        session.blocks()
    );

    let _ = session.write_bytes(b"exit 0\r");
}

#[test]
fn bash_integration_coexists_with_installed_ble_sh_when_present() {
    if !Path::new("/bin/bash").exists() {
        return;
    }
    let Some(real_home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()) else {
        return;
    };
    let ble_path = real_home.join(".local/share/ble.sh/out/ble.sh");
    if !ble_path.is_file() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".bashrc"),
        format!(
            r#"if [[ $- == *i* && -f "{ble}" ]]; then
    source -- "{ble}" --attach=none
fi
_ble_omp_like_hook() {{ PS1='ble-user$ '; }}
PROMPT_COMMAND=(_ble_omp_like_hook)
[[ ${{BLE_VERSION-}} ]] && ble-attach
"#,
            ble = ble_path.display()
        ),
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
    let (mut spec, _guard) = IntegrationInstall::prepare_command("/bin/bash", &opts).unwrap();
    spec.env.insert(
        "HOME".to_owned(),
        home.path().to_string_lossy().into_owned(),
    );
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();
    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active() && session.prompt_state() == PromptState::PromptReady
        }),
        "ble.sh profile must still reach PromptReady; state={:?}",
        session.prompt_state()
    );
    session.begin_editor_submit("echo BLE_OK".to_owned());
    session.write_bytes(b"echo BLE_OK\r").unwrap();
    assert!(
        wait_until(Duration::from_secs(5), || {
            session.editor_active()
                && session
                    .blocks()
                    .iter()
                    .any(|b| b.status == BlockStatus::Succeeded)
        }),
        "command block must complete with ble.sh active; blocks={:?}",
        session.blocks()
    );
    let _ = session.write_bytes(b"exit 0\r");
}

#[test]
fn live_bash_streams_block_output_chunks_before_command_finishes() {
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
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();
    assert!(wait_until(Duration::from_secs(5), || {
        session.editor_active() && session.prompt_state() == PromptState::PromptReady
    }));

    let cmd = "for i in 1 2 3; do echo STREAM$i; sleep 0.25; done";
    session.begin_editor_submit(cmd.to_owned());
    session.write_bytes(format!("{cmd}\r").as_bytes()).unwrap();

    let saw_partial = wait_until(Duration::from_secs(4), || {
        session.blocks().last().is_some_and(|b| {
            b.status == BlockStatus::Running
                && b.output_plain_text().contains("STREAM1")
                && !b.output_plain_text().contains("STREAM3")
        })
    });
    assert!(
        saw_partial,
        "expected live partial block output while command runs; blocks={:?}",
        session.blocks()
    );
    assert!(wait_until(Duration::from_secs(5), || {
        session.blocks().last().is_some_and(|b| {
            b.status == BlockStatus::Succeeded && b.output_plain_text().contains("STREAM3")
        })
    }));
    let _ = session.write_bytes(b"exit 0\r");
}
