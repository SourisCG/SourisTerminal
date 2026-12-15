use souris_terminal_core::engine::{ColorSpec, RioAdapter, TerminalEngine};
use souris_terminal_core::input::paste::{ShellPasteStrategy, encode_command_submission};
use souris_terminal_core::prompt::{
    HiddenRegion, PromptState, PromptStateMachine, PromptTransition,
};
use souris_terminal_core::protocol::OscTap;

#[test]
fn spike_prompt_capture_ac_hiding_and_raw_tui_fallback() {
    let mut engine = RioAdapter::new(80, 24, 1_000);
    let mut tap = OscTap::new();
    let mut sm = PromptStateMachine::new();

    // Feed a colored two-line prompt wrapped in OSC 133;A .. OSC 133;B.
    let prompt_bytes = b"\x1b]133;A\x07\x1b[32msouris\x1b[0m\r\n$ \x1b]133;B\x07";
    let mut prev = 0;
    for (end, marker) in tap.feed(prompt_bytes) {
        engine.advance(&prompt_bytes[prev..end]);
        prev = end;
        let (_, row) = engine.cursor_position();
        sm.on_marker(marker, row, |r| engine.capture_row_cells(r));
    }
    engine.advance(&prompt_bytes[prev..]);

    assert_eq!(sm.state(), PromptState::PromptReady);
    assert!(sm.editor_active());
    assert_eq!(
        sm.hidden_region(),
        Some(HiddenRegion {
            start_row: 0,
            end_row_inclusive: 1
        })
    );
    assert_eq!(sm.captured_prompt_rows().len(), 2);
    assert_eq!(sm.captured_prompt_rows()[0][0].ch, 's');
    assert_eq!(
        sm.captured_prompt_rows()[0][0].style.fg,
        ColorSpec::Indexed(2)
    );
    assert_eq!(sm.captured_prompt_rows()[1][0].ch, '$');

    // Submit command -> Submitting -> OSC 133;C -> Running (raw mode!).
    sm.begin_submit("echo hello".to_owned());
    assert_eq!(sm.state(), PromptState::Submitting);
    assert!(!sm.editor_active());

    let exec_bytes = b"echo hello\r\n\x1b]133;C\x07hello\r\n\x1b]133;D;0\x07";
    let mut prev = 0;
    let mut transitions = Vec::new();
    for (end, marker) in tap.feed(exec_bytes) {
        engine.advance(&exec_bytes[prev..end]);
        prev = end;
        let (_, row) = engine.cursor_position();
        if let Some(tr) = sm.on_marker(marker, row, |r| engine.capture_row_cells(r)) {
            transitions.push(tr);
        }
    }
    engine.advance(&exec_bytes[prev..]);

    assert!(matches!(
        transitions.first(),
        Some(PromptTransition::CommandStarted { command_text, .. }) if command_text == "echo hello"
    ));
    assert!(matches!(
        transitions.get(1),
        Some(PromptTransition::CommandFinished { exit_code: Some(0) })
    ));
    assert!(!sm.editor_active());

    // Entering alt-screen forces raw mode and clears hidden region.
    engine.advance(b"\x1b[?1049h");
    assert!(engine.is_alt_screen());
    let alt_tr = sm.set_alt_screen(engine.is_alt_screen());
    assert_eq!(alt_tr, Some(PromptTransition::EnteredRawMode));
    assert!(!sm.editor_active());
    assert_eq!(sm.hidden_region(), None);
}

#[test]
fn spike_bracketed_paste_and_shell_fallbacks() {
    let multi = "echo one\necho two";
    assert_eq!(
        encode_command_submission(multi, true, ShellPasteStrategy::BracketedPaste),
        b"\x1b[200~echo one\necho two\x1b[201~\r"
    );
    assert_eq!(
        encode_command_submission(multi, false, ShellPasteStrategy::PowerShell5Fallback),
        b"echo one\r\necho two\r"
    );
    assert_eq!(
        encode_command_submission(multi, false, ShellPasteStrategy::CmdFallback),
        b"echo one & echo two\r"
    );
}
