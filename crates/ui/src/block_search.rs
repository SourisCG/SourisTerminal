//! In-stream block search model (`Ctrl+F`) and Warp-style find bar overlay.

use gpui::{AnyElement, Context, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::wrap::display_width;
use souris_terminal_core::blocks::{BlockId, CommandBlock};
use souris_terminal_core::engine::CellSnapshot;

use crate::blocks::selection::command_display_text;
use crate::components::button::ghost_icon_button;
use crate::theme::Theme;

/// Maximum matches retained for one search query.
pub const BLOCK_SEARCH_MAX_MATCHES: usize = 500;

/// Which line of a command block contains a search match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchLineKind {
    Command,
    OutputRow(usize),
}

/// One highlighted occurrence inside a block command or output row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSearchMatch {
    pub block_id: BlockId,
    pub kind: SearchLineKind,
    /// Inclusive starting terminal cell column.
    pub start_col: usize,
    /// Inclusive ending terminal cell column.
    pub end_col: usize,
}

/// Interactive `Ctrl+F` block search state.
#[derive(Debug, Clone, Default)]
pub struct BlockSearchState {
    pub open: bool,
    pub query: String,
    pub matches: Vec<BlockSearchMatch>,
    pub selected: usize,
}

impl BlockSearchState {
    /// Opens the find bar and clears any previous query.
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.matches.clear();
        self.selected = 0;
    }

    /// Closes and clears the find bar.
    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.selected = 0;
    }

    /// Updates the query and recomputes matches against visible block content.
    pub fn update_query(&mut self, query: String, blocks: &[CommandBlock], max_cmd_chars: usize) {
        self.query = query;
        self.matches = find_matches(blocks, max_cmd_chars, &self.query);
        self.selected = 0;
    }

    /// Selects the next match (wrapping around).
    pub fn select_next(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.matches.len();
    }

    /// Selects the previous match (wrapping around).
    pub fn select_prev(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.matches.len() - 1
        } else {
            self.selected - 1
        };
    }

    /// Returns the currently selected match.
    pub fn selected_match(&self) -> Option<BlockSearchMatch> {
        self.matches.get(self.selected).copied()
    }
}

/// Finds case-insensitive literal occurrences of `query` in block commands and
/// expanded output rows, preserving stream order.
pub fn find_matches(
    blocks: &[CommandBlock],
    max_cmd_chars: usize,
    query: &str,
) -> Vec<BlockSearchMatch> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for block in blocks {
        if out.len() >= BLOCK_SEARCH_MAX_MATCHES {
            break;
        }
        let command = command_display_text(block, max_cmd_chars);
        let lower = command.to_ascii_lowercase();
        let mut from = 0usize;
        while let Some(rel) = lower[from..].find(&needle) {
            let start = from + rel;
            let end = start + needle.len();
            let start_col = display_width(&command[..start]);
            let width = display_width(&command[start..end]);
            if width > 0 {
                out.push(BlockSearchMatch {
                    block_id: block.id,
                    kind: SearchLineKind::Command,
                    start_col,
                    end_col: start_col + width - 1,
                });
                if out.len() >= BLOCK_SEARCH_MAX_MATCHES {
                    break;
                }
            }
            from = end.max(start + 1);
            if from >= lower.len() {
                break;
            }
        }
        if block.collapsed || out.len() >= BLOCK_SEARCH_MAX_MATCHES {
            continue;
        }
        for (row_idx, cells) in block.output_rows.iter().enumerate() {
            for (start_col, end_col) in find_matches_in_cells(cells, &needle) {
                out.push(BlockSearchMatch {
                    block_id: block.id,
                    kind: SearchLineKind::OutputRow(row_idx),
                    start_col,
                    end_col,
                });
                if out.len() >= BLOCK_SEARCH_MAX_MATCHES {
                    return out;
                }
            }
        }
    }
    out
}

