//! Warp-style editable prompt composer view rendered strictly in `PromptReady`.

use crate::blocks::header::{shorten_home_path, truncate_header_text};
use crate::components::scrollbar::render_scrollbar;
use crate::editor::scroll::{
    COMPOSER_ROW_GAP, MAX_COMPOSER_VISIBLE_ROWS, composer_scrollbar_geometry,
    max_composer_content_height,
};
use crate::prompt::PromptConfig;
use crate::terminal::grid_element::{BoundsObserver, ViewportInputObserver};
use crate::theme::Theme;
use gpui::{AnyElement, Hsla, ScrollHandle, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::LineEditor;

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

/// Computes how many monospace columns fit inside the measured prompt text area.
pub fn composer_wrap_cols(content_width: f32, char_advance: f32, prefix_width: f32) -> usize {
    if char_advance <= 0.0 {
        return 16;
    }
    let usable = (content_width - prefix_width - char_advance * 2.5).max(char_advance * 8.0);
    ((usable / char_advance).floor() as usize).max(8)
}

/// Clips logical-line tokens to a wrapped row using lazy bounds checks, avoiding
/// subtraction underflow for tokens that lie completely before the row.
pub fn clip_tokens_to_row(
    tokens: &[(PromptTokenKind, usize, usize)],
    line_start: usize,
    row_abs_start: usize,
    row_abs_end: usize,
) -> Vec<(PromptTokenKind, usize, usize)> {
    let mut out = Vec::new();
    for &(kind, ts, te) in tokens {
        let abs_s = line_start.saturating_add(ts);
        let abs_e = line_start.saturating_add(te);
        let cs = abs_s.max(row_abs_start);
        let ce = abs_e.min(row_abs_end);
        if cs < ce {
            out.push((kind, cs - row_abs_start, ce - row_abs_start));
        }
    }
    out
}

/// Renders the context strip shared by all floating composer card states.
fn render_context_bar(
    prompt: &PromptConfig,
    cwd: Option<&str>,
    git_branch: Option<&str>,
    branch_control: Option<AnyElement>,
    right_label: Option<&str>,
    theme: &Theme,
) -> AnyElement {
    let prompt_color = prompt.resolved_color(theme);
    let mut left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_w(px(0.0))
        .overflow_hidden();
    left = left.child(
        div()
            .text_color(prompt_color)
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(truncate_header_text(prompt.display_name(), 32)),
    );
    if prompt.show_cwd
        && let Some(dir) = cwd
    {
        let short = shorten_home_path(dir);
        left = left.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .text_color(theme.foreground_muted)
                .child("▸")
                .child(truncate_header_text(&short, 56)),
        );
    }
    if prompt.show_branch {
        if let Some(control) = branch_control {
            left = left.child(control);
        } else if let Some(branch) = git_branch.filter(|b| !b.is_empty()) {
            left = left.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(theme.surface_elevated)
                    .text_color(theme.success)
                    .child("⎇")
                    .child(truncate_header_text(branch, 32)),
            );
        }
    }

    let mut bar = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w_full()
        .min_w(px(0.0))
        .text_size(px(10.5));
    bar = bar.child(left);
    if let Some(right) = right_label {
        bar = bar.child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_color(theme.foreground_muted)
                .whitespace_nowrap()
                .child(right.to_owned()),
        );
    }
    bar.into_any_element()
}

/// Merges adjacent clipped tokens that share a category to reduce flex item
/// count and layout rounding while preserving byte ranges.
pub fn merge_adjacent_tokens(
    tokens: Vec<(PromptTokenKind, usize, usize)>,
) -> Vec<(PromptTokenKind, usize, usize)> {
    let mut merged: Vec<(PromptTokenKind, usize, usize)> = Vec::with_capacity(tokens.len());
    for (kind, start, end) in tokens {
        if let Some(last) = merged.last_mut()
            && last.0 == kind
            && last.2 == start
        {
            last.2 = end;
        } else {
            merged.push((kind, start, end));
        }
    }
    merged
}

