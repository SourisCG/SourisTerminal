//! Warp-style command block header rendering (prompt metadata, exit badge, duration, copy).

use gpui::{AnyElement, ClipboardItem, Context, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_terminal_core::blocks::{BlockStatus, CommandBlock};
use souris_terminal_core::engine::CellSnapshot;

use crate::theme::Theme;

/// Extracts a trimmed plain-text representation of captured shell prompt cells.
pub fn prompt_rows_to_plain_text(rows: &[Vec<CellSnapshot>]) -> String {
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let mut s = String::with_capacity(row.len());
        for cell in row {
            if cell.wide_spacer {
                continue;
            }
            s.push(cell.ch);
            for &zw in &cell.zerowidth {
                s.push(zw);
            }
        }
        let trimmed = s.trim_end();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_owned());
        }
    }
    lines.join(" ")
}

/// Formats block duration using localized `ms` or `s` templates.
pub fn format_block_duration(block: &CommandBlock, i18n: &I18n) -> Option<String> {
    let dur = block.duration?;
    let ms = dur.as_millis();
    if ms < 1_000 {
        Some(i18n.t_args(MessageId::BlockDurationMs, &[("ms", ms.to_string())]))
    } else {
        let secs = format!("{:.2}", dur.as_secs_f64());
        Some(i18n.t_args(MessageId::BlockDurationS, &[("seconds", secs)]))
    }
}

/// Truncates a header string cleanly to `max_chars` with an ellipsis (`…`).
pub fn truncate_header_text(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_owned();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Renders a compact Warp-style command block header bar for the latest command block.
pub fn render_block_header<V: 'static>(
    block: &CommandBlock,
    theme: &Theme,
    i18n: &I18n,
    max_cmd_chars: usize,
    cx: &mut Context<V>,
) -> AnyElement {
    let exit_badge = match block.status {
        BlockStatus::Running => (i18n.t(MessageId::StatusRunning), theme.accent),
        BlockStatus::Succeeded => (i18n.t(MessageId::BlockExitOk), theme.success),
        BlockStatus::Failed(code) => (
            i18n.t_args(MessageId::BlockExitError, &[("code", code.to_string())]),
            theme.error,
        ),
        BlockStatus::CompletedUnknown => (i18n.t(MessageId::StatusReady), theme.foreground_muted),
    };

    let duration_text = format_block_duration(block, i18n);
    let cwd_text = block.cwd.as_deref().map(|c| truncate_header_text(c, 36));
    let cmd_display = truncate_header_text(&block.command, max_cmd_chars);
    let copy_label = i18n.t(MessageId::BlockCopyCommand);
    let command_for_copy = block.command.clone();
    let block_id_num = block.id.0;

    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(4.0))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(12.0));

    let mut left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .overflow_hidden();

    if let Some(cwd) = cwd_text {
        left = left.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.surface_elevated)
                .text_color(theme.foreground_muted)
                .child(cwd),
        );
    }

    left = left.child(
        div()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child(cmd_display),
    );

    let mut right = div().flex().flex_row().items_center().gap(px(8.0));

    if let Some(dur) = duration_text {
        right = right.child(div().text_color(theme.foreground_muted).child(dur));
    }

    right = right
        .child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.surface_elevated)
                .text_color(exit_badge.1)
                .child(exit_badge.0),
        )
        .child(
            div()
                .id(("block-copy-cmd", block_id_num))
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.border)
                .text_color(theme.foreground_muted)
                .cursor_pointer()
                .on_click(cx.listener(move |_view, _ev, _win, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(command_for_copy.clone()));
                }))
                .child(copy_label),
        );

    row = row.child(left).child(right);
    row.into_any_element()
}
