//! Warp-style editable prompt composer view rendered strictly in `PromptReady`.

use gpui::{AnyElement, Hsla, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::LineEditor;
use souris_terminal_core::engine::CellSnapshot;

use crate::blocks::header::{
    prompt_rows_to_plain_text, render_styled_prompt_inline, shorten_home_path, truncate_header_text,
};
use crate::theme::Theme;

/// Lightweight syntax token category for live shell command highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptTokenKind {
    Command,
    Flag,
    StringLit,
    Operator,
    Arg,
}

/// Tokenizes a single line of shell text into `(kind, byte_start, byte_end)` spans
/// for lightweight syntax highlighting without external parsers.
pub fn tokenize_prompt_line(line: &str) -> Vec<(PromptTokenKind, usize, usize)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut expect_command = true;

    while i < len {
        if bytes[i].is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((PromptTokenKind::Arg, start, i));
            continue;
        }

        // Shell operators: |, ||, &, &&, ;, >, >>, <
        if matches!(bytes[i], b'|' | b'&' | b';' | b'>' | b'<') {
            let start = i;
            let first = bytes[i];
            i += 1;
            if i < len && bytes[i] == first && matches!(first, b'|' | b'&' | b'>') {
                i += 1;
            }
            out.push((PromptTokenKind::Operator, start, i));
            expect_command = true;
            continue;
        }

        // Quoted string literals
        if matches!(bytes[i], b'"' | b'\'') {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && quote == b'"' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((PromptTokenKind::StringLit, start, i));
            expect_command = false;
            continue;
        }

        // Word token up to whitespace or operator
        let start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && !matches!(bytes[i], b'|' | b'&' | b';' | b'>' | b'<')
        {
            i += 1;
        }
        let word = &line[start..i];
        let kind = if expect_command {
            expect_command = false;
            PromptTokenKind::Command
        } else if word.starts_with('-') && word.len() > 1 {
            PromptTokenKind::Flag
        } else {
            PromptTokenKind::Arg
        };
        out.push((kind, start, i));
    }

    out
}

/// Maps a [`PromptTokenKind`] to its corresponding theme color.
pub fn token_color(kind: PromptTokenKind, theme: &Theme) -> Hsla {
    match kind {
        PromptTokenKind::Command => theme.ansi[2],
        PromptTokenKind::Flag => theme.ansi[6],
        PromptTokenKind::StringLit => theme.ansi[3],
        PromptTokenKind::Operator => theme.ansi[5],
        PromptTokenKind::Arg => theme.foreground,
    }
}

