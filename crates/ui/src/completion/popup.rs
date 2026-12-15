//! VSCode-style floating autocompletion popover state and GPUI rendering.

use gpui::{AnyElement, Context, Hsla, div, prelude::*, px};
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

fn kind_icon_and_color(kind: CandidateKind, theme: &Theme) -> (&'static str, Hsla) {
    match kind {
        CandidateKind::History => ("H", theme.warning),
        CandidateKind::Subcommand | CandidateKind::Choice => ("C", theme.accent),
        CandidateKind::Flag => ("F", theme.ansi[5]),
        CandidateKind::Path => ("P", theme.ansi[6]),
        CandidateKind::Executable => ("X", theme.success),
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
        let (glyph, badge_color) = kind_icon_and_color(cand.kind, theme);
        let label = truncate_header_text(&cand.label, 42);

        let mut left = div().flex().flex_row().items_center().gap(px(8.0));
        left = left
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .bg(theme.surface)
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(badge_color)
                    .child(glyph),
            )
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

        let mut right = div().flex().flex_row().items_center().gap(px(6.0));
        if let Some(desc) = &cand.description {
            right = right.child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.foreground_muted)
                    .child(truncate_header_text(desc, 34)),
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

        let mut item = div()
            .id(("completion-item", idx))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .px(px(7.0))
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
            .child(left)
            .child(right);

        if is_selected {
            item = item.text_color(theme.foreground);
        }
        list = list.child(item);
    }

    panel = panel.child(list);

    // Bottom detail & keybinding hint strip (VSCode IntelliSense style).
    let hint_keys = i18n.t(MessageId::CompletionHintKeys);
    let selected_info = state.selected_candidate().map(|c| {
        let kind = localized_kind_label(c.kind, i18n);
        if let Some(desc) = &c.description {
            format!("{kind} · {}", truncate_header_text(desc, 48))
        } else {
            kind
        }
    });

    let mut footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(4.0))
        .bg(theme.surface)
        .border_t_1()
        .border_color(theme.border)
        .text_size(px(10.5))
        .text_color(theme.foreground_muted);

    if let Some(info) = selected_info {
        footer = footer.child(div().truncate().child(info));
    }
    footer = footer.child(div().whitespace_nowrap().child(hint_keys));
    panel = panel.child(footer);

    panel.into_any_element()
}
