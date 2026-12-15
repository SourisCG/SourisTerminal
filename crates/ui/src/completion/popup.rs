//! VSCode-style autocompletion popup state and GPUI view rendering.

use gpui::{AnyElement, Context, div, prelude::*, px};
use souris_completion::{CandidateKind, CompletionCandidate, CompletionResponse};
use souris_i18n::{I18n, MessageId};

use crate::blocks::header::truncate_header_text;
use crate::theme::Theme;

/// Maximum rows visible simultaneously inside the completion popup before scrolling.
pub const MAX_POPUP_VISIBLE_ROWS: usize = 8;

/// Interactive selection & scroll state for the prompt completion popup.
#[derive(Debug, Default, Clone)]
pub struct CompletionPopupState {
    pub open: bool,
    pub explicit_open: bool,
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
        if self.candidates.is_empty() {
            self.open = self.explicit_open;
        } else if auto_open || self.explicit_open {
            self.open = true;
        }
    }

    /// Moves selection downward (wrapping around) and adjusts scroll window.
    pub fn select_next(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.candidates.len();
        self.keep_selected_in_view();
    }

    /// Moves selection upward (wrapping around) and adjusts scroll window.
    pub fn select_prev(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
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

/// Renders the VSCode-style completion popup above the prompt composer.
pub fn render_completion_popup<V: 'static>(
    state: &CompletionPopupState,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_accept: impl Fn(&mut V, usize, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let mut panel = div()
        .flex()
        .flex_col()
        .mx(px(10.0))
        .mb(px(4.0))
        .p(px(4.0))
        .rounded(px(6.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border)
        .text_size(px(12.0));

    if state.candidates.is_empty() {
        let empty = i18n.t(MessageId::CompletionEmpty);
        panel = panel.child(
            div()
                .px(px(8.0))
                .py(px(6.0))
                .text_color(theme.foreground_muted)
                .child(empty),
        );
        return panel.into_any_element();
    }

    let start = state.scroll_offset;
    let end = (start + MAX_POPUP_VISIBLE_ROWS).min(state.candidates.len());

    for idx in start..end {
        let cand = &state.candidates[idx];
        let is_selected = idx == state.selected;
        let row_bg = if is_selected {
            theme.selection
        } else {
            theme.surface_elevated
        };
        let kind_label = localized_kind_label(cand.kind, i18n);
        let label = truncate_header_text(&cand.label, 48);

        let mut left = div().flex().flex_row().items_center().gap(px(8.0));
        left = left
            .child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(theme.surface)
                    .text_size(px(10.0))
                    .text_color(theme.accent)
                    .child(kind_label),
            )
            .child(
                div()
                    .font_weight(if is_selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(label),
            );

        let mut right = div().flex().flex_row().items_center().gap(px(8.0));
        if let Some(desc) = &cand.description {
            right = right.child(
                div()
                    .text_color(theme.foreground_muted)
                    .child(truncate_header_text(desc, 48)),
            );
        }
        if let Some(count) = cand.usage_count {
            let count_text = i18n.t_args(
                MessageId::CompletionUsageCount,
                &[("count", count.to_string())],
            );
            right = right.child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(theme.surface)
                    .text_size(px(10.0))
                    .text_color(theme.success)
                    .child(count_text),
            );
        }

        panel = panel.child(
            div()
                .id(("completion-item", idx))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(4.0))
                .bg(row_bg)
                .cursor_pointer()
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    on_accept(view, idx, cx);
                }))
                .child(left)
                .child(right),
        );
    }

    panel.into_any_element()
}
