use souris_line_editor::session_history::RecencyHistorySource;
use souris_line_editor::{LineEditor, VerticalDirection, VerticalKeyOutcome};

struct MockPersistentHistory(Vec<String>);

impl RecencyHistorySource for MockPersistentHistory {
    fn recent_commands(&self) -> Vec<String> {
        self.0.clone()
    }
}

#[test]
fn up_down_from_empty_buffer_walks_recency_history_and_returns_to_empty() {
    let mut ed = LineEditor::new();
    ed.record_session_command("git status");
    ed.record_session_command("cargo test");
    ed.record_session_command("ls -la");
    // Re-running an older command moves it to most recent (deduplicated).
    ed.record_session_command("git status");

    assert!(ed.is_empty());

    // Up from empty -> most recent ("git status").
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "git status");
    assert!(ed.is_browsing_history());

    // Up again -> "ls -la".
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "ls -la");

    // Up again -> "cargo test" (oldest unique entry).
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "cargo test");

    // Up at oldest stays at oldest without panicking.
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "cargo test");

    // Down steps forward -> "ls -la" -> "git status" -> empty buffer.
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "ls -la");

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "git status");

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert!(ed.is_empty());
    assert!(!ed.is_browsing_history());

    // Down from empty buffer when not browsing is a no-op.
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::NoOp
    );
}

#[test]
fn typing_manually_or_editing_recalled_entry_disables_history_navigation() {
    let mut ed = LineEditor::new();
    ed.record_session_command("echo first");
    ed.record_session_command("echo second");

    // 1. User types text manually in single-line buffer -> Up/Down do NOT touch history.
    ed.insert_str("git");
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::NoOp
    );
    assert_eq!(ed.text(), "git");
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::NoOp
    );
    assert_eq!(ed.text(), "git");

    // 2. Clear -> recall entry -> edit it -> Up/Down stop browsing history.
    ed.clear();
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "echo second");
    ed.insert_str(" edited");
    assert!(!ed.is_browsing_history());
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::NoOp
    );
    assert_eq!(ed.text(), "echo second edited");

    // 3. In a multiline buffer with typed/edited text, Up/Down move cursor between lines.
    ed.clear();
    ed.insert_str("line one\nline two");
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.cursor_offset(), "line one".len());
    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, false, None),
        VerticalKeyOutcome::CursorMovedLine
    );
    assert_eq!(ed.cursor_offset(), "line one\nline two".len());
}

#[test]
fn completion_popup_always_takes_priority_over_history_and_cursor() {
    let mut ed = LineEditor::new();
    ed.record_session_command("cargo build");

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, true, None),
        VerticalKeyOutcome::PopupNavigated(VerticalDirection::Up)
    );
    assert!(ed.is_empty(), "history must not load while popup is open");

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Down, true, None),
        VerticalKeyOutcome::PopupNavigated(VerticalDirection::Down)
    );
}

#[test]
fn external_persistent_history_overrides_session_history_when_provided() {
    let mut ed = LineEditor::new();
    ed.record_session_command("session-only");

    let persistent = MockPersistentHistory(vec![
        "persistent-newest".to_owned(),
        "persistent-older".to_owned(),
    ]);

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, Some(&persistent)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "persistent-newest");

    assert_eq!(
        ed.handle_vertical_key(VerticalDirection::Up, false, Some(&persistent)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(ed.text(), "persistent-older");
}
