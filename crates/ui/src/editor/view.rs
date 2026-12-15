//! Warp-style editable prompt composer view rendered strictly in `PromptReady`.

use gpui::{AnyElement, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::LineEditor;
use souris_terminal_core::engine::CellSnapshot;

use crate::blocks::header::{prompt_rows_to_plain_text, truncate_header_text};
use crate::theme::Theme;

/// Renders the custom prompt composer docked below the terminal viewport
/// whenever shell integration reports `PromptReady` (never in raw TUI / alt-screen).
#[allow(clippy::too_many_arguments)]
pub fn render_prompt_composer(
    editor: &LineEditor,
    captured_prompt_rows: &[Vec<CellSnapshot>],
    cwd: Option<&str>,
    is_continuation: bool,
    ghost_suffix: Option<&str>,
    cols: usize,
    theme: &Theme,
    i18n: &I18n,
) -> AnyElement {
    let captured_prompt = prompt_rows_to_plain_text(captured_prompt_rows);
    let prompt_label = if is_continuation {
        i18n.t(MessageId::PromptContinuation)
    } else if !captured_prompt.is_empty() {
        truncate_header_text(&captured_prompt, cols.clamp(12, 48))
    } else {
        "$".to_owned()
    };

    let placeholder = i18n.t(MessageId::PromptPlaceholder);
    let display_text = editor.display_text_with_preedit();
    let wrapped = editor.wrap_lines(cols.max(16), 0);

    let mut container = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .px(px(10.0))
        .py(px(8.0))
        .bg(theme.surface)
        .border_t_1()
        .border_color(theme.accent);

    // Header strip showing CWD + captured shell prompt label.
    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_size(px(12.0));

    header = header.child(
        div()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.accent)
            .child(prompt_label),
    );

    if let Some(dir) = cwd {
        header = header.child(
            div()
                .text_color(theme.foreground_muted)
                .child(truncate_header_text(dir, 48)),
        );
    }

    container = container.child(header);

    // Editable input line(s) + optional inline ghost-text suffix.
    let mut input_box = div()
        .flex()
        .flex_col()
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border)
        .text_size(px(13.0));

    if display_text.is_empty() {
        input_box = input_box.child(div().text_color(theme.foreground_muted).child(placeholder));
    } else {
        let last_idx = wrapped.len().saturating_sub(1);
        for (idx, row) in wrapped.iter().enumerate() {
            let mut line_div = div()
                .flex()
                .flex_row()
                .items_center()
                .text_color(theme.foreground);
            line_div = line_div.child(row.text.clone());
            if idx == last_idx
                && let Some(ghost) = ghost_suffix
                && !ghost.is_empty()
            {
                line_div = line_div.child(
                    div()
                        .text_color(theme.foreground_muted)
                        .child(ghost.to_owned()),
                );
            }
            input_box = input_box.child(line_div);
        }
    }

    container = container.child(input_box);
    container.into_any_element()
}
