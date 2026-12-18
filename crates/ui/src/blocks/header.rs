//! Warp-style command block cards and active-command header rendering.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyElement, ClipboardItem, Context, Hsla, IntoElement, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::wrap::byte_range_for_cell_cols;
use souris_terminal_core::blocks::{BlockId, BlockStatus, CommandBlock};
use souris_terminal_core::engine::{CellSnapshot, CellStyleSnapshot, UnderlineStyleKind};

use crate::blocks::output::BlockOutputElement;
use crate::components::button::toolbar_button;
use crate::components::tooltip::TooltipBubble;
use crate::editor::view::{token_color, tokenize_prompt_line};
use crate::prompt::PromptConfig;
use crate::session_log::{SessionRecord, format_local_timestamp};
use crate::terminal::grid_element::{
    BoundsObserver, GRID_PADDING_X, ViewportInputObserver, resolve_cell_colors,
};
use crate::terminal::metrics::CellMetrics;
use crate::terminal::text_cache::GlyphRunCache;
use crate::theme::Theme;

/// Replaces a leading home-directory prefix (`$HOME` / `%USERPROFILE%`) with `~`
/// for clean CWD pills, honoring platform case and separator rules.
pub fn shorten_home_path(path: &str) -> String {
    match home_directory_string() {
        Some(home) => shorten_home_path_for(path, &home, cfg!(target_os = "windows")),
        None => path.to_owned(),
    }
}

fn home_directory_string() -> Option<String> {
    #[cfg(target_os = "windows")]
    let env_home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(target_os = "windows"))]
    let env_home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    env_home
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
        .or_else(|| {
            directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_string_lossy().into_owned())
        })
}

/// Testable variant of [`shorten_home_path`] with an explicit home directory
/// and platform semantics (Windows: case-insensitive, `/` and `\` separators).
pub fn shorten_home_path_for(path: &str, home: &str, windows_semantics: bool) -> String {
    if path.is_empty() || home.is_empty() {
        return path.to_owned();
    }
    let home = trim_home_trailing_separators(home, windows_semantics);
    if home.is_empty() || is_root_home(home, windows_semantics) {
        return path.to_owned();
    }
    let path_norm = normalize_home_compare(path, windows_semantics);
    let home_norm = normalize_home_compare(home, windows_semantics);
    if !path_norm.starts_with(&home_norm) {
        return path.to_owned();
    }
    let rest = &path[home.len()..];
    if rest.is_empty() {
        return "~".to_owned();
    }
    let first = rest.chars().next().unwrap_or('\0');
    let boundary = first == '/' || (windows_semantics && first == '\\');
    if !boundary {
        return path.to_owned();
    }
    format!("~{rest}")
}

fn trim_home_trailing_separators(home: &str, windows_semantics: bool) -> &str {
    let mut trimmed = home;
    while trimmed.len() > 1 {
        let bytes = trimmed.as_bytes();
        let last = *bytes.last().unwrap_or(&0);
        let is_sep = last == b'/' || (windows_semantics && last == b'\\');
        if !is_sep {
            break;
        }
        if windows_semantics
            && bytes.len() == 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
        {
            break;
        }
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    trimmed
}

fn is_root_home(home: &str, windows_semantics: bool) -> bool {
    if home == "/" {
        return true;
    }
    if windows_semantics {
        let bytes = home.as_bytes();
        return bytes.len() == 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'/' || bytes[2] == b'\\');
    }
    false
}

