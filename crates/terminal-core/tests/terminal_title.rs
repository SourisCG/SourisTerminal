use souris_terminal_core::engine::{RioAdapter, TerminalEngine};

#[test]
fn osc_0_and_2_update_the_sanitized_terminal_title() {
    let mut engine = RioAdapter::new(80, 24, 100);
    engine.advance(b"\x1b]0;opencode\x07");
    assert_eq!(engine.current_title().as_deref(), Some("opencode"));

    engine.advance(b"\x1b]2;project \x1b[31mstatus\x07");
    let title = engine.current_title().expect("OSC 2 title");
    assert!(title.starts_with("project"));
    assert!(!title.contains('\x1b'));
    assert!(!title.contains('\u{202e}'));
}
