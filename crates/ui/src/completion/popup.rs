//! VSCode-style floating autocompletion popover state and GPUI rendering.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Render, ScrollDelta, ScrollEvent, ScrollHandle, Window, div, prelude::*,
    px,
};
use souris_completion::{CandidateKind, CompletionCandidate, CompletionResponse};
use souris_i18n::{I18n, MessageId};

use crate::blocks::header::truncate_header_text;
use crate::components::scrollbar::{
    compute_overflow_scrollbar_geometry, compute_scrollbar_geometry, render_scrollbar,
};
use crate::layout::responsive::PopupPlacement;
use crate::theme::Theme;

/// Maximum rows visible simultaneously inside the completion popup before scrolling.
pub const MAX_POPUP_VISIBLE_ROWS: usize = 8;
/// Fixed height of one completion suggestion row in logical pixels.
pub const POPUP_ITEM_HEIGHT: f32 = 28.0;
/// Vertical space reserved for list padding, footer hints, and borders.
pub const POPUP_CHROME_HEIGHT: f32 = 36.0;
/// Space below the list area needed for the footer and panel border.
const POPUP_LIST_FOOTER_HEIGHT: f32 = 28.0;
/// Estimated average UI glyph advance used only for hover-card scroll estimates.
const DETAIL_CHAR_ADVANCE: f32 = 6.2;
/// Estimated line height for hover description text.
const DETAIL_LINE_HEIGHT: f32 = 18.0;

/// Interactive selection & scroll state for the prompt completion popup.
#[derive(Debug, Clone)]
pub struct CompletionPopupState {
    pub open: bool,
    pub explicit_open: bool,
    pub user_navigated: bool,
    pub generation: u64,
    pub candidates: Vec<CompletionCandidate>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub visible_rows: usize,
    pub ghost_suffix: Option<String>,
}

impl Default for CompletionPopupState {
    fn default() -> Self {
        Self {
            open: false,
            explicit_open: false,
            user_navigated: false,
            generation: 0,
            candidates: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            visible_rows: MAX_POPUP_VISIBLE_ROWS,
            ghost_suffix: None,
        }
    }
}

impl CompletionPopupState {
    /// Returns `true` when the popup panel is visible on screen.
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Dismisses the popup and clears inline ghost text.
    pub fn dismiss(&mut self) {
        self.open = false;
        self.explicit_open = false;
        self.user_navigated = false;
        self.candidates.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.ghost_suffix = None;
    }

    /// Applies an incoming [`CompletionResponse`] if its generation is current.
    pub fn apply_response(&mut self, resp: CompletionResponse, auto_open: bool) {
        if resp.generation < self.generation {
            return;
        }
        self.generation = resp.generation;
        self.ghost_suffix = resp.ghost_suffix;
        self.candidates = resp.candidates;
        self.selected = 0;
        self.scroll_offset = 0;
        self.user_navigated = false;
        if self.candidates.is_empty() {
            self.open = self.explicit_open;
        } else {
            self.open = auto_open || self.explicit_open;
        }
    }

    /// Updates the actual visible row budget from the responsive popup placement.
    pub fn set_visible_rows(&mut self, visible_rows: usize) {
        self.visible_rows = visible_rows.clamp(1, MAX_POPUP_VISIBLE_ROWS);
        self.clamp_scroll_offset();
    }

    /// Clamps `scroll_offset` so the visible slice never runs past the candidates.
    pub fn clamp_scroll_offset(&mut self) {
        let visible = self.visible_rows.clamp(1, MAX_POPUP_VISIBLE_ROWS);
        let max_offset = self.candidates.len().saturating_sub(visible);
        self.scroll_offset = self.scroll_offset.min(max_offset);
        if self.selected >= self.candidates.len() && !self.candidates.is_empty() {
            self.selected = self.candidates.len() - 1;
        }
    }