fn normalize_home_compare(value: &str, windows_semantics: bool) -> String {
    if !windows_semantics {
        return value.to_owned();
    }
    value
        .chars()
        .map(|c| {
            if c == '/' {
                '\\'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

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

/// Renders captured shell prompt cells (`133;A→B`) inline preserving their real
/// ANSI/256/truecolor foreground colors and bold/italic attributes.
#[allow(dead_code)]
pub(crate) fn render_styled_prompt_inline(
    rows: &[Vec<CellSnapshot>],
    font_family: &str,
    theme: &Theme,
) -> Option<AnyElement> {
    let mut non_empty_rows = Vec::new();
    for row in rows {
        let has_content = row
            .iter()
            .any(|c| !c.wide_spacer && (c.ch != ' ' || !c.zerowidth.is_empty()));
        if has_content {
            non_empty_rows.push(render_styled_output_row(row, theme));
        }
    }
    if non_empty_rows.is_empty() {
        return None;
    }
    let mut col = div()
        .flex()
        .flex_col()
        .font_family(font_family.to_owned())
        .text_size(px(11.5))
        .overflow_hidden();
    for el in non_empty_rows {
        col = col.child(el);
    }
    Some(col.into_any_element())
}

/// Formats block duration using localized `ms` or `s` templates.
pub fn format_block_duration(block: &CommandBlock, i18n: &I18n) -> Option<String> {
    let dur = block.duration.or_else(|| {
        matches!(block.status, BlockStatus::Running).then(|| block.started_at.elapsed())
    })?;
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

/// Animation frames for a running command block indicator.
const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Returns the spinner glyph for the given elapsed running time.
pub fn spinner_frame(elapsed: Duration) -> &'static str {
    let idx = ((elapsed.as_millis() / 100) as usize) % SPINNER_FRAMES.len();
    SPINNER_FRAMES[idx]
}

/// Returns the Warp-style status rail color for a command block.
pub fn block_status_rail_color(block: &CommandBlock, theme: &Theme) -> Hsla {
    if block.bookmarked {
        return theme.accent;
    }
    match block.status {
        BlockStatus::Running => theme.accent,
        BlockStatus::Succeeded => theme.success.opacity(0.55),
        BlockStatus::Failed(_) => theme.error,
        BlockStatus::CompletedUnknown => theme.foreground_muted.opacity(0.45),
    }
}

/// Returns the compact status glyph for a block.
pub fn block_status_glyph(block: &CommandBlock) -> &'static str {
    if matches!(block.status, BlockStatus::Running) {
        return spinner_frame(block.started_at.elapsed());
    }
    match block.status {
        BlockStatus::Succeeded => "✓",
        BlockStatus::Failed(_) => "✗",
        BlockStatus::Running => "⠋",
        BlockStatus::CompletedUnknown => "•",
    }
}

/// Renders a compact Warp-style header bar above the raw grid fallback.
pub fn render_block_header<V: 'static>(
    block: &CommandBlock,
    theme: &Theme,
    i18n: &I18n,
    max_cmd_chars: usize,
    cx: &mut Context<V>,
) -> AnyElement {
    let (badge_text, badge_color) = block_status_badge(block, i18n, theme);
    let duration_text = format_block_duration(block, i18n).map(|value| format!("({value})"));
    let cwd_text = block
        .cwd
        .as_deref()
        .map(shorten_home_path)
        .map(|c| truncate_header_text(&c, 44));
    let branch_text = block
        .git_branch
        .as_deref()
        .filter(|branch| !branch.is_empty())
        .map(|branch| format!("git:({})", truncate_header_text(branch, 28)));
    let cmd_display = truncate_header_text(&block.command, max_cmd_chars);
    let copy_label = i18n.t(MessageId::BlockCopyCommand);
    let command_for_copy = block.command.clone();
    let group_name = format!("block-header-{}", block.id.0);

    let mut meta_left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .text_color(block_status_rail_color(block, theme))
                .child(block_status_glyph(block)),
        );
    if let Some(cwd) = cwd_text {
        meta_left = meta_left.child(
            div()
                .truncate()
                .text_color(theme.foreground_muted)
                .child(cwd),
        );
    }
    if let Some(branch) = branch_text {
        meta_left = meta_left.child(div().flex_none().text_color(theme.success).child(branch));
    }
    if block.bookmarked {
        meta_left = meta_left.child(div().flex_none().text_color(theme.accent).child("★"));
    }
    let mut meta_right = div().flex().flex_row().items_center().gap(px(6.0));
    if let Some(dur) = duration_text {
        meta_right = meta_right.child(
            div()
                .flex_none()
                .text_color(theme.foreground_muted)
                .child(dur),
        );
    }
    if !matches!(block.status, BlockStatus::Succeeded) {
        meta_right = meta_right.child(
            div()
                .px(px(5.0))
                .py(px(0.0))
                .rounded(px(3.0))
                .bg(theme.surface_elevated)
                .text_size(px(10.5))
                .text_color(badge_color)
                .child(badge_text),
        );
    }
    meta_right = meta_right.child(block_action_icon(
        ("block-header-copy", block.id.0),
        "⧉",
        &copy_label,
        theme.foreground_muted,
        theme,
        cx,
        move |_view, _ev, _win, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(command_for_copy.clone()));
        },
    ));

    let meta_row = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w_full()
        .pl(px(10.0))
        .pr(px(6.0))
        .pt(px(5.0))
        .pb(px(1.0))
        .text_size(px(11.0))
        .child(meta_left)
        .child(meta_right);

    let command_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .pl(px(10.0))
        .pr(px(10.0))
        .pb(px(4.0))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .text_size(px(11.5))
                .text_color(theme.accent)
                .font_weight(gpui::FontWeight::BOLD)
                .child("❯"),
        )
        .child(
            div()
                .overflow_hidden()
                .text_size(px(12.5))
                .font_family("monospace")
                .child(render_highlighted_command(&cmd_display, theme)),
        );

    div()
        .group(group_name)
        .flex()
        .flex_row()
        .w_full()
        .bg(theme.background)
        .border_b_1()
        .border_color(theme.border.opacity(0.45))
        .child(
            div()
                .w(px(2.0))
                .flex_none()
                .self_stretch()
                .bg(block_status_rail_color(block, theme)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(meta_row)
                .child(command_row),
        )
        .into_any_element()
}

