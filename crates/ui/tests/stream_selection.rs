use souris_terminal_core::blocks::{BlockId, CommandBlock};
use souris_terminal_core::engine::CellSnapshot;
use souris_ui::blocks::selection::{
    StreamLineKey, StreamLineKind, StreamPoint, StreamSelection, extract_text, line_keys,
    select_line_at, select_word_at, selected_cols_for_key, selection_is_valid,
};

fn row(text: &str) -> Vec<CellSnapshot> {
    text.chars()
        .map(|ch| CellSnapshot {
            ch,
            ..Default::default()
        })
        .collect()
}

fn point(block_id: u64, kind: StreamLineKind, col: usize) -> StreamPoint {
    StreamPoint {
        block_id: BlockId(block_id),
        kind,
        col,
    }
}

fn sample_blocks() -> Vec<CommandBlock> {
    let mut first = CommandBlock::start(BlockId(1), "echo one", None, Vec::new(), 0);
    first.set_output(vec![row("alpha"), row("beta")], 0);
    let mut second = CommandBlock::start(BlockId(2), "ls -la", None, Vec::new(), 0);
    second.set_output(vec![row("file.txt")], 0);
    vec![first, second]
}

#[test]
fn stream_selection_spans_blocks_commands_and_outputs() {
    let blocks = sample_blocks();
    let keys = line_keys(&blocks);
    assert_eq!(keys.len(), 5);
    assert_eq!(
        keys[0],
        StreamLineKey {
            block_id: BlockId(1),
            kind: StreamLineKind::Command
        }
    );

    let selection = StreamSelection::new(
        point(1, StreamLineKind::Command, 5),
        point(2, StreamLineKind::OutputRow(0), 2),
    );
    assert_eq!(
        extract_text(selection, &blocks, 80),
        "one\nalpha\nbeta\nls -la\nfil"
    );
    assert_eq!(
        selected_cols_for_key(
            selection,
            &keys,
            StreamLineKey {
                block_id: BlockId(1),
                kind: StreamLineKind::OutputRow(1)
            }
        ),
        Some((0, usize::MAX))
    );
    assert_eq!(
        selected_cols_for_key(
            selection,
            &keys,
            StreamLineKey {
                block_id: BlockId(2),
                kind: StreamLineKind::OutputRow(0)
            }
        ),
        Some((0, 2))
    );
}

#[test]
fn stream_selection_handles_partial_lines_and_collapsed_blocks() {
    let blocks = sample_blocks();
    let selection = StreamSelection::new(
        point(1, StreamLineKind::OutputRow(0), 1),
        point(1, StreamLineKind::OutputRow(0), 3),
    );
    assert_eq!(extract_text(selection, &blocks, 80), "lph");

    let mut collapsed = sample_blocks();
    collapsed[1].collapsed = true;
    let keys = line_keys(&collapsed);
    assert_eq!(keys.len(), 4);
    let stale = StreamSelection::new(
        point(2, StreamLineKind::OutputRow(0), 0),
        point(2, StreamLineKind::OutputRow(0), 1),
    );
    assert!(!selection_is_valid(stale, &keys));
    assert_eq!(extract_text(stale, &collapsed, 80), "");
}

#[test]
fn stream_word_and_line_selection_work_for_outputs_and_commands() {
    let blocks = sample_blocks();
    let word = select_word_at(&blocks, 80, point(1, StreamLineKind::OutputRow(0), 2)).unwrap();
    assert_eq!(extract_text(word, &blocks, 80), "alpha");

    let command_word = select_word_at(&blocks, 80, point(2, StreamLineKind::Command, 1)).unwrap();
    assert_eq!(extract_text(command_word, &blocks, 80), "ls");

    let line = select_line_at(&blocks, 80, point(1, StreamLineKind::OutputRow(1), 0)).unwrap();
    assert_eq!(extract_text(line, &blocks, 80), "beta");
}

#[test]
fn command_selection_respects_displayed_truncation() {
    let mut block = CommandBlock::start(BlockId(7), "abcdefghij", None, Vec::new(), 0);
    block.set_output(Vec::new(), 0);
    let blocks = vec![block];
    let selection = StreamSelection::new(
        point(7, StreamLineKind::Command, 0),
        point(7, StreamLineKind::Command, 80),
    );
    assert_eq!(extract_text(selection, &blocks, 5), "abcd…");
}