fn composer_outer() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .w_full()
        .px(px(20.0))
        .pt(px(6.0))
        .pb(px(14.0))
}

fn composer_card(theme: &Theme, focused: bool, warning: bool) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(820.0))
        .rounded(px(12.0))
        .bg(theme.surface)
        .border_1()
        .border_color(if warning {
            theme.warning.opacity(0.75)
        } else if focused {
            theme.accent.opacity(0.35)
        } else {
            theme.border
        })
        .shadow_xl()
}

/// Renders the floating Warp-style prompt composer card whenever shell integration
/// reports `PromptReady` (never in raw TUI / alt-screen).
#[allow(clippy::too_many_arguments)]
pub fn render_prompt_composer(
    editor: &LineEditor,
    prompt: &PromptConfig,
    cwd: Option<&str>,
    git_branch: Option<&str>,
    branch_control: Option<AnyElement>,
    is_continuation: bool,
    ghost_suffix: Option<&str>,
    cols: usize,
    font_family: &str,
    font_size: f32,
    focused: bool,
    caret_visible: bool,
    scroll_handle: &ScrollHandle,
    on_input_bounds: Option<BoundsObserver>,
    theme: &Theme,
    i18n: &I18n,
) -> AnyElement {
    let prompt_color = prompt.resolved_color(theme);
    let prompt_symbol = if is_continuation {
        "…".to_owned()
    } else {
        prompt.display_symbol().to_owned()
    };
    let placeholder = if is_continuation {
        i18n.t(MessageId::PromptContinuation)
    } else {
        i18n.t(MessageId::PromptRunCommands)
    };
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
    let row_line_height = (font_px * std::f32::consts::GOLDEN_RATIO).round();
    let total_rows = wrapped.len().max(1);
    let visible_rows = total_rows.min(MAX_COMPOSER_VISIBLE_ROWS);
    let max_content_height = max_composer_content_height(visible_rows, row_line_height);
    let scroll_top = (-f32::from(scroll_handle.offset().y)).max(0.0);
    let scroll_geometry = composer_scrollbar_geometry(
        total_rows,
        visible_rows,
        scroll_top,
        row_line_height + COMPOSER_ROW_GAP,
    );
    let visible_content_height = visible_rows as f32 * row_line_height
        + visible_rows.saturating_sub(1) as f32 * COMPOSER_ROW_GAP;

    let mut input_box = div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .w_full()
        .px(px(13.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .font_family(font_family.to_owned())
        .text_size(px(font_px));

    let mut content = div().relative().flex().flex_col().gap(px(2.0)).w_full();

    let caret_color = if focused && caret_visible {
        theme.cursor
    } else {
        theme.background
    };
    let caret = || {
        div()
            .flex_none()
            .w(px(2.0))
            .h(px(caret_height))
            .rounded(px(1.0))
            .bg(caret_color)
    };

    if display_text.is_empty() {
        let mut empty_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .min_h(px(caret_height.max(row_line_height)));
        empty_row = empty_row.child(
            div()
                .text_color(prompt_color)
                .font_weight(gpui::FontWeight::BOLD)
                .child(prompt_symbol.clone()),
        );
        if focused {
            empty_row = empty_row.child(caret());
        }
        empty_row = empty_row.child(div().text_color(theme.foreground_muted).child(placeholder));
        content = content.child(empty_row);
    } else {
        let last_idx = wrapped.len().saturating_sub(1);
        let has_preedit = preedit_text.is_some();
        for (idx, row) in wrapped.iter().enumerate() {
            let mut line_div = div()
                .flex()
                .flex_row()
                .items_center()
                .min_h(px(row_line_height));
            if idx == 0 {
                line_div = line_div.child(
                    div()
                        .mr(px(6.0))
                        .text_color(prompt_color)
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(prompt_symbol.clone()),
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

            let row_start = row.byte_start.min(display_text.len());
            let line_start = display_text[..row_start].rfind('\n').map_or(0, |nl| nl + 1);
            let line_end = display_text[line_start..]
                .find('\n')
                .map_or(display_text.len(), |nl| line_start + nl);
            let logical_line = &display_text[line_start..line_end];
            let row_abs_start = row.byte_start.min(display_text.len());
            let row_abs_end = row.byte_end.min(display_text.len());
            let row_tokens = merge_adjacent_tokens(clip_tokens_to_row(
                &tokenize_prompt_line(logical_line),
                line_start,
                row_abs_start,
                row_abs_end,
            ));
            let row_text = if row_abs_start <= row_abs_end
                && row_abs_end <= display_text.len()
                && display_text.is_char_boundary(row_abs_start)
                && display_text.is_char_boundary(row_abs_end)
            {
                &display_text[row_abs_start..row_abs_end]
            } else {
                row.text.as_str()
            };

            let row_selection = if has_preedit {
                None
            } else {
                selection_range.and_then(|(sel_start, sel_end)| {
                    let clipped_start = row_abs_start.max(sel_start);
                    let clipped_end = row_abs_end.min(sel_end);
                    if clipped_start < clipped_end {
                        Some((clipped_start - row_abs_start, clipped_end - row_abs_start))
                    } else {
                        None
                    }
                })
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
                    let mut cuts = vec![t_start, t_end];
                    if let Some(c_pos) = rel_cursor
                        && c_pos > t_start
                        && c_pos < t_end
                    {
                        cuts.push(c_pos);
                    }
                    if let Some((sel_start, sel_end)) = row_selection {
                        for boundary in [sel_start, sel_end] {
                            if boundary > t_start && boundary < t_end {
                                cuts.push(boundary);
                            }
                        }
                    }
                    cuts.sort_unstable();
                    cuts.dedup();
                    for pair in cuts.windows(2) {
                        let seg_start = pair[0];
                        let seg_end = pair[1];
                        if seg_start >= seg_end
                            || !row_text.is_char_boundary(seg_start)
                            || !row_text.is_char_boundary(seg_end)
                        {
                            continue;
                        }
                        if rel_cursor == Some(seg_start) && !emitted_caret {
                            line_div = line_div.child(caret());
                            emitted_caret = true;
                        }
                        let is_selected = row_selection.is_some_and(|(sel_start, sel_end)| {
                            seg_start < sel_end && seg_end > sel_start
                        });
                        let mut el = div().flex_none().text_color(color);
                        if is_selected {
                            el = el.bg(theme.selection);
                        }
                        line_div =
                            line_div.child(el.child(row_text[seg_start..seg_end].to_owned()));
                    }
                }
                if !emitted_caret && rel_cursor == Some(row_text.len()) {
                    line_div = line_div.child(caret());
                    emitted_caret = true;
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
            content = content.child(line_div);
        }
    }

    let scroll_viewport = div()
        .id("composer-scroll")
        .flex()
        .flex_col()
        .w_full()
        .max_h(px(max_content_height))
        .overflow_y_scroll()
        .track_scroll(scroll_handle)
        .child(content);
    let mut outer = div().relative().w_full().child(scroll_viewport);
    if let Some(callback) = on_input_bounds {
        let observer = ViewportInputObserver::new(Some(callback), None);
        outer = outer.child(div().absolute().inset_0().child(observer));
    }
    if scroll_geometry.visible {
        outer = outer.child(div().absolute().top(px(0.0)).right(px(0.0)).h_full().child(
            render_scrollbar(scroll_geometry, visible_content_height, theme),
        ));
    }
    input_box = input_box.child(outer);
    let card = composer_card(theme, focused, false).child(input_box).child(
        div()
            .px(px(13.0))
            .pb(px(9.0))
            .pt(px(3.0))
            .border_t_1()
            .border_color(theme.border.opacity(0.35))
            .child(render_context_bar(
                prompt,
                cwd,
                git_branch,
                branch_control,
                Some(&hint_keys),
                theme,
            )),
    );
    composer_outer().child(card).into_any_element()
}

/// Renders the masked password input inside the same floating composer card.
#[allow(clippy::too_many_arguments)]
pub fn render_password_composer(
    password_before: usize,
    password_after: usize,
    prompt_text: &str,
    prompt: &PromptConfig,
    cwd: Option<&str>,
    git_branch: Option<&str>,
    font_family: &str,
    font_size: f32,
    focused: bool,
    caret_visible: bool,
    theme: &Theme,
    i18n: &I18n,
) -> AnyElement {
    let hint_keys = i18n.t(MessageId::PromptPasswordHintKeys);
    let placeholder = i18n.t(MessageId::PromptPasswordPlaceholder);
    let label = i18n.t(MessageId::PromptPassword);
    let font_px = font_size.clamp(10.0, 28.0);
    let caret_height = (font_px * 1.25).max(16.0);

    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(13.0))
        .py(px(10.0))
        .font_family(font_family.to_owned())
        .text_size(px(font_px));

    row = row.child(
        div()
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(3.0))
            .bg(theme.surface_elevated)
            .text_size(px(10.5))
            .text_color(theme.warning)
            .child(label),
    );
    if !prompt_text.is_empty() {
        row = row.child(
            div()
                .text_color(theme.foreground_muted)
                .child(truncate_header_text(prompt_text, 54)),
        );
    }
    let caret_color = if focused && caret_visible {
        theme.cursor
    } else {
        theme.background
    };
    let caret = div()
        .flex_none()
        .w(px(2.0))
        .h(px(caret_height))
        .rounded(px(1.0))
        .bg(caret_color);
    if password_before + password_after == 0 {
        row = row.child(caret);
        row = row.child(div().text_color(theme.foreground_muted).child(placeholder));
    } else {
        if password_before > 0 {
            row = row.child(
                div()
                    .text_color(theme.foreground)
                    .whitespace_nowrap()
                    .child("*".repeat(password_before.min(4096))),
            );
        }
        row = row.child(caret);
        if password_after > 0 {
            row = row.child(
                div()
                    .text_color(theme.foreground)
                    .whitespace_nowrap()
                    .child("*".repeat(password_after.min(4096))),
            );
        }
    }
    let card = composer_card(theme, focused, true).child(row).child(
        div()
            .px(px(13.0))
            .pb(px(9.0))
            .pt(px(3.0))
            .border_t_1()
            .border_color(theme.border.opacity(0.35))
            .child(render_context_bar(
                prompt,
                cwd,
                git_branch,
                None,
                Some(&hint_keys),
                theme,
            )),
    );
    composer_outer().child(card).into_any_element()
}

/// Renders the floating running composer card while a command runs or the
/// shell integration is unavailable (raw fallback grid remains above).
#[allow(clippy::too_many_arguments)]
pub fn render_running_dock(
    prompt: &PromptConfig,
    cwd: Option<&str>,
    git_branch: Option<&str>,
    status_text: &str,
    shell_flavor: Option<&str>,
    font_family: &str,
    font_size: f32,
    theme: &Theme,
) -> AnyElement {
    let font_px = font_size.clamp(10.0, 28.0);
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(13.0))
        .py(px(10.0))
        .font_family(font_family.to_owned())
        .text_size(px(font_px))
        .text_color(theme.foreground_muted);
    row = row.child(
        div()
            .text_color(prompt.resolved_color(theme))
            .font_weight(gpui::FontWeight::BOLD)
            .child(prompt.display_symbol().to_owned()),
    );
    row = row.child(div().child(status_text.to_owned()));
    if let Some(flavor) = shell_flavor {
        row = row.child(
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(3.0))
                .bg(theme.surface_elevated)
                .text_size(px(10.5))
                .text_color(theme.accent)
                .child(truncate_header_text(flavor, 24)),
        );
    }
    let card = composer_card(theme, false, false).child(row).child(
        div()
            .px(px(13.0))
            .pb(px(9.0))
            .pt(px(3.0))
            .border_t_1()
            .border_color(theme.border.opacity(0.35))
            .child(render_context_bar(
                prompt, cwd, git_branch, None, None, theme,
            )),
    );
    composer_outer().child(card).into_any_element()
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