/// Renders the custom Warp-style prompt composer docked below the native grid
/// whenever shell integration reports `PromptReady` (never in raw TUI / alt-screen).
#[allow(clippy::too_many_arguments)]
pub fn render_prompt_composer(
    editor: &LineEditor,
    captured_prompt_rows: &[Vec<CellSnapshot>],
    cwd: Option<&str>,
    is_continuation: bool,
    ghost_suffix: Option<&str>,
    cols: usize,
    font_family: &str,
    font_size: f32,
    focused: bool,
    theme: &Theme,
    i18n: &I18n,
) -> AnyElement {
    let captured_prompt = prompt_rows_to_plain_text(captured_prompt_rows);
    let styled_prompt = if !is_continuation {
        render_styled_prompt_inline(captured_prompt_rows, font_family, theme)
    } else {
        None
    };
    let prompt_label = if is_continuation {
        i18n.t(MessageId::PromptContinuation)
    } else if !captured_prompt.is_empty() {
        truncate_header_text(&captured_prompt, cols.clamp(12, 48))
    } else {
        "$".to_owned()
    };

    let placeholder = i18n.t(MessageId::PromptPlaceholder);
    let hint_keys = i18n.t(MessageId::PromptHintKeys);
    let display_text = editor.display_text_with_preedit();
    let wrapped = editor.wrap_lines(cols.max(16), 0);
    let cursor_offset = editor.cursor_offset();
    let selection_range = editor
        .selection()
        .filter(|s| !s.is_empty())
        .map(|s| s.range());
    let preedit_text = editor.preedit();
    let font_px = font_size.clamp(10.0, 28.0);
    let caret_height = (font_px * 1.25).max(16.0);

    let mut container = div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .mx(px(10.0))
        .mb(px(8.0))
        .px(px(11.0))
        .py(px(8.0))
        .rounded(px(9.0))
        .bg(theme.surface)
        .border_1()
        .border_color(if focused { theme.accent } else { theme.border })
        .shadow_sm();

    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_size(px(10.5));

    let mut left_meta = div().flex().flex_row().items_center().gap(px(8.0));
    if let Some(dir) = cwd {
        let short = shorten_home_path(dir);
        left_meta = left_meta.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.surface_elevated)
                .text_color(theme.accent)
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(truncate_header_text(&short, 44)),
        );
    }
    if let Some(styled) = styled_prompt {
        left_meta = left_meta.child(styled);
    } else {
        left_meta = left_meta.child(div().text_color(theme.foreground_muted).child(prompt_label));
    }
    header = header
        .child(left_meta)
        .child(div().text_color(theme.foreground_muted).child(hint_keys));
    container = container.child(header);

    let mut input_box = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(9.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border)
        .font_family(font_family.to_owned())
        .text_size(px(font_px));

    let caret = || {
        div()
            .w(px(2.0))
            .h(px(caret_height))
            .rounded(px(1.0))
            .bg(theme.cursor)
    };

    if display_text.is_empty() {
        let mut empty_row = div().flex().flex_row().items_center().gap(px(4.0));
        empty_row = empty_row.child(
            div()
                .text_color(theme.accent)
                .font_weight(gpui::FontWeight::BOLD)
                .child("❯"),
        );
        if focused {
            empty_row = empty_row.child(caret());
        }
        empty_row = empty_row.child(div().text_color(theme.foreground_muted).child(placeholder));
        input_box = input_box.child(empty_row);
    } else {
        let last_idx = wrapped.len().saturating_sub(1);
        let has_preedit = preedit_text.is_some();
        for (idx, row) in wrapped.iter().enumerate() {
            let mut line_div = div().flex().flex_row().items_center();
            if idx == 0 {
                line_div = line_div.child(
                    div()
                        .mr(px(6.0))
                        .text_color(theme.accent)
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(if is_continuation { "…" } else { "❯" }),
                );
            } else {
                line_div = line_div.child(div().mr(px(14.0)));
            }

            let row_contains_cursor = if has_preedit {
                idx == last_idx
            } else {
                (cursor_offset >= row.byte_start && cursor_offset < row.byte_end)
                    || (idx == last_idx && cursor_offset == row.byte_end)
            };

            let rel_cursor = if focused && row_contains_cursor && !has_preedit {
                let rel = cursor_offset
                    .saturating_sub(row.byte_start)
                    .min(row.text.len());
                Some(floor_char_boundary(&row.text, rel))
            } else {
                None
            };

            // Tokenize the full logical line so wrapped rows preserve command/string/flag colors.
            let row_start = row.byte_start.min(display_text.len());
            let line_start = display_text[..row_start].rfind('\n').map_or(0, |nl| nl + 1);
            let line_end = display_text[line_start..]
                .find('\n')
                .map_or(display_text.len(), |nl| line_start + nl);
            let logical_line = &display_text[line_start..line_end];
            let row_abs_start = row.byte_start.min(display_text.len());
            let row_abs_end = row.byte_end.min(display_text.len());
            let row_tokens: Vec<(PromptTokenKind, usize, usize)> =
                tokenize_prompt_line(logical_line)
                    .into_iter()
                    .filter_map(|(kind, ts, te)| {
                        let abs_s = line_start + ts;
                        let abs_e = line_start + te;
                        let cs = abs_s.max(row_abs_start);
                        let ce = abs_e.min(row_abs_end);
                        (cs < ce).then_some((kind, cs - row_abs_start, ce - row_abs_start))
                    })
                    .collect();
            let row_text = if row_abs_start <= row_abs_end
                && row_abs_end <= display_text.len()
                && display_text.is_char_boundary(row_abs_start)
                && display_text.is_char_boundary(row_abs_end)
            {
                &display_text[row_abs_start..row_abs_end]
            } else {
                row.text.as_str()
            };

            let mut emitted_caret = false;
            if row_tokens.is_empty() {
                if rel_cursor.is_some() {
                    line_div = line_div.child(caret());
                    emitted_caret = true;
                }
            } else {
                for (kind, t_start, t_end) in row_tokens {
                    let color = token_color(kind, theme);
                    let seg = &row_text[t_start..t_end];
                    let abs_start = row_abs_start + t_start;
                    let abs_end = row_abs_start + t_end;
                    let is_selected =
                        selection_range.is_some_and(|(s, e)| abs_start < e && abs_end > s);
                    let paint_seg = |s: String| {
                        let mut el = div().text_color(color);
                        if is_selected {
                            el = el.bg(theme.selection);
                        }
                        el.child(s)
                    };
                    if let Some(c_pos) = rel_cursor
                        && !emitted_caret
                        && c_pos >= t_start
                        && c_pos <= t_end
                    {
                        let local = floor_char_boundary(seg, c_pos - t_start);
                        let (before, after) = seg.split_at(local);
                        if !before.is_empty() {
                            line_div = line_div.child(paint_seg(before.to_owned()));
                        }
                        line_div = line_div.child(caret());
                        emitted_caret = true;
                        if !after.is_empty() {
                            line_div = line_div.child(paint_seg(after.to_owned()));
                        }
                    } else {
                        line_div = line_div.child(paint_seg(seg.to_owned()));
                    }
                }
            }

            if focused && row_contains_cursor && !emitted_caret {
                if let Some(pre) = preedit_text
                    && !pre.is_empty()
                {
                    line_div = line_div.child(
                        div()
                            .text_color(theme.warning)
                            .border_b_1()
                            .border_color(theme.warning)
                            .child(pre.to_owned()),
                    );
                }
                line_div = line_div.child(caret());
            }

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

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