/// Renders a full-width Warp-style command block with a status rail, compact
/// metadata header, highlighted command, hover actions, and ANSI output.
#[allow(clippy::too_many_arguments)]
pub fn render_command_block_card<V: 'static>(
    block: &CommandBlock,
    prompt: &PromptConfig,
    font_family: &str,
    font_size: f32,
    metrics: CellMetrics,
    text_cache: Rc<RefCell<GlyphRunCache>>,
    output_rows: Arc<Vec<Vec<CellSnapshot>>>,
    theme: &Theme,
    i18n: &I18n,
    max_cmd_chars: usize,
    cx: &mut Context<V>,
    on_toggle_collapse: impl Fn(&mut V, BlockId, &mut Context<V>) + Copy + 'static,
    on_toggle_bookmark: impl Fn(&mut V, BlockId, &mut Context<V>) + Copy + 'static,
    on_rerun: impl Fn(&mut V, BlockId, &mut Context<V>) + Copy + 'static,
    command_selection: Option<(usize, usize)>,
    output_selection_rows: Option<Vec<Option<(usize, usize)>>>,
    on_command_bounds: Option<BoundsObserver>,
    on_output_bounds: Option<BoundsObserver>,
) -> AnyElement {
    let (badge_text, badge_color) = block_status_badge(block, i18n, theme);
    let duration_text = format_block_duration(block, i18n).map(|value| format!("({value})"));
    let cmd_display = truncate_header_text(&block.command, max_cmd_chars);
    let copy_cmd_label = i18n.t(MessageId::BlockCopyCommand);
    let copy_out_label = i18n.t(MessageId::BlockCopyOutput);
    let copy_block_label = i18n.t(MessageId::BlockCopyBlock);
    let rerun_label = i18n.t(MessageId::BlockRerun);
    let bookmark_label = if block.bookmarked {
        i18n.t(MessageId::BlockUnbookmark)
    } else {
        i18n.t(MessageId::BlockBookmark)
    };
    let collapse_label = if block.collapsed {
        i18n.t(MessageId::BlockExpand)
    } else {
        i18n.t(MessageId::BlockCollapse)
    };
    let command_for_copy = block.command.clone();
    let output_for_copy = block.output_plain_text();
    let block_for_copy = block.combined_plain_text();
    let has_output = !block.output_rows.is_empty();
    let block_id = block.id;
    let group_name = format!("block-card-{}", block_id.0);
    let cwd_text = block
        .cwd
        .as_deref()
        .map(shorten_home_path)
        .map(|c| truncate_header_text(&c, 44));
    let branch_text = block
        .git_branch
        .as_deref()
        .filter(|branch| !branch.is_empty())
        .map(|branch| format!("git:({})", truncate_header_text(branch, 28)));

    let mut meta_left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .text_color(block_status_rail_color(block, theme))
                .child(block_status_glyph(block)),
        );
    if let Some(cwd) = cwd_text {
        meta_left = meta_left.child(
            div()
                .truncate()
                .text_color(theme.foreground_muted)
                .child(cwd),
        );
    }
    if let Some(branch) = branch_text {
        meta_left = meta_left.child(div().flex_none().text_color(theme.success).child(branch));
    }
    if block.bookmarked {
        meta_left = meta_left.child(div().flex_none().text_color(theme.accent).child("★"));
    }

    let mut actions = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(1.0))
        .opacity(0.62)
        .group_hover(group_name.clone(), |style| style.opacity(1.0));

    if let Some(dur) = duration_text {
        actions = actions.child(
            div()
                .mr(px(4.0))
                .flex_none()
                .text_color(theme.foreground_muted)
                .child(dur),
        );
    }
    if !matches!(block.status, BlockStatus::Succeeded) {
        actions = actions.child(
            div()
                .mr(px(3.0))
                .px(px(5.0))
                .py(px(0.0))
                .rounded(px(3.0))
                .bg(theme.surface_elevated)
                .text_size(px(10.5))
                .text_color(badge_color)
                .child(badge_text),
        );
    }

    actions = actions
        .child(block_action_icon(
            ("card-copy-cmd", block_id.0),
            "⧉",
            &copy_cmd_label,
            theme.foreground_muted,
            theme,
            cx,
            move |_view, _ev, _win, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(command_for_copy.clone()));
            },
        ))
        .child(block_action_icon(
            ("card-copy-block", block_id.0),
            "❐",
            &copy_block_label,
            theme.foreground_muted,
            theme,
            cx,
            move |_view, _ev, _win, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(block_for_copy.clone()));
            },
        ))
        .child(block_action_icon(
            ("card-rerun", block_id.0),
            "↻",
            &rerun_label,
            theme.foreground_muted,
            theme,
            cx,
            move |view, _ev, _win, cx| {
                on_rerun(view, block_id, cx);
            },
        ));
    if has_output {
        actions = actions.child(block_action_icon(
            ("card-copy-out", block_id.0),
            "▤",
            &copy_out_label,
            theme.foreground_muted,
            theme,
            cx,
            move |_view, _ev, _win, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(output_for_copy.clone()));
            },
        ));
    }
    actions = actions.child(block_action_icon(
        ("card-toggle-bookmark", block_id.0),
        if block.bookmarked { "★" } else { "☆" },
        &bookmark_label,
        if block.bookmarked {
            theme.accent
        } else {
            theme.foreground_muted
        },
        theme,
        cx,
        move |view, _ev, _win, cx| {
            on_toggle_bookmark(view, block_id, cx);
        },
    ));
    if has_output {
        actions = actions.child(block_action_icon(
            ("card-toggle-collapse", block_id.0),
            if block.collapsed { "⌄" } else { "⌃" },
            &collapse_label,
            theme.foreground_muted,
            theme,
            cx,
            move |view, _ev, _win, cx| {
                on_toggle_collapse(view, block_id, cx);
            },
        ));
    }

    let meta_row = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w_full()
        .pl(px(10.0))
        .pr(px(6.0))
        .pt(px(6.0))
        .pb(px(1.0))
        .text_size(px(11.0))
        .child(meta_left)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .flex_none()
                .child(actions),
        );

    let mut command_row = div()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .pl(px(10.0))
        .pr(px(10.0))
        .py(px(1.0))
        .font_family(font_family.to_owned())
        .text_size(px(font_size.clamp(11.0, 20.0)));
    if let Some(callback) = on_command_bounds {
        command_row = command_row.child(
            div()
                .absolute()
                .inset_0()
                .child(ViewportInputObserver::new(Some(callback), None)),
        );
    }
    command_row = command_row.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .min_w(px(0.0))
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .text_color(theme.accent)
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(prompt.display_symbol().to_owned()),
            )
            .child(render_highlighted_command_selected(
                &cmd_display,
                theme,
                command_selection,
            )),
    );

    let mut body_col = div()
        .flex()
        .flex_col()
        .w_full()
        .child(meta_row)
        .child(command_row);

    if !block.collapsed && has_output {
        let mut output_box = div()
            .flex()
            .flex_col()
            .w_full()
            .pl(px(GRID_PADDING_X + 14.0))
            .pr(px(GRID_PADDING_X))
            .pt(px(3.0))
            .pb(px(8.0))
            .gap(px(2.0))
            .bg(theme.background);

        if block.output_truncated_lines > 0 {
            let notice = i18n.t_args(
                MessageId::BlockOutputTruncated,
                &[("count", block.output_truncated_lines.to_string())],
            );
            output_box = output_box.child(
                div()
                    .pb(px(4.0))
                    .text_size(px(11.0))
                    .text_color(theme.foreground_muted)
                    .child(notice),
            );
        }

        output_box = output_box.child(BlockOutputElement::new(
            output_rows,
            theme.clone(),
            font_family.to_owned(),
            metrics,
            text_cache,
            output_selection_rows,
            block.live_cursor,
            on_output_bounds,
        ));
        body_col = body_col.child(output_box);
    } else if block.collapsed && has_output {
        let hidden = i18n.t_args(
            MessageId::BlockHiddenLines,
            &[("count", block.output_rows.len().to_string())],
        );
        body_col = body_col.child(
            div()
                .pl(px(GRID_PADDING_X + 14.0))
                .pb(px(7.0))
                .text_size(px(11.0))
                .text_color(theme.foreground_muted)
                .child(hidden),
        );
    }

    div()
        .group(group_name)
        .flex()
        .flex_row()
        .w_full()
        .bg(theme.background)
        .border_b_1()
        .border_color(theme.border.opacity(0.45))
        .child(
            div()
                .w(px(2.0))
                .flex_none()
                .self_stretch()
                .bg(block_status_rail_color(block, theme)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(body_col),
        )
        .into_any_element()
}

