use souris_terminal_core::engine::{RioAdapter, TerminalEngine};

#[test]
fn responds_to_da1_da2_dsr_cpr_and_kitty_keyboard_query() {
    let mut engine = RioAdapter::new(80, 24, 1_000);

    // DA1 (CSI c), DA2 (CSI > c), DSR (CSI 5 n), CPR (CSI 6 n).
    engine.advance(b"hello\x1b[c\x1b[>c\x1b[5n\x1b[6n");
    let replies: Vec<String> = engine
        .drain_pty_replies()
        .into_iter()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();

    assert!(
        replies
            .iter()
            .any(|r| r.starts_with("\x1b[?") && r.ends_with('c')),
        "expected DA1 reply in {replies:?}"
    );
    assert!(
        replies
            .iter()
            .any(|r| r.starts_with("\x1b[>") && r.ends_with('c')),
        "expected DA2 reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r == "\x1b[0n"),
        "expected DSR 0n reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r == "\x1b[1;6R"),
        "expected CPR row 1 col 6 reply in {replies:?}"
    );

    // Push Kitty keyboard flags = 5 (DISAMBIGUATE | REPORT_ALTERNATE_KEYS) and query (`CSI ? u`).
    engine.advance(b"\x1b[>5u\x1b[?u");
    let snap = engine.snapshot();
    assert_eq!(snap.modes.kitty_keyboard_flags, 5);
    let kitty_replies: Vec<String> = engine
        .drain_pty_replies()
        .into_iter()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    assert!(
        kitty_replies.iter().any(|r| r == "\x1b[?5u"),
        "expected kitty keyboard query reply `\\x1b[?5u` in {kitty_replies:?}"
    );
}

#[test]
fn responds_to_decrqm_xtwinops_and_dynamic_colors_osc_4_10_11_12() {
    let mut engine = RioAdapter::new(100, 30, 1_000);
    engine.resize_with_pixels(100, 30, 900, 540);
    engine.set_theme_rgb((0x11, 0x22, 0x33), (0xaa, 0xbb, 0xcc), (0x44, 0x55, 0x66));

    // DECRQM for DECSET 2004 (bracketed paste) after enabling it.
    engine.advance(b"\x1b[?2004h\x1b[?2004$p");
    // XTWINOPS text area in chars (18t) and pixels (14t).
    engine.advance(b"\x1b[18t\x1b[14t");
    // Dynamic color queries: OSC 4;1;?, OSC 10;?, OSC 11;?, OSC 12;?.
    engine.advance(b"\x1b]4;1;?\x07\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07");

    let replies: Vec<String> = engine
        .drain_pty_replies()
        .into_iter()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();

    assert!(
        replies.iter().any(|r| r.contains("2004;1$y")),
        "expected DECRQM active reply for mode 2004 in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r == "\x1b[8;30;100t"),
        "expected XTWINOPS 18t reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r == "\x1b[4;540;900t"),
        "expected XTWINOPS 14t reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r.contains("]4;1;rgb:")),
        "expected OSC 4 palette query reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r.contains("]10;rgb:1111/2222/3333")),
        "expected OSC 10 fg reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r.contains("]11;rgb:aaaa/bbbb/cccc")),
        "expected OSC 11 bg reply in {replies:?}"
    );
    assert!(
        replies.iter().any(|r| r.contains("]12;rgb:4444/5555/6666")),
        "expected OSC 12 cursor reply in {replies:?}"
    );
}