    /// Scrolls by `delta_rows` (positive moves down) without changing selection.
    pub fn scroll_by(&mut self, delta_rows: i32, visible_rows: usize) {
        self.visible_rows = visible_rows.clamp(1, MAX_POPUP_VISIBLE_ROWS);
        if self.candidates.is_empty() {
            self.scroll_offset = 0;
            return;
        }
        let visible = self.visible_rows.min(self.candidates.len());
        let max_offset = self.candidates.len().saturating_sub(visible);
        let next = self.scroll_offset as isize + delta_rows as isize;
        self.scroll_offset = next.clamp(0, max_offset as isize) as usize;
    }

    /// Moves selection downward (wrapping around) and adjusts scroll window.
    pub fn select_next(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        self.user_navigated = true;
        self.selected = (self.selected + 1) % self.candidates.len();
        self.keep_selected_in_view();
    }

    /// Moves selection upward (wrapping around) and adjusts scroll window.
    pub fn select_prev(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        self.user_navigated = true;
        self.selected = if self.selected == 0 {
            self.candidates.len() - 1
        } else {
            self.selected - 1
        };
        self.keep_selected_in_view();
    }

    /// Returns the currently highlighted candidate, if any.
    pub fn selected_candidate(&self) -> Option<&CompletionCandidate> {
        self.candidates.get(self.selected)
    }

    fn keep_selected_in_view(&mut self) {
        let visible = self.visible_rows.clamp(1, MAX_POPUP_VISIBLE_ROWS);
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible {
            self.scroll_offset = self.selected + 1 - visible;
        }
        self.clamp_scroll_offset();
    }
}

/// Determines whether the completion popover should auto-open while typing
/// (without `Ctrl+Space`), avoiding noisy popups on single-character executables
/// or exact already-complete tokens.
pub fn should_auto_open(line: &str, candidates: &[CompletionCandidate]) -> bool {
    if candidates.is_empty() {
        return false;
    }
    let current_token = line.split_whitespace().last().unwrap_or("");
    if candidates.len() == 1 && candidates[0].insert_text == current_token {
        return false;
    }
    let has_high_signal = candidates.iter().any(|c| {
        matches!(
            c.kind,
            CandidateKind::History
                | CandidateKind::Branch
                | CandidateKind::Subcommand
                | CandidateKind::Flag
                | CandidateKind::Choice
                | CandidateKind::Path
        )
    });
    has_high_signal || current_token.chars().count() >= 2
}

/// Returns the localized short badge label for a completion [`CandidateKind`].
pub fn localized_kind_label(kind: CandidateKind, i18n: &I18n) -> String {
    match kind {
        CandidateKind::History => i18n.t(MessageId::CompletionKindHistory),
        CandidateKind::Branch => i18n.t(MessageId::CompletionKindBranch),
        CandidateKind::Subcommand | CandidateKind::Choice => i18n.t(MessageId::CompletionKindSpec),
        CandidateKind::Flag => i18n.t(MessageId::CompletionKindFlag),
        CandidateKind::Path => i18n.t(MessageId::CompletionKindPath),
        CandidateKind::Executable => i18n.t(MessageId::CompletionKindExecutable),
    }
}

/// Data shown in the hover tooltip for one completion candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionHoverDetails {
    pub title: String,
    pub kind: String,
    pub description: Option<String>,
    pub usage: Option<String>,
}

/// Builds localized hover metadata for a candidate: kind, optional description, and usage count.
pub fn hover_details(candidate: &CompletionCandidate, i18n: &I18n) -> CompletionHoverDetails {
    CompletionHoverDetails {
        title: candidate.label.clone(),
        kind: localized_kind_label(candidate.kind, i18n),
        description: candidate.description.clone(),
        usage: candidate.usage_count.map(|count| {
            i18n.t_args(
                MessageId::CompletionUsageCount,
                &[("count", count.to_string())],
            )
        }),
    }
}

struct CompletionDetailView {
    details: CompletionHoverDetails,
    theme: Theme,
    font_family: String,
    description_scroll: ScrollHandle,
}

