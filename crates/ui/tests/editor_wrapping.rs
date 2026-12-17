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
