use std::sync::Arc;

use souris_terminal_core::engine::{RioAdapter, TerminalEngine};
use souris_terminal_core::policy::clipboard::ClipboardPolicy;

#[test]
fn osc52_allows_write_and_denies_read_by_default() {
    let mut engine = RioAdapter::new(80, 24, 100);

    // OSC 52 write "hello" (base64: aGVsbG8=) -> allowed.
    engine.advance(b"\x1b]52;c;aGVsbG8=\x07");
    assert_eq!(engine.drain_clipboard_writes(), vec!["hello".to_owned()]);

    // OSC 52 read request (`?`) -> denied by default, zero PTY replies emitted!
    engine.advance(b"\x1b]52;c;?\x07");
    assert_eq!(engine.blocked_clipboard_reads(), 1);
    assert!(
        engine.drain_pty_replies().is_empty(),
        "clipboard contents must never leak when allow_read is false"
    );
}

#[test]
fn osc52_enforces_write_size_cap_and_explicit_opt_in_read() {
    let policy = ClipboardPolicy {
        allow_write: true,
        allow_read: true,
        max_write_bytes: 4,
    };
    let mut engine = RioAdapter::with_policy(80, 24, 100, policy);
    engine.set_clipboard_reader(Arc::new(|| Some("secret".to_owned())));

    // Write larger than 4 bytes ("hello") must be blocked.
    engine.advance(b"\x1b]52;c;aGVsbG8=\x07");
    assert!(engine.drain_clipboard_writes().is_empty());
    assert_eq!(engine.blocked_clipboard_writes(), 1);

    // Explicit opt-in read succeeds and emits base64-encoded OSC 52 reply.
    engine.advance(b"\x1b]52;c;?\x07");
    assert_eq!(engine.blocked_clipboard_reads(), 0);
    let replies = engine.drain_pty_replies();
    assert_eq!(replies.len(), 1);
    let reply = String::from_utf8_lossy(&replies[0]);
    assert!(
        reply.contains("c2VjcmV0"),
        "expected base64 'secret' in {reply}"
    );
}
