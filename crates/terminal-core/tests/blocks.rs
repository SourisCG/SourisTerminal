use souris_terminal_core::blocks::{BlockStatus, CommandBlockList};
use souris_terminal_core::engine::{RioAdapter, TerminalEngine};

#[test]
fn tracks_block_lifecycle_and_enforces_capacity() {
    let mut list = CommandBlockList::new(2);
    let b1 = list.start_block("ls -la", Some("/tmp".to_owned()), Vec::new(), 1);
    assert_eq!(list.latest().unwrap().id, b1);
    assert_eq!(list.latest().unwrap().status, BlockStatus::Running);

    assert_eq!(list.finish_active(Some(0), 5), Some(b1));
    assert_eq!(list.latest().unwrap().status, BlockStatus::Succeeded);

    let b2 = list.start_block("false", None, Vec::new(), 7);
    assert_eq!(list.finish_active(Some(1), 8), Some(b2));
    assert_eq!(list.latest().unwrap().status, BlockStatus::Failed(1));

    let b3 = list.start_block("pwd", None, Vec::new(), 10);
    assert_eq!(list.blocks().len(), 2);
    assert_eq!(list.blocks()[0].id, b2);
    assert_eq!(list.blocks()[1].id, b3);
}

#[test]
fn captures_styled_output_rows_across_scrollback_and_toggles_collapse() {
    let mut engine = RioAdapter::new(80, 6, 100);
    let start_abs = engine.absolute_cursor_row();
    engine.advance(
        b"\x1b[32mhello\x1b[0m world\r\nline2\r\nline3\r\nline4\r\nline5\r\nline6\r\nline7\r\n",
    );
    let end_abs = engine.absolute_cursor_row().saturating_sub(1);

    let (rows, truncated) = engine.capture_absolute_range(start_abs, end_abs, 2_000);
    assert_eq!(truncated, 0);
    assert_eq!(rows.len(), 7);

    let mut list = CommandBlockList::new(10);
    let id = list.start_block("printf test", Some("/home/user".to_owned()), Vec::new(), 0);
    list.finish_active_with_output(Some(0), end_abs, rows, truncated);

    let block = list.latest().unwrap();
    let plain = block.output_plain_text();
    assert!(plain.starts_with("hello world\nline2"));
    assert!(plain.ends_with("line7"));
    assert!(!block.collapsed);

    assert!(list.toggle_collapsed(id));
    assert!(list.latest().unwrap().collapsed);
}

#[test]
fn updates_running_block_output_live_before_finishing() {
    let mut list = CommandBlockList::new(5);
    let id = list.start_block("stream", None, Vec::new(), 0);
    let row = |text: &str| {
        vec![souris_terminal_core::engine::CellSnapshot {
            ch: text.chars().next().unwrap_or(' '),
            zerowidth: Vec::new(),
            style: Default::default(),
            wide: false,
            wide_spacer: false,
            hyperlink: None,
        }]
    };
    assert!(list.update_active_output(vec![row("a")], 0));
    assert_eq!(list.latest().unwrap().status, BlockStatus::Running);
    assert_eq!(list.latest().unwrap().output_plain_text(), "a");
    assert!(list.update_active_output(vec![row("a"), row("b")], 0));
    assert_eq!(list.latest().unwrap().output_plain_text(), "a\nb");
    assert_eq!(list.finish_active(Some(0), 2), Some(id));
    assert!(!list.update_active_output(vec![row("c")], 0));
}

#[test]
fn live_output_tracks_relative_cursor_and_finish_clears_it() {
    use souris_terminal_core::engine::{CursorShapeKind, CursorSnapshot};

    let mut list = CommandBlockList::new(5);
    let id = list.start_block("tui", None, Vec::new(), 0);
    let cursor = CursorSnapshot {
        col: 3,
        row: 1,
        shape: CursorShapeKind::Beam,
        visible: true,
    };
    assert!(list.update_active_output_live(Vec::new(), 0, Some(cursor)));
    assert_eq!(list.latest().unwrap().live_cursor, Some(cursor));
    assert_eq!(list.finish_active(Some(0), 2), Some(id));
    assert_eq!(list.latest().unwrap().live_cursor, None);
    assert!(!list.update_active_output_live(Vec::new(), 0, Some(cursor)));
}

#[test]
fn bookmarks_and_combined_plain_text_work_for_blocks() {
    let mut list = CommandBlockList::new(5);
    let id = list.start_block("echo hello", Some("/tmp".to_owned()), Vec::new(), 0);
    let row = vec![souris_terminal_core::engine::CellSnapshot {
        ch: 'h',
        ..Default::default()
    }];
    list.finish_active_with_output(Some(0), 1, vec![row], 0);
    let block = list.get(id).expect("block lookup");
    assert_eq!(block.combined_plain_text(), "echo hello\nh");
    assert!(!block.bookmarked);
    assert!(list.toggle_bookmark(id));
    assert!(list.get(id).unwrap().bookmarked);
    assert!(list.toggle_bookmark(id));
    assert!(!list.get(id).unwrap().bookmarked);
    assert!(!list.toggle_bookmark(souris_terminal_core::blocks::BlockId(999)));
}