fn find_matches_in_cells(cells: &[CellSnapshot], needle: &str) -> Vec<(usize, usize)> {
    let mut text = String::new();
    let mut char_entries: Vec<(usize, usize, usize)> = Vec::new();
    for (cell_idx, cell) in cells.iter().enumerate() {
        if cell.wide_spacer {
            continue;
        }
        let byte_start = text.len();
        text.push(cell.ch);
        for &zw in &cell.zerowidth {
            text.push(zw);
        }
        char_entries.push((byte_start, text.len(), cell_idx));
    }
    if text.is_empty() || needle.is_empty() {
        return Vec::new();
    }
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = lower[from..].find(needle) {
        let start = from + rel;
        let end = start + needle.len();
        let first = char_entries
            .iter()
            .find(|&&(_, byte_end, _)| byte_end > start);
        let last = char_entries
            .iter()
            .rev()
            .find(|&&(byte_start, _, _)| byte_start < end);
        if let (Some(&(_, _, start_col)), Some(&(_, _, end_col))) = (first, last) {
            out.push((start_col, end_col));
        }
        from = end.max(start + 1);
        if from >= lower.len() {
            break;
        }
    }
    out
}

/// Renders the floating Warp-style find bar overlay in the top-right corner of the stream.
#[allow(clippy::too_many_arguments)]
pub fn render_block_search_bar<V: 'static>(
    state: &BlockSearchState,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_close: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_prev: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_next: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let title = i18n.t(MessageId::BlockSearchTitle);
    let placeholder = i18n.t(MessageId::BlockSearchPlaceholder);
    let empty = i18n.t(MessageId::BlockSearchEmpty);
    let hint = i18n.t(MessageId::BlockSearchHintKeys);
    let close_label = i18n.t(MessageId::ActionClose);
    let prev_label = i18n.t(MessageId::ActionPreviousMatch);
    let next_label = i18n.t(MessageId::ActionNextMatch);
    let count = if state.query.trim().is_empty() {
        String::new()
    } else if state.matches.is_empty() {
        empty.clone()
    } else {
        i18n.t_args(
            MessageId::BlockSearchCount,
            &[
                ("current", (state.selected + 1).to_string()),
                ("total", state.matches.len().to_string()),
            ],
        )
    };
    let query_text = if state.query.is_empty() {
        placeholder
    } else {
        format!("{}▏", state.query)
    };

    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .w_full()
        .child(
            div()
                .flex_none()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(theme.accent),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(title),
        )
        .child(div().flex_1());
    if !count.is_empty() {
        header = header.child(
            div()
                .flex_none()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.background)
                .border_1()
                .border_color(theme.border)
                .text_size(px(10.5))
                .text_color(theme.accent)
                .child(count),
        );
    }
    header = header
        .child(ghost_icon_button(
            ("block-search-prev", 0u64),
            "↑",
            prev_label,
            false,
            theme,
            cx,
            move |view, _ev, _win, cx| on_prev(view, cx),
        ))
        .child(ghost_icon_button(
            ("block-search-next", 0u64),
            "↓",
            next_label,
            false,
            theme,
            cx,
            move |view, _ev, _win, cx| on_next(view, cx),
        ))
        .child(ghost_icon_button(
            ("block-search-close", 0u64),
            "×",
            close_label,
            false,
            theme,
            cx,
            move |view, _ev, _win, cx| on_close(view, cx),
        ));

    div()
        .id("block-search-bar")
        .absolute()
        .top(px(12.0))
        .right(px(16.0))
        .w(px(390.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(10.0))
        .rounded(px(12.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.accent.opacity(0.45))
        .shadow_xl()
        .occlude()
        .text_size(px(12.0))
        .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .child(header)
        .child(
            div()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(theme.background)
                .border_1()
                .border_color(if state.query.is_empty() {
                    theme.border
                } else {
                    theme.accent.opacity(0.55)
                })
                .text_size(px(12.5))
                .text_color(if state.query.is_empty() {
                    theme.foreground_muted
                } else {
                    theme.foreground
                })
                .child(query_text),
        )
        .child(
            div()
                .px(px(2.0))
                .text_size(px(10.5))
                .text_color(theme.foreground_muted)
                .child(hint),
        )
        .into_any_element()
}
