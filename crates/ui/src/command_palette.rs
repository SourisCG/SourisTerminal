//! Warp-style fuzzy command palette for local application actions.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use souris_i18n::{I18n, MessageId};

use crate::components::button::ghost_icon_button;
use crate::theme::Theme;

/// Maximum rows visible before palette scrolling.
pub const COMMAND_PALETTE_MAX_VISIBLE_ROWS: usize = 10;
/// Height of one command palette row.
pub const COMMAND_PALETTE_ROW_HEIGHT: f32 = 28.0;

/// Local application actions executable from the command palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteAction {
    NewTab,
    NewTabHome,
    SplitRight,
    SplitDown,
    ClosePane,
    OpenSettings,
    ToggleTheme,
    CycleLocale,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FindBlocks,
    HistorySearch,
    RerunLastBlock,
    ClearBlocks,
    ToggleHistoryAutosuggest,
    Workflow(usize),
    ReloadWorkflows,
}

/// Localized command palette row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntry {
    pub action: PaletteAction,
    pub label: String,
    pub shortcut: Option<String>,
}

/// Filtered action list respecting case-insensitive multi-term queries.
pub fn filter_palette(entries: &[PaletteEntry], query: &str) -> Vec<PaletteAction> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .filter(|term| !term.is_empty())
        .collect();
    entries
        .iter()
        .filter(|entry| {
            if terms.is_empty() {
                return true;
            }
            let lower = entry.label.to_lowercase();
            terms.iter().all(|term| lower.contains(term))
        })
        .map(|entry| entry.action)
        .collect()
}

/// Interactive command palette state.
#[derive(Debug, Clone, Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub entries: Vec<PaletteEntry>,
    pub filtered: Vec<PaletteAction>,
    pub selected: usize,
    pub scroll_offset: usize,
}

impl CommandPaletteState {
    /// Opens the palette with the supplied localized entries.
    pub fn open(&mut self, entries: Vec<PaletteEntry>) {
        self.filtered = entries.iter().map(|entry| entry.action).collect();
        self.entries = entries;
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// Closes and clears transient query state.
    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.filtered.clear();
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// Replaces the query and recomputes the filtered action list.
    pub fn update_query(&mut self, query: String, entries: &[PaletteEntry]) {
        self.query = query;
        self.entries = entries.to_vec();
        self.filtered = filter_palette(&self.entries, &self.query);
        self.selected = 0;
        self.scroll_offset = 0;
    }

    /// Refreshes localized labels while preserving the current query.
    pub fn set_entries(&mut self, entries: Vec<PaletteEntry>) {
        self.filtered = filter_palette(&entries, &self.query);
        self.entries = entries;
        self.selected = self.selected.min(self.filtered.len().saturating_sub(1));
        self.keep_visible();
    }

    /// Moves selection downward (wrapping around).
    pub fn select_next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.filtered.len();
        self.keep_visible();
    }

    /// Moves selection upward (wrapping around).
    pub fn select_prev(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.filtered.len() - 1
        } else {
            self.selected - 1
        };
        self.keep_visible();
    }

    /// Returns the currently selected action.
    pub fn selected_action(&self) -> Option<PaletteAction> {
        self.filtered.get(self.selected).copied()
    }

    /// Returns the action at filtered index `idx`.
    pub fn action_at(&self, idx: usize) -> Option<PaletteAction> {
        self.filtered.get(idx).copied()
    }

    fn keep_visible(&mut self) {
        let visible = COMMAND_PALETTE_MAX_VISIBLE_ROWS;
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible {
            self.scroll_offset = self.selected + 1 - visible;
        }
        let max_offset = self.filtered.len().saturating_sub(visible);
        self.scroll_offset = self.scroll_offset.min(max_offset);
    }
}

