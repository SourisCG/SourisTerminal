//! VSCode-style floating autocompletion popover state and GPUI rendering.

use std::time::Duration;

use gpui::{AnyElement, Context, Render, Window, div, prelude::*, px};
use souris_completion::{CandidateKind, CompletionCandidate, CompletionResponse};
use souris_i18n::{I18n, MessageId};

use crate::blocks::header::truncate_header_text;
use crate::layout::responsive::PopupPlacement;
use crate::theme::Theme;

/// Maximum rows visible simultaneously inside the completion popup before scrolling.
pub const MAX_POPUP_VISIBLE_ROWS: usize = 8;

/// Interactive selection & scroll state for the prompt completion popup.
#[derive(Debug, Default, Clone)]
pub struct CompletionPopupState {
    pub open: bool,
    pub explicit_open: bool,
    pub user_navigated: bool,
    pub generation: u64,
    pub candidates: Vec<CompletionCandidate>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub ghost_suffix: Option<String>,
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
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + MAX_POPUP_VISIBLE_ROWS {
            self.scroll_offset = self.selected + 1 - MAX_POPUP_VISIBLE_ROWS;
        }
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
}

impl Render for CompletionDetailView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_w(px(360.0))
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
                    .child(
                        div()
                            .font_family(self.font_family.clone())
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.theme.foreground)
                            .child(self.details.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(self.theme.foreground_muted)
                            .child(self.details.kind.clone()),
                    ),
            );
        if let Some(description) = &self.details.description {
            panel = panel.child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(description.clone()),
            );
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
) -> AnyElement {
    let mut panel = div()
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
        .text_size(px(12.0));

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

    let visible_rows = placement.visible_items.clamp(1, MAX_POPUP_VISIBLE_ROWS);
    let start = state.scroll_offset;
    let end = (start + visible_rows).min(state.candidates.len());

    let mut list = div().flex().flex_col().p(px(4.0)).gap(px(1.0));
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
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(row_bg)
            .border_l_2()
            .border_color(if is_selected { theme.accent } else { row_bg })
            .cursor_pointer()
            .hover(|s| s.bg(theme.border))
            .on_click(cx.listener(move |view, _ev, _win, cx| {
                on_accept(view, idx, cx);
            }))
            .tooltip(move |_window, cx| {
                let details = details.clone();
                let theme = tooltip_theme.clone();
                let font_family = tooltip_font.clone();
                cx.new(|_| CompletionDetailView {
                    details,
                    theme,
                    font_family,
                })
                .into()
            })
            .tooltip_show_delay(Duration::from_millis(180))
            .child(
                div()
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

    panel = panel.child(list);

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
