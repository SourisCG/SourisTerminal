use souris_terminal_core::input::paste::{chunk_pty_write, encode_paste, sanitize_paste};
use souris_terminal_core::policy::limits::PTY_PASTE_CHUNK_BYTES;

#[test]
fn strips_nested_bracketed_paste_breakout_and_control_sequences() {
    let malicious = "echo safe\x1b[201~\r\nrm -rf /\x1b[200~\x07\x00\u{009b}201~tail";
    let encoded = encode_paste(malicious, true);
    let text = String::from_utf8(encoded).expect("valid utf-8");

    assert!(text.starts_with("\x1b[200~"));
    assert!(text.ends_with("\x1b[201~"));
    let inner = &text["\x1b[200~".len()..text.len() - "\x1b[201~".len()];
    assert!(!inner.contains("\x1b[201~"), "inner must not close bracket");
    assert!(!inner.contains('\x1b'), "inner must not contain ESC");
    assert!(!inner.contains('\x00'), "inner must not contain NUL");
    assert!(!inner.contains('\x07'), "inner must not contain BEL");
    assert!(!inner.contains('\u{009b}'), "inner must not contain C1 CSI");
    assert_eq!(inner, "echo safe\nrm -rf /tail");
}

#[test]
fn non_bracketed_paste_normalizes_newlines_to_cr_and_preserves_tabs() {
    let clean = sanitize_paste("line1\r\n\tline2\nline3\r", false);
    assert_eq!(clean, "line1\r\tline2\rline3\r");
}

#[test]
fn large_pastes_are_chunked_into_bounded_slices() {
    let payload = vec![b'a'; PTY_PASTE_CHUNK_BYTES * 3 + 17];
    let chunks = chunk_pty_write(&payload);
    assert_eq!(chunks.len(), 4);
    assert_eq!(chunks[0].len(), PTY_PASTE_CHUNK_BYTES);
    assert_eq!(chunks[3].len(), 17);
}