/// Computes the responsive maximum width of the hover description card.
pub fn completion_detail_max_width(viewport_width: f32) -> f32 {
    let vw = viewport_width.max(120.0);
    let usable = (vw - 24.0).max(120.0);
    (vw * 0.4).clamp(240.0, 520.0).min(usable).max(120.0)
}

/// Computes the responsive maximum height of the hover description card.
pub fn completion_detail_max_height(viewport_height: f32) -> f32 {
    let vh = viewport_height.max(96.0);
    let usable = (vh - 24.0).max(96.0);
    (vh * 0.45).clamp(140.0, 320.0).min(usable).max(96.0)
}

/// Estimates wrapped description height for scrollbar/overflow decisions.
pub fn estimate_description_height(text: &str, width: f32) -> f32 {
    let usable = width.max(40.0);
    let chars_per_line = ((usable / DETAIL_CHAR_ADVANCE).floor() as usize).max(8);
    let mut lines = 0usize;
    for line in text
        .lines()
        .chain(std::iter::once("").take(usize::from(text.is_empty())))
    {
        let chars = line.chars().count();
        lines += chars.div_ceil(chars_per_line).max(1);
    }
    (lines.max(1) as f32) * DETAIL_LINE_HEIGHT
}

impl Render for CompletionDetailView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let max_width = completion_detail_max_width(f32::from(viewport.width));
        let max_height = completion_detail_max_height(f32::from(viewport.height));
        let description_max_height = (max_height - 62.0).max(36.0);

        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_w(px(max_width))
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .text_size(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .child(
                        div()
                            .min_w(px(0.0))
                            .truncate()
                            .font_family(self.font_family.clone())
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.theme.foreground)
                            .child(self.details.title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(self.theme.foreground_muted)
                            .child(self.details.kind.clone()),
                    ),
            );
        if let Some(description) = &self.details.description {
            let estimated_height = estimate_description_height(description, max_width - 24.0);
            let actual_max_offset = f32::from(self.description_scroll.max_offset().y);
            let scrollable =
                estimated_height > description_max_height + 0.5 || actual_max_offset > 0.5;
            let mut scroll_box = div()
                .id("completion-detail-scroll")
                .w_full()
                .max_h(px(description_max_height))
                .overflow_y_scroll()
                .track_scroll(&self.description_scroll)
                .child(
                    div()
                        .w_full()
                        .text_size(px(11.0))
                        .text_color(self.theme.foreground_muted)
                        .child(description.clone()),
                );
            if scrollable {
                scroll_box = scroll_box.pr(px(8.0));
            }
            let mut body = div().relative().w_full().child(scroll_box);
            if scrollable {
                let content_height =
                    estimated_height.max(description_max_height + actual_max_offset);
                let max_offset = (content_height - description_max_height).max(0.1);
                let offset = (-f32::from(self.description_scroll.offset().y)).max(0.0);
                let geometry =
                    compute_overflow_scrollbar_geometry(description_max_height, offset, max_offset);
                if geometry.visible {
                    body = body.child(
                        div()
                            .absolute()
                            .top(px(0.0))
                            .right(px(0.0))
                            .h(px(description_max_height))
                            .child(render_scrollbar(
                                geometry,
                                description_max_height,
                                &self.theme,
                            )),
                    );
                }
            }
            panel = panel.child(body);
        }
        if let Some(usage) = &self.details.usage {
            panel = panel.child(
                div()
                    .text_size(px(10.0))
                    .text_color(self.theme.success)
                    .child(usage.clone()),
            );
        }
        panel
    }
}

