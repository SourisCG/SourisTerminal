use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig};

#[test]
fn seeds_session_cwd_from_spawn_spec_before_any_osc7() {
    let dir = tempfile::tempdir().unwrap();

    #[cfg(unix)]
    let spec = PtyCommandSpec::new("/bin/sh").with_args(["-c", "sleep 0.2"]);
    #[cfg(windows)]
    let spec = PtyCommandSpec::new("cmd.exe").with_args(["/C", "ping -n 2 127.0.0.1 >NUL"]);

    let spec = spec.with_cwd(dir.path().to_path_buf()).with_size(80, 24);
    let mut session =
        PtySession::spawn(spec, PtySessionConfig::default(), None).expect("spawn PTY session");
    let expected = dir.path().to_string_lossy().into_owned();
    assert_eq!(session.cwd().as_deref(), Some(expected.as_str()));
    session.shutdown();
}
