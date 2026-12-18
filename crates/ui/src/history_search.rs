//! Explicit shell history reverse-search state (`Ctrl+R`) and inline history
//! autosuggestion helpers (opt-in setting, disabled by default).

use gpui::{AnyElement, Context, ScrollDelta, ScrollEvent, Window, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};

use crate::components::scrollbar::{compute_scrollbar_geometry, render_scrollbar};
use crate::layout::responsive::PopupPlacement;
use crate::theme::Theme;

/// Maximum rows visible in the history search popup before scrolling.
pub const HISTORY_SEARCH_MAX_VISIBLE_ROWS: usize = 8;
/// Height of one history search result row.
pub const HISTORY_SEARCH_ROW_HEIGHT: f32 = 28.0;
/// Header + footer chrome height for popup placement math.
pub const HISTORY_SEARCH_CHROME_HEIGHT: f32 = 76.0;

/// Returns the inline suffix for the newest command starting with `prefix`.
/// Commands are expected in recency order (newest first).
pub fn autosuggest_suffix(commands: &[String], prefix: &str) -> Option<String> {
    if prefix.is_empty() || prefix.contains(['\n', '\r']) {
        return None;
    }
    commands
        .iter()
        .find(|command| command.starts_with(prefix) && command.len() > prefix.len())
        .map(|command| command[prefix.len()..].to_owned())
}

/// Filters recency-ordered commands by case-insensitive substring terms while
/// preserving recency order.
pub fn filter_history(commands: &[String], query: &str) -> Vec<String> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return commands.to_vec();
    }
    commands
        .iter()
        .filter(|command| {
            let lower = command.to_lowercase();
            terms.iter().all(|term| lower.contains(term))
        })
        .cloned()
        .collect()
}

/// Interactive state for the `Ctrl+R` history search overlay.
#[derive(Debug, Clone, Default)]
pub struct HistorySearchState {
    pub open: bool,
    pub query: String,
    pub matches: Vec<String>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub visible_rows: usize,
}

impl HistorySearchState {
    /// Opens the search overlay over recency-ordered `commands`.
    pub fn open(&mut self, commands: &[String]) {
        self.open = true;
        self.query.clear();
        self.matches = commands.to_vec();
        self.selected = 0;
        self.scroll_offset = 0;
        self.visible_rows = HISTORY_SEARCH_MAX_VISIBLE_ROWS;
    }

    /// Closes and clears the overlay.
    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// Replaces the search query and refreshes matches while preserving recency.
    pub fn update_query(&mut self, query: String, commands: &[String]) {
        self.query = query;
        self.matches = filter_history(commands, &self.query);
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// Moves selection downward (wrapping around) and keeps it visible.
    pub fn select_next(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.matches.len();
        self.keep_visible();
    }

    /// Moves selection upward (wrapping around) and keeps it visible.
    pub fn select_prev(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.matches.len() - 1
        } else {
            self.selected - 1
        };
        self.keep_visible();
    }

    /// Returns the currently highlighted command, if any.
    pub fn selected_command(&self) -> Option<&str> {
        self.matches.get(self.selected).map(String::as_str)
    }

    /// Clamps the window height budget from popup placement.
    pub fn set_visible_rows(&mut self, rows: usize) {
        self.visible_rows = rows.clamp(1, HISTORY_SEARCH_MAX_VISIBLE_ROWS);
        self.clamp_scroll();
    }

    /// Scrolls the visible window by `delta_rows` without moving selection.
    pub fn scroll_by(&mut self, delta_rows: i32) {
        if self.matches.is_empty() {
            self.scroll_offset = 0;
            return;
        }
        let visible = self.visible_rows.clamp(1, self.matches.len());
        let max_offset = self.matches.len().saturating_sub(visible);
        let next = self.scroll_offset as isize + delta_rows as isize;
        self.scroll_offset = next.clamp(0, max_offset as isize) as usize;
    }

    fn keep_visible(&mut self) {
        let visible = self.visible_rows.clamp(1, HISTORY_SEARCH_MAX_VISIBLE_ROWS);
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible {
            self.scroll_offset = self.selected + 1 - visible;
        }
        self.clamp_scroll();
    }

    fn clamp_scroll(&mut self) {
        let visible = self.visible_rows.clamp(1, HISTORY_SEARCH_MAX_VISIBLE_ROWS);
        let max_offset = self.matches.len().saturating_sub(visible);
        self.scroll_offset = self.scroll_offset.min(max_offset);
    }
}

