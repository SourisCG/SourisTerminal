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
    let workdir = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        cwd: Some(workdir.path().to_path_buf()),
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

    // OSC 7 cwd must be usable by host-side path/Git consumers.
    let cwd = session
        .cwd()
        .expect("PowerShell prompt must emit OSC 7 cwd");
    #[cfg(target_os = "windows")]
    {
        let bytes = cwd.as_bytes();
        assert!(
            !cwd.starts_with("/C:"),
            "Windows drive path must not keep a leading slash: {cwd}"
        );
        assert!(
            bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':',
            "expected drive-qualified Windows cwd, got {cwd}"
        );
    }
    #[cfg(not(target_os = "windows"))]
    assert!(
        std::path::Path::new(&cwd).is_absolute(),
        "expected absolute cwd, got {cwd}"
    );

    // PSReadLine/PSConsoleHostReadLine hook must emit OSC 133;C with the command text.
    session
        .write_bytes(b"echo souris_ps_marker\r")
        .expect("write command");
    let start = Instant::now();
    let mut saw_command = false;
    while start.elapsed() < Duration::from_secs(8) {
        if session
            .drain_executed_commands()
            .iter()
            .any(|cmd| cmd.contains("echo souris_ps_marker"))
        {
            saw_command = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        saw_command,
        "PowerShell integration must record executed commands via OSC 133;C"
    );
    let _ = session.write_bytes(b"exit 0\r");
}