/// Renders the centered Warp-style command palette overlay.
#[allow(clippy::too_many_arguments)]
pub fn render_command_palette<V: 'static>(
    state: &CommandPaletteState,
    x: f32,
    y: f32,
    width: f32,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_accept: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + Copy + 'static,
    on_close: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_prev: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_next: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let title = i18n.t(MessageId::PaletteTitle);
    let placeholder = i18n.t(MessageId::PalettePlaceholder);
    let empty = i18n.t(MessageId::PaletteEmpty);
    let hint = i18n.t(MessageId::PaletteHintKeys);
    let close_label = i18n.t(MessageId::ActionClose);
    let prev_label = i18n.t(MessageId::ActionPreviousMatch);
    let next_label = i18n.t(MessageId::ActionNextMatch);
    let query_text = if state.query.is_empty() {
        placeholder
    } else {
        format!("{}▏", state.query)
    };

    let mut panel = div()
        .id("command-palette")
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(10.0))
        .rounded(px(12.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.accent.opacity(0.45))
        .shadow_xl()
        .overflow_hidden()
        .occlude()
        .text_size(px(12.0))
        .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .child(
            div()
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
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(11.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(title),
                )
                .child(ghost_icon_button(
                    ("command-palette-prev", 0u64),
                    "↑",
                    prev_label,
                    false,
                    theme,
                    cx,
                    move |view, _ev, _win, cx| on_prev(view, cx),
                ))
                .child(ghost_icon_button(
                    ("command-palette-next", 0u64),
                    "↓",
                    next_label,
                    false,
                    theme,
                    cx,
                    move |view, _ev, _win, cx| on_next(view, cx),
                ))
                .child(ghost_icon_button(
                    ("command-palette-close", 0u64),
                    "×",
                    close_label,
                    false,
                    theme,
                    cx,
                    move |view, _ev, _win, cx| on_close(view, cx),
                )),
        )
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
        );

    if state.filtered.is_empty() {
        panel = panel.child(
            div()
                .px(px(4.0))
                .py(px(10.0))
                .text_color(theme.foreground_muted)
                .child(empty),
        );
    } else {
        let total = state.filtered.len();
        let visible = total.min(COMMAND_PALETTE_MAX_VISIBLE_ROWS);
        let max_scroll = total.saturating_sub(visible);
        let start = state.scroll_offset.min(max_scroll);
        let end = (start + visible).min(total);
        let mut list = div()
            .flex()
            .flex_col()
            .p(px(4.0))
            .gap(px(1.0))
            .rounded(px(8.0))
            .bg(theme.surface)
            .w_full();
        for idx in start..end {
            let action = state.filtered[idx];
            let entry = state.entries.iter().find(|entry| entry.action == action);
            let label = entry
                .map(|entry| entry.label.clone())
                .unwrap_or_else(|| format!("{action:?}"));
            let shortcut = entry.and_then(|entry| entry.shortcut.clone());
            let selected = idx == state.selected;
            let row_bg = if selected {
                theme.selection
            } else {
                theme.surface
            };
            let mut row = div()
                .id(("command-palette-row", idx))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .w_full()
                .h(px(COMMAND_PALETTE_ROW_HEIGHT))
                .px(px(9.0))
                .rounded(px(6.0))
                .bg(row_bg)
                .border_l_2()
                .border_color(if selected { theme.accent } else { row_bg })
                .text_color(theme.foreground)
                .cursor_pointer()
                .hover(|style| style.bg(theme.border))
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    on_accept(view, idx, window, cx);
                }))
                .child(div().min_w(px(0.0)).truncate().child(label));
            if let Some(shortcut) = shortcut.filter(|shortcut| !shortcut.is_empty()) {
                row = row.child(
                    div()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .text_size(px(10.0))
                        .text_color(theme.foreground_muted)
                        .child(shortcut),
                );
            }
            list = list.child(row);
        }
        panel = panel.child(list);
    }

    panel
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .w_full()
                .pt(px(2.0))
                .border_t_1()
                .border_color(theme.border.opacity(0.5))
                .text_size(px(10.5))
                .text_color(theme.foreground_muted)
                .child(div().flex_1().min_w(px(0.0)).child(hint))
                .child(
                    div()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .text_size(px(10.0))
                        .text_color(theme.accent)
                        .child("Ctrl+Shift+P"),
                ),
        )
        .into_any_element()
}