/// Renders the floating `Ctrl+R` history search panel positioned above the composer.
#[allow(clippy::too_many_arguments)]
pub fn render_history_search_popup<V: 'static>(
    state: &HistorySearchState,
    placement: PopupPlacement,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_accept: impl Fn(&mut V, usize, &mut Context<V>) + Copy + 'static,
    on_scroll: impl Fn(&mut V, i32, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let title = i18n.t(MessageId::HistorySearchTitle);
    let placeholder = i18n.t(MessageId::HistorySearchPlaceholder);
    let empty = i18n.t(MessageId::HistorySearchEmpty);
    let hint = i18n.t(MessageId::HistorySearchHintKeys);
    let query_text = if state.query.is_empty() {
        placeholder
    } else {
        format!("{}▏", state.query)
    };

    let mut panel = div()
        .id("history-search-popup")
        .absolute()
        .left(px(placement.x))
        .top(px(placement.y))
        .w(px(placement.width.clamp(220.0, 640.0)))
        .max_h(px(placement.height.max(80.0)))
        .flex()
        .flex_col()
        .rounded(px(8.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.accent.opacity(0.65))
        .shadow_xl()
        .overflow_hidden()
        .occlude()
        .text_size(px(12.0))
        .on_scroll(cx.listener(
            move |view: &mut V, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<V>| {
                let delta_y = match event.delta {
                    ScrollDelta::Lines(lines) => lines.y,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / HISTORY_SEARCH_ROW_HEIGHT,
                };
                if delta_y.abs() >= 0.01 {
                    let delta_rows = if delta_y.abs() >= 1.0 {
                        (-delta_y).round() as i32
                    } else if delta_y > 0.0 {
                        -1
                    } else {
                        1
                    };
                    on_scroll(view, delta_rows, cx);
                    cx.stop_propagation();
                }
            },
        ));

    panel = panel
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(10.0))
                .pt(px(7.0))
                .text_size(px(11.0))
                .text_color(theme.foreground_muted)
                .child(title)
                .child(div().text_color(theme.accent).child("Ctrl+R")),
        )
        .child(
            div()
                .mx(px(6.0))
                .mt(px(4.0))
                .mb(px(4.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(theme.background)
                .border_1()
                .border_color(theme.border)
                .text_color(if state.query.is_empty() {
                    theme.foreground_muted
                } else {
                    theme.foreground
                })
                .child(query_text),
        );

    if state.matches.is_empty() {
        panel = panel.child(
            div()
                .px(px(12.0))
                .py(px(10.0))
                .text_color(theme.foreground_muted)
                .child(empty),
        );
    } else {
        let total = state.matches.len();
        let visible = placement
            .visible_items
            .clamp(1, HISTORY_SEARCH_MAX_VISIBLE_ROWS)
            .min(total);
        let max_scroll = total.saturating_sub(visible);
        let start = state.scroll_offset.min(max_scroll);
        let end = (start + visible).min(total);
        let scroll_geometry =
            compute_scrollbar_geometry(visible, max_scroll, max_scroll.saturating_sub(start));
        let mut list = div()
            .flex()
            .flex_col()
            .p(px(4.0))
            .w_full()
            .overflow_hidden();
        if scroll_geometry.visible {
            list = list.pr(px(8.0));
        }
        for idx in start..end {
            let command = &state.matches[idx];
            let is_selected = idx == state.selected;
            let row_bg = if is_selected {
                theme.selection
            } else {
                theme.surface_elevated
            };
            list = list.child(
                div()
                    .id(("history-search-row", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(HISTORY_SEARCH_ROW_HEIGHT))
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .bg(row_bg)
                    .border_l_2()
                    .border_color(if is_selected { theme.accent } else { row_bg })
                    .text_color(theme.foreground)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.border))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        on_accept(view, idx, cx);
                    }))
                    .child(div().min_w(px(0.0)).truncate().child(command.clone())),
            );
        }
        panel = panel.child(list);
        if scroll_geometry.visible {
            panel = panel.child(
                div()
                    .absolute()
                    .right(px(3.0))
                    .top(px(58.0))
                    .bottom(px(28.0))
                    .w(px(6.0))
                    .child(render_scrollbar(
                        scroll_geometry,
                        (end.saturating_sub(start) as f32 * HISTORY_SEARCH_ROW_HEIGHT).max(1.0),
                        theme,
                    )),
            );
        }
    }

    panel
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(10.0))
                .py(px(5.0))
                .border_t_1()
                .border_color(theme.border)
                .text_size(px(10.5))
                .text_color(theme.foreground_muted)
                .child(hint),
        )
        .into_any_element()
}
