use souris_line_editor::LineEditor;
use souris_line_editor::wrap::wrap_text_to_cells;
use souris_ui::editor::view::{PromptTokenKind, clip_tokens_to_row, tokenize_prompt_line};

#[test]
fn clipping_tokens_to_wrapped_rows_never_underflows_for_earlier_tokens() {
    let command = "sudo dnf install a-very-long-package-name --enablerepo=fedora --setopt=install_weak_deps=False";
    let text = format!("echo prefix {command}");
    let tokens = tokenize_prompt_line(&text);
    let wrapped = wrap_text_to_cells(&text, 24, 0);
    assert!(
        wrapped.len() >= 2,
        "long command must wrap to multiple lines"
    );

    // Previously tokens entirely before the current row caused an eager-subtraction panic.
    let second_row = &wrapped[1];
    let clipped = clip_tokens_to_row(&tokens, 0, second_row.byte_start, second_row.byte_end);
    assert!(
        clipped
            .iter()
            .all(|(_, s, e)| *s < *e && *e <= second_row.byte_end - second_row.byte_start)
    );

    let first_row = &wrapped[0];
    let clipped_first = clip_tokens_to_row(&tokens, 0, first_row.byte_start, first_row.byte_end);
    assert!(
        clipped_first
            .iter()
            .any(|(kind, _, _)| *kind == PromptTokenKind::Command)
    );
}

#[test]
fn long_multiline_prompt_wraps_and_tracks_offsets() {
    let mut editor = LineEditor::new();
    let long = "x".repeat(260);
    editor.insert_str(&long);
    let wrapped = editor.wrap_lines(80, 0);
    assert!(wrapped.len() >= 4);
    assert_eq!(editor.visual_cursor(80, 0).0, wrapped.len() - 1);
    assert!(editor.display_text_with_preedit().len() == 260);
}

#[test]
fn composer_wrap_cols_respects_field_padding_and_prefix() {
    use souris_ui::editor::view::{INPUT_HORIZONTAL_CHROME_PX, composer_wrap_cols};
    for box_width in [420.0_f32, 760.0, 1200.0] {
        let advance = 8.4_f32;
        let prefix = 2.0 * advance + 6.0;
        let cols = composer_wrap_cols(box_width, advance, prefix);
        let used = cols as f32 * advance + INPUT_HORIZONTAL_CHROME_PX + prefix + 2.0 * advance;
        assert!(
            used <= box_width + 0.001,
            "cols={cols} used={used} width={box_width}"
        );
        assert!(cols >= 8);
    }
    let long = "x".repeat(500);
    let advance = 8.4;
    let prefix = 2.0 * advance + 6.0;
    let cols = composer_wrap_cols(760.0, advance, prefix);
    let wrapped = wrap_text_to_cells(&long, cols, 0);
    assert!(wrapped.len() > 1);
    assert!(wrapped.iter().all(|row| row.cell_width <= cols));
}

#[test]
fn merging_adjacent_tokens_preserves_ranges() {
    use souris_ui::editor::view::{PromptTokenKind, merge_adjacent_tokens};
    let merged = merge_adjacent_tokens(vec![
        (PromptTokenKind::Command, 0, 3),
        (PromptTokenKind::Command, 3, 6),
        (PromptTokenKind::Arg, 6, 9),
    ]);
    assert_eq!(
        merged,
        vec![
            (PromptTokenKind::Command, 0, 6),
            (PromptTokenKind::Arg, 6, 9)
        ]
    );
}