/// Renders the floating VSCode-style completion popover anchored above the prompt composer
/// without shifting or resizing the terminal layout.
#[allow(clippy::too_many_arguments)]
pub fn render_completion_popup<V: 'static>(
    state: &CompletionPopupState,
    font_family: &str,
    placement: PopupPlacement,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_accept: impl Fn(&mut V, usize, &mut Context<V>) + Copy + 'static,
    on_scroll: impl Fn(&mut V, i32, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let mut panel = div()
        .id("completion-popup")
        .absolute()
        .left(px(placement.x))
        .top(px(placement.y))
        .w(px(placement.width.clamp(180.0, 560.0)))
        .max_h(px(placement.height.max(40.0)))
        .flex()
        .flex_col()
        .rounded(px(8.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border)
        .shadow_xl()
        .overflow_hidden()
        .occlude()
        .text_size(px(12.0))
        .on_scroll(cx.listener(
            move |view: &mut V, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<V>| {
                let delta_y = match event.delta {
                    ScrollDelta::Lines(lines) => lines.y,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / POPUP_ITEM_HEIGHT,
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

    if state.candidates.is_empty() {
        let empty = i18n.t(MessageId::CompletionEmpty);
        panel = panel.child(
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_color(theme.foreground_muted)
                .child(empty),
        );
        return panel.into_any_element();
    }

    let total = state.candidates.len();
    let visible_rows = placement
        .visible_items
        .clamp(1, MAX_POPUP_VISIBLE_ROWS)
        .min(total);
    let max_scroll = total.saturating_sub(visible_rows);
    let start = state.scroll_offset.min(max_scroll);
    let end = (start + visible_rows).min(total);
    let list_height = (placement.height - POPUP_LIST_FOOTER_HEIGHT).max(POPUP_ITEM_HEIGHT + 8.0);
    let scroll_geometry =
        compute_scrollbar_geometry(visible_rows, max_scroll, max_scroll.saturating_sub(start));

    let mut list = div()
        .flex()
        .flex_col()
        .p(px(4.0))
        .w_full()
        .max_h(px(list_height))
        .overflow_hidden();
    if scroll_geometry.visible {
        list = list.pr(px(8.0));
    }
    for idx in start..end {
        let cand = &state.candidates[idx];
        let is_selected = idx == state.selected;
        let row_bg = if is_selected {
            theme.selection
        } else {
            theme.surface_elevated
        };
        let label = truncate_header_text(&cand.label, 42);
        let details = hover_details(cand, i18n);
        let tooltip_theme = theme.clone();
        let tooltip_font = font_family.to_owned();

        let item = div()
            .id(("completion-item", idx))
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(POPUP_ITEM_HEIGHT))
            .px(px(8.0))
            .rounded(px(5.0))
            .bg(row_bg)
            .border_l_2()
            .border_color(if is_selected { theme.accent } else { row_bg })
            .cursor_pointer()
            .hover(|s| s.bg(theme.border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                on_accept(view, idx, cx);
            }))
            .hoverable_tooltip(move |_window, cx| {
                let details = details.clone();
                let theme = tooltip_theme.clone();
                let font_family = tooltip_font.clone();
                cx.new(|_| CompletionDetailView {
                    details,
                    theme,
                    font_family,
                    description_scroll: ScrollHandle::new(),
                })
                .into()
            })
            .tooltip_show_delay(Duration::from_millis(180))
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .font_family(font_family.to_owned())
                    .font_weight(if is_selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(label),
            );

        list = list.child(item);
    }

    let mut list_area = div().relative().w_full().child(list);
    if scroll_geometry.visible {
        list_area = list_area.child(
            div()
                .absolute()
                .top(px(0.0))
                .right(px(0.0))
                .h(px(list_height))
                .child(render_scrollbar(scroll_geometry, list_height, theme)),
        );
    }
    panel = panel.child(list_area);

    // Bottom keybinding hint strip.
    let hint_keys = i18n.t(MessageId::CompletionHintKeys);
    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(4.0))
        .bg(theme.surface)
        .border_t_1()
        .border_color(theme.border)
        .text_size(px(10.5))
        .text_color(theme.foreground_muted)
        .child(div().whitespace_nowrap().child(hint_keys));
    panel = panel.child(footer);

    panel.into_any_element()
}
