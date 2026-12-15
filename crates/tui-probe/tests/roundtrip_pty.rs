use std::time::{Duration, Instant};

use souris_terminal_core::engine::GridSnapshot;
use souris_terminal_core::input::key::{
    KeyCode, KeyInput, Modifiers, encode_focus_event, encode_key,
};
use souris_terminal_core::input::mouse::{MouseButton, MouseEventKind, MouseInput, encode_mouse};
use souris_terminal_core::input::paste::encode_paste;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig, PtySessionState};

fn wait_for_screen<F>(session: &PtySession, timeout: Duration, mut predicate: F) -> GridSnapshot
where
    F: FnMut(&GridSnapshot) -> bool,
{
    let start = Instant::now();
    let mut last = session
        .take_snapshot(true)
        .expect("forced snapshot must return grid");
    while start.elapsed() < timeout {
        if let Some(snap) = session.take_snapshot(false) {
            last = snap;
        } else {
            last = session
                .take_snapshot(true)
                .expect("forced snapshot must return grid");
        }
        if predicate(&last) {
            return last;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let dump: Vec<String> = (0..last.rows).filter_map(|r| last.row_text(r)).collect();
    panic!(
        "timed out waiting for expected TUI screen state; state={:?}, modes={:?}, lines={dump:?}",
        session.state(),
        last.modes
    );
}

fn screen_contains(snap: &GridSnapshot, needle: &str) -> bool {
    (0..snap.rows).any(|r| snap.row_text(r).is_some_and(|line| line.contains(needle)))
}

#[test]
fn tui_probe_roundtrip_alt_screen_keys_mouse_paste_focus_and_resize() {
    let bin = env!("CARGO_BIN_EXE_souris-tui-probe");
    let spec = PtyCommandSpec::new(bin)
        .with_args(["--mouse", "--bracketed-paste", "--focus"])
        .with_size(80, 24);
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None)
        .expect("tui-probe should spawn inside PTY");

    // 1. Verify alt-screen + initial render + mouse/paste/focus modes enabled.
    let snap = wait_for_screen(&session, Duration::from_secs(5), |s| {
        s.modes.alt_screen && screen_contains(s, "SOURIS_TUI_PROBE")
    });
    assert!(snap.modes.alt_screen);
    assert!(snap.modes.bracketed_paste);
    assert!(snap.modes.focus_in_out);
    assert!(
        snap.modes.mouse_report_click || snap.modes.mouse_drag || snap.modes.mouse_motion,
        "expected mouse reporting enabled: {:?}",
        snap.modes
    );

    // 2. Send Up arrow key through encoder and verify TUI receives it.
    let up_bytes = encode_key(
        &KeyInput::press(KeyCode::Up, Modifiers::default()),
        snap.modes,
    )
    .expect("Up key encodes");
    session.write_bytes(&up_bytes).unwrap();
    let snap = wait_for_screen(&session, Duration::from_secs(3), |s| {
        screen_contains(s, "KEY(Up")
    });

    // 3. Send SGR mouse click and verify TUI receives it.
    let click = encode_mouse(
        MouseInput {
            button: MouseButton::Left,
            kind: MouseEventKind::Press,
            col: 12,
            row: 5,
            modifiers: Modifiers::default(),
        },
        snap.modes,
    )
    .expect("mouse click encodes");
    session.write_bytes(&click).unwrap();
    let snap = wait_for_screen(&session, Duration::from_secs(3), |s| {
        screen_contains(s, "MOUSE(") && screen_contains(s, "12,5")
    });

    // 4. Send sanitized bracketed paste and verify TUI receives PASTE(11).
    let paste = encode_paste("hello world", snap.modes.bracketed_paste);
    session.write_bytes(&paste).unwrap();
    let snap = wait_for_screen(&session, Duration::from_secs(3), |s| {
        screen_contains(s, "PASTE(11)")
    });

    // 5. Send FocusLost event and verify TUI reports FOCUS_LOST.
    let focus_lost = encode_focus_event(false, snap.modes.focus_in_out).unwrap();
    session.write_bytes(&focus_lost).unwrap();
    let _snap = wait_for_screen(&session, Duration::from_secs(3), |s| {
        screen_contains(s, "FOCUS_LOST")
    });

    // 6. Resize PTY to 96x28 and verify TUI redraws with updated size.
    session.resize(96, 28, 96 * 9, 28 * 18).unwrap();
    let _snap = wait_for_screen(&session, Duration::from_secs(3), |s| {
        screen_contains(s, "size=96x28")
    });

    // 7. Quit cleanly with 'q' and verify exit code 0 + alt-screen restored.
    session.write_bytes(b"q").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if matches!(session.state(), PtySessionState::Exited(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.state(), PtySessionState::Exited(0));
    let final_snap = session.take_snapshot(true).unwrap();
    assert!(!final_snap.modes.alt_screen);
}

#[cfg(target_os = "linux")]
#[test]
fn real_tui_less_enters_and_exits_alt_screen_cleanly() {
    if !std::path::Path::new("/usr/bin/less").exists() {
        return;
    }
    let spec = PtyCommandSpec::new("/usr/bin/less")
        .with_args(["-R", "/etc/hosts"])
        .with_size(80, 24);
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None)
        .expect("less should spawn inside PTY");

    let _snap = wait_for_screen(&session, Duration::from_secs(5), |s| s.modes.alt_screen);
    session.write_bytes(b"q").unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if matches!(session.state(), PtySessionState::Exited(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.state(), PtySessionState::Exited(0));
}

#[cfg(target_os = "linux")]
#[test]
fn real_tui_vim_enters_alt_screen_accepts_input_and_exits_cleanly() {
    if !std::path::Path::new("/usr/bin/vim").exists() {
        return;
    }
    let spec = PtyCommandSpec::new("/usr/bin/vim")
        .with_args(["-u", "NONE", "-N", "--not-a-term"])
        .with_size(80, 24);
    let session = PtySession::spawn(spec, PtySessionConfig::default(), None)
        .expect("vim should spawn inside PTY");

    let _snap = wait_for_screen(&session, Duration::from_secs(5), |s| s.modes.alt_screen);
    // Enter insert mode, type text, press Escape, quit with :q!<CR>.
    session.write_bytes(b"iSOURIS_VIM\x1b:q!\r").unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if matches!(session.state(), PtySessionState::Exited(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(session.state(), PtySessionState::Exited(0));
}