fn block_status_badge(block: &CommandBlock, i18n: &I18n, theme: &Theme) -> (String, Hsla) {
    match block.status {
        BlockStatus::Running => (i18n.t(MessageId::StatusRunning), theme.accent),
        BlockStatus::Succeeded => (
            format!("✓ {}", i18n.t(MessageId::BlockExitOk)),
            theme.success,
        ),
        BlockStatus::Failed(code) => (
            format!(
                "✗ {}",
                i18n.t_args(MessageId::BlockExitError, &[("code", code.to_string())])
            ),
            theme.error,
        ),
        BlockStatus::CompletedUnknown => (i18n.t(MessageId::StatusReady), theme.foreground_muted),
    }
}

fn render_highlighted_command(cmd: &str, theme: &Theme) -> AnyElement {
    render_highlighted_command_selected(cmd, theme, None)
}

fn render_highlighted_command_selected(
    cmd: &str,
    theme: &Theme,
    selection_cells: Option<(usize, usize)>,
) -> AnyElement {
    let selection_bytes =
        selection_cells.map(|(start, end)| byte_range_for_cell_cols(cmd, start, end));
    let tokens = tokenize_prompt_line(cmd);
    if tokens.is_empty() {
        let mut el = div().text_color(theme.foreground);
        if selection_bytes
            .as_ref()
            .is_some_and(|range| !range.is_empty())
        {
            el = el.bg(theme.selection);
        }
        return el.child(cmd.to_owned()).into_any_element();
    }
    let mut row = div().flex().flex_row().items_center();
    for (kind, start, end) in tokens {
        let mut cuts = vec![start, end];
        if let Some(range) = &selection_bytes {
            for boundary in [range.start, range.end] {
                if boundary > start && boundary < end {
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
                || !cmd.is_char_boundary(seg_start)
                || !cmd.is_char_boundary(seg_end)
            {
                continue;
            }
            let selected = selection_bytes
                .as_ref()
                .is_some_and(|range| seg_start < range.end && seg_end > range.start);
            let mut seg = div().text_color(token_color(kind, theme)).font_weight(
                if matches!(kind, crate::editor::view::PromptTokenKind::Command) {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                },
            );
            if selected {
                seg = seg.bg(theme.selection);
            }
            row = row.child(seg.child(cmd[seg_start..seg_end].to_owned()));
        }
    }
    row.into_any_element()
}

fn render_styled_output_row(cells: &[CellSnapshot], theme: &Theme) -> AnyElement {
    // Trim trailing default-styled spaces so block lines stay compact.
    let mut last_non_blank = 0usize;
    for (idx, c) in cells.iter().enumerate() {
        if c.wide_spacer {
            continue;
        }
        let (_, bg) = resolve_cell_colors(c.style, theme);
        let has_bg = bg != theme.background;
        if c.ch != ' '
            || !c.zerowidth.is_empty()
            || has_bg
            || c.style.underline != UnderlineStyleKind::None
            || c.style.strikethrough
        {
            last_non_blank = idx + 1;
        }
    }

    if last_non_blank == 0 {
        return div().h(px(16.0)).into_any_element();
    }

    let mut row_div = div()
        .flex()
        .flex_row()
        .items_center()
        .min_h(px(18.0))
        .whitespace_nowrap();

    let mut run_text = String::new();
    let mut run_style: Option<(Hsla, Hsla, CellStyleSnapshot)> = None;

    for cell in &cells[..last_non_blank] {
        if cell.wide_spacer {
            continue;
        }
        let (mut fg, bg) = resolve_cell_colors(cell.style, theme);
        if cell.style.dim {
            fg.a *= 0.65;
        }
        let same_run = run_style.is_some_and(|(cur_fg, cur_bg, cur_st)| {
            cur_fg == fg
                && cur_bg == bg
                && cur_st.bold == cell.style.bold
                && cur_st.italic == cell.style.italic
                && cur_st.underline == cell.style.underline
                && cur_st.strikethrough == cell.style.strikethrough
        });
        if !same_run {
            if !run_text.is_empty()
                && let Some((p_fg, p_bg, p_st)) = run_style.take()
            {
                row_div = row_div.child(styled_span(
                    std::mem::take(&mut run_text),
                    p_fg,
                    p_bg,
                    p_st,
                    theme,
                ));
            }
            run_style = Some((fg, bg, cell.style));
        }
        run_text.push(cell.ch);
        for &zw in &cell.zerowidth {
            run_text.push(zw);
        }
    }
    if !run_text.is_empty()
        && let Some((p_fg, p_bg, p_st)) = run_style.take()
    {
        row_div = row_div.child(styled_span(run_text, p_fg, p_bg, p_st, theme));
    }

    row_div.into_any_element()
}

fn styled_span(
    text: String,
    fg: Hsla,
    bg: Hsla,
    style: CellStyleSnapshot,
    theme: &Theme,
) -> AnyElement {
    let mut span = div().text_color(fg);
    if bg != theme.background {
        span = span.bg(bg);
    }
    if style.bold {
        span = span.font_weight(gpui::FontWeight::BOLD);
    }
    if style.italic {
        span = span.italic();
    }
    if style.underline != UnderlineStyleKind::None {
        span = span.border_b_1().border_color(fg);
    }
    span.child(text).into_any_element()
}

fn block_action_icon<V: 'static>(
    id: (&'static str, u64),
    glyph: &'static str,
    tooltip: &str,
    color: Hsla,
    theme: &Theme,
    cx: &mut Context<V>,
    on_click: impl Fn(&mut V, &gpui::ClickEvent, &mut gpui::Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let hover_bg = theme.border;
    let hover_fg = theme.foreground;
    let tooltip_theme = theme.clone();
    let tooltip_label = tooltip.to_owned();
    div()
        .id(id)
        .w(px(21.0))
        .h(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .text_size(px(11.5))
        .text_color(color)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .on_click(cx.listener(on_click))
        .hoverable_tooltip(move |_window, cx| {
            cx.new(|_| TooltipBubble::new(&tooltip_theme, tooltip_label.clone(), None::<String>))
                .into()
        })
        .tooltip_show_delay(Duration::from_millis(160))
        .child(glyph)
        .into_any_element()
}

/// Renders a compact local timestamp separator between spaced command blocks.
pub fn render_session_separator(epoch_ms: i64, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(12.0))
        .pt(px(7.0))
        .pb(px(3.0))
        .text_size(px(10.5))
        .text_color(theme.foreground_muted)
        .child(div().flex_none().child(format_local_timestamp(epoch_ms)))
        .child(div().flex_1().h(px(1.0)).bg(theme.border.opacity(0.35)))
        .into_any_element()
}

/// Renders the dismissible previous-session card shown in an empty block stream.
#[allow(clippy::too_many_arguments)]
pub fn render_previous_session_card<V: 'static>(
    started_at_ms: i64,
    records: &[SessionRecord],
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_use: impl Fn(&mut V, String, &mut Context<V>) + Copy + 'static,
    on_dismiss: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_dont_show: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let title = i18n.t_args(
        MessageId::PreviousSessionTitle,
        &[("time", format_local_timestamp(started_at_ms))],
    );
    let count = i18n.t_args(
        MessageId::PreviousSessionCount,
        &[("count", records.len().to_string())],
    );
    let hint = i18n.t(MessageId::PreviousSessionHint);
    let dismiss = i18n.t(MessageId::ActionDismiss);
    let dont_show = i18n.t(MessageId::PreviousSessionDontShow);

    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .w_full()
        .max_w(px(520.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .text_size(px(11.5))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(theme.foreground_muted)
                                .child(count),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(toolbar_button(
                            "previous-session-dismiss",
                            dismiss,
                            false,
                            theme,
                            cx,
                            move |view, _ev, _win, cx| {
                                on_dismiss(view, cx);
                            },
                        ))
                        .child(toolbar_button(
                            "previous-session-dont-show",
                            dont_show,
                            false,
                            theme,
                            cx,
                            move |view, _ev, _win, cx| {
                                on_dont_show(view, cx);
                            },
                        )),
                ),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(theme.foreground_muted)
                .child(hint),
        );

    let total = records.len();
    let start = total.saturating_sub(5);
    for (row_offset, record) in records[start..].iter().enumerate() {
        let command = record.command.clone();
        let exit = match record.exit_code {
            Some(0) => "✓ 0".to_owned(),
            Some(code) => format!("✗ {code}"),
            None => String::new(),
        };
        let duration = record.duration_ms.map(|ms| {
            if ms < 1_000 {
                format!("{ms} ms")
            } else {
                format!("{:.2} s", ms as f64 / 1_000.0)
            }
        });
        let mut row = div()
            .id(("previous-session-row", row_offset as u64))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .w_full()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(theme.surface_elevated)
            .text_size(px(11.0))
            .cursor_pointer()
            .hover(|style| style.bg(theme.border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                on_use(view, command.clone(), cx);
            }))
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(theme.foreground)
                    .child(record.command.clone()),
            );
        if !exit.is_empty() || duration.is_some() {
            let mut meta = div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_size(px(10.5))
                .text_color(theme.foreground_muted);
            if let Some(dur) = duration {
                meta = meta.child(dur);
            }
            if !exit.is_empty() {
                meta = meta.child(
                    div()
                        .text_color(if record.exit_code == Some(0) {
                            theme.success
                        } else {
                            theme.error
                        })
                        .child(exit),
                );
            }
            row = row.child(meta);
        }
        col = col.child(row);
    }
    col.into_any_element()
}
