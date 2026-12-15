use std::sync::Arc;
use std::time::{Duration, Instant};

use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig, WakeCallback};

#[test]
fn forced_initial_snapshot_does_not_suppress_subsequent_pty_wakeups() {
    let (wake_tx, wake_rx) = flume::bounded::<()>(1);
    let wake_cb: WakeCallback = Arc::new(move || {
        let _ = wake_tx.try_send(());
    });

    #[cfg(unix)]
    let spec = PtyCommandSpec::new("/bin/sh")
        .with_args(["-c", "printf 'wakeup_works\\n'; sleep 0.2"])
        .with_size(80, 24);
    #[cfg(windows)]
    let spec = PtyCommandSpec::new("cmd.exe")
        .with_args(["/C", "echo wakeup_works"])
        .with_size(80, 24);

    let mut session = PtySession::spawn(spec, PtySessionConfig::default(), Some(wake_cb))
        .expect("spawn PTY session");

    // Mirrors TerminalView::new: take a forced initial snapshot immediately.
    let initial = session
        .take_snapshot(true)
        .expect("forced initial snapshot must return Some");
    assert_eq!(initial.cols, 80);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_output = false;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if wake_rx
            .recv_timeout(remaining.min(Duration::from_millis(200)))
            .is_ok()
            && let Some(snap) = session.take_snapshot(false)
        {
            let text: String = snap
                .lines
                .iter()
                .map(|row| row.cells.iter().map(|c| c.ch).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            if text.contains("wakeup_works") {
                saw_output = true;
                break;
            }
        }
    }

    session.shutdown();
    assert!(
        saw_output,
        "expected PTY wake callback and non-forced snapshot to observe wakeup_works"
    );
}
