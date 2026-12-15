use std::time::{Duration, Instant};

use souris_shell_integration::{IntegrationInstall, LaunchOptions};
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

fn find_powershell() -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    {
        for exe in ["pwsh.exe", "powershell.exe"] {
            if std::process::Command::new(exe)
                .arg("-NoLogo")
                .arg("-Command")
                .arg("exit 0")
                .status()
                .is_ok_and(|s| s.success())
            {
                return Some(exe);
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        if std::path::Path::new("/usr/bin/pwsh").exists() {
            Some("/usr/bin/pwsh")
        } else {
            None
        }
    }
}

#[test]
fn live_powershell_reaches_prompt_ready_when_installed() {
    let Some(ps) = find_powershell() else {
        return;
    };

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command(ps, &opts).unwrap();
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None).unwrap();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if session.editor_active() && session.prompt_state() == PromptState::PromptReady {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(session.prompt_state(), PromptState::PromptReady);
    let _ = session.write_bytes(b"exit 0\r");
}
