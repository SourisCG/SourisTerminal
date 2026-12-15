#[cfg(target_os = "windows")]
#[test]
fn live_cmd_best_effort_prompt_emits_osc_133_ab() {
    use std::time::{Duration, Instant};

    use souris_shell_integration::{IntegrationInstall, LaunchOptions};
    use souris_terminal_core::prompt::PromptState;
    use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command("cmd.exe", &opts).unwrap();
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if session.prompt_state() == PromptState::PromptReady {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(session.prompt_state(), PromptState::PromptReady);
    let _ = session.write_bytes(b"exit\r");
}

#[test]
#[ignore = "WSL integration requires a Windows host with an installed WSL distribution"]
fn manual_wsl_bash_integration_smoke() {
    use souris_shell_integration::{IntegrationInstall, LaunchOptions};
    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command("wsl.exe", &opts).unwrap();
    assert_eq!(spec.program, "wsl.exe");
}
