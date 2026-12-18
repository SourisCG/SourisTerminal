//! Warp-style Git branch switcher popup state, pure filtering/placement helpers,
//! and GPUI rendering for the prompt dock.

use gpui::{
    AnyElement, Context, Pixels, ScrollDelta, ScrollEvent, Window, anchored, deferred, div, point,
    prelude::*, px,
};
use souris_completion::ranking::fuzzy_score;
use souris_i18n::{I18n, MessageId};
use souris_shell_integration::ShellKind;
use souris_terminal_core::blocks::{GitBranch, GitCommandError, GitShellKind, git_switch_command};

use crate::components::scrollbar::{compute_overflow_scrollbar_geometry, render_scrollbar};
use crate::components::tooltip::TooltipBubble;
use crate::theme::Theme;

/// Preferred width of the branch switcher popup (logical px).
pub const BRANCH_POPUP_WIDTH: f32 = 360.0;
/// Height of one branch row in the popup.
pub const BRANCH_POPUP_ROW_HEIGHT: f32 = 28.0;
/// Maximum number of branch rows visible before internal scrolling.
pub const BRANCH_POPUP_MAX_VISIBLE_ROWS: usize = 10;
/// Fixed vertical chrome (panel padding, title/search header, footer hint).
pub const BRANCH_POPUP_CHROME_HEIGHT: f32 = 76.0;

/// Global window-space bounds of the dock branch pill used to anchor the popup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BranchPopupAnchor {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Computed popup placement in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BranchPopupPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub visible_rows: usize,
}

/// State for the dock branch switcher popup.
#[derive(Debug, Clone)]
pub struct BranchPopupState {
    pub open: bool,
    pub generation: u64,
    pub query: String,
    pub branches: Vec<GitBranch>,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub visible_rows: usize,
    pub loading: bool,
    pub repo_found: bool,
    pub load_failed: bool,
}

impl Default for BranchPopupState {
    fn default() -> Self {
        Self {
            open: false,
            generation: 0,
            query: String::new(),
            branches: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            visible_rows: BRANCH_POPUP_MAX_VISIBLE_ROWS,
            loading: false,
            repo_found: true,
            load_failed: false,
        }
    }
}

impl BranchPopupState {
    /// Opens the popup with a fresh load generation and cleared filter.
    pub fn open(&mut self) -> u64 {
        self.open = true;
        self.generation = self.generation.wrapping_add(1);
        self.query.clear();
        self.branches.clear();
        self.filtered.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.visible_rows = BRANCH_POPUP_MAX_VISIBLE_ROWS;
        self.loading = true;
        self.repo_found = true;
        self.load_failed = false;
        self.generation
    }

    /// Dismisses and resets the popup.
    pub fn dismiss(&mut self) {
        self.open = false;
        self.query.clear();
        self.filtered.clear();
        self.branches.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.loading = false;
        self.repo_found = true;
        self.load_failed = false;
    }

    /// Applies a background branch listing if it matches the current generation.
    pub fn apply_result(
        &mut self,
        generation: u64,
        repo_found: bool,
        load_failed: bool,
        mut branches: Vec<GitBranch>,
    ) -> bool {
        if !self.open || generation != self.generation {
            return false;
        }
        sort_branches_for_display(&mut branches);
        self.loading = false;
        self.repo_found = repo_found;
        self.load_failed = load_failed;
        self.branches = branches;
        self.rebuild_filter();
        true
    }

    /// Sets the filter query and rebuilds the filtered index list.
    pub fn set_query(&mut self, query: String) {
        self.query = query;
        self.rebuild_filter();
    }

    /// Appends a filter character, bounded to a sane length.
    pub fn push_filter_char(&mut self, ch: char) {
        if !ch.is_control() && self.query.chars().count() < 64 {
            self.query.push(ch);
            self.rebuild_filter();
        }
    }

    /// Removes the last filter character.
    pub fn pop_filter_char(&mut self) {
        if self.query.pop().is_some() {
            self.rebuild_filter();
        }
    }

    fn rebuild_filter(&mut self) {
        self.filtered = filter_branch_indices(&self.query, &self.branches);
        self.selected = 0;
        self.scroll_offset = 0;
        self.keep_selected_in_view();
    }

    /// Moves the selection down by one (wrapping).
    pub fn select_next(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.filtered.len();
        self.keep_selected_in_view();
    }

    /// Moves the selection up by one (wrapping).
    pub fn select_prev(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.filtered.len() - 1
        } else {
            self.selected - 1
        };
        self.keep_selected_in_view();
    }

    /// Clamps the current selection and scroll window to the filtered list.
    pub fn set_visible_rows(&mut self, rows: usize) {
        self.visible_rows = rows.clamp(1, BRANCH_POPUP_MAX_VISIBLE_ROWS);
        if self.filtered.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
            return;
        }
        self.selected = self.selected.min(self.filtered.len() - 1);
        self.keep_selected_in_view();
    }

    /// Scrolls the list by `delta_rows` (positive moves toward the end).
    pub fn scroll_by(&mut self, delta_rows: i32) {
        if self.filtered.is_empty() {
            self.scroll_offset = 0;
            return;
        }
        let visible = self.visible_rows.clamp(1, self.filtered.len());
        let max_offset = self.filtered.len().saturating_sub(visible);
        let next = self.scroll_offset as isize + delta_rows as isize;
        self.scroll_offset = next.clamp(0, max_offset as isize) as usize;
        if self.selected < self.scroll_offset {
            self.selected = self.scroll_offset;
        } else if self.selected >= self.scroll_offset + visible {
            self.selected = self.scroll_offset + visible - 1;
        }
    }

    fn keep_selected_in_view(&mut self) {
        if self.filtered.is_empty() {
            self.scroll_offset = 0;
            return;
        }
        let visible = self.visible_rows.clamp(1, self.filtered.len());
        let max_offset = self.filtered.len().saturating_sub(visible);
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible {
            self.scroll_offset = self.selected + 1 - visible;
        }
        self.scroll_offset = self.scroll_offset.min(max_offset);
    }

    /// Returns the branch currently highlighted, if any.
    pub fn selected_branch(&self) -> Option<&GitBranch> {
        self.filtered
            .get(self.selected)
            .and_then(|index| self.branches.get(*index))
    }

    /// Returns the branch at a filtered row index.
    pub fn branch_at_filtered(&self, filtered_index: usize) -> Option<&GitBranch> {
        self.filtered
            .get(filtered_index)
            .and_then(|index| self.branches.get(*index))
    }
}

/// Sorts branches current-first, then locals alphabetically, then remotes.
pub fn sort_branches_for_display(branches: &mut [GitBranch]) {
    branches.sort_by(|a, b| {
        a.is_remote()
            .cmp(&b.is_remote())
            .then_with(|| b.is_current.cmp(&a.is_current))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// Filters branches by fuzzy query; local matches precede remote matches and
/// current branches receive a small boost within their group.
pub fn filter_branch_indices(query: &str, branches: &[GitBranch]) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..branches.len()).collect();
    }
    let mut local_matches: Vec<(usize, u32)> = Vec::new();
    let mut remote_matches: Vec<(usize, u32)> = Vec::new();
    for (index, branch) in branches.iter().enumerate() {
        let score = fuzzy_score(query, &branch.name).or_else(|| {
            branch
                .is_remote()
                .then(|| fuzzy_score(query, &branch.local_name))
                .flatten()
        });
        let Some(score) = score else {
            continue;
        };
        let boost = if branch.is_current { 10_000 } else { 0 };
        let entry = (index, score.saturating_add(boost));
        if branch.is_remote() {
            remote_matches.push(entry);
        } else {
            local_matches.push(entry);
        }
    }
    let sort_matches = |matches: &mut Vec<(usize, u32)>| {
        matches.sort_by(|(left_idx, left_score), (right_idx, right_score)| {
            right_score
                .cmp(left_score)
                .then_with(|| branches[*left_idx].name.cmp(&branches[*right_idx].name))
        });
    };
    sort_matches(&mut local_matches);
    sort_matches(&mut remote_matches);
    local_matches
        .into_iter()
        .chain(remote_matches)
        .map(|(index, _)| index)
        .collect()
}

/// Maps the pane shell to the safe quoting family used for branch commands.
pub fn git_shell_kind_for_pane(flavor: Option<&str>, fallback: ShellKind) -> GitShellKind {
    if let Some(flavor) = flavor {
        let lower = flavor.to_ascii_lowercase();
        if lower.contains("cmd") {
            return GitShellKind::Cmd;
        }
        if lower.contains("pwsh") || lower.contains("powershell") {
            return GitShellKind::PowerShell;
        }
        return GitShellKind::Posix;
    }
    match fallback {
        ShellKind::Cmd => GitShellKind::Cmd,
        ShellKind::Pwsh | ShellKind::WindowsPowerShell => GitShellKind::PowerShell,
        _ => GitShellKind::Posix,
    }
}

/// Builds the safe switch command for `branch`, using loaded local branch names.
pub fn branch_switch_command(
    branch: &GitBranch,
    branches: &[GitBranch],
    shell: GitShellKind,
) -> Result<String, GitCommandError> {
    let local_names: Vec<String> = branches
        .iter()
        .filter(|candidate| !candidate.is_remote())
        .map(|candidate| candidate.name.clone())
        .collect();
    git_switch_command(branch, &local_names, shell)
}

/// Computes popup geometry above the branch pill (falling back below when the
/// pill is near the top edge), clamped to the viewport.
pub fn compute_branch_popup_placement(
    anchor: BranchPopupAnchor,
    viewport_width: f32,
    viewport_height: f32,
    row_count: usize,
) -> BranchPopupPlacement {
    let margin = 6.0_f32;
    let vw = viewport_width.max(200.0);
    let vh = viewport_height.max(160.0);
    let width = BRANCH_POPUP_WIDTH.min((vw - margin * 2.0).max(160.0));
    let x = (anchor.x + anchor.width * 0.5 - width * 0.5)
        .clamp(margin, (vw - width - margin).max(margin));
    let max_height = (vh * 0.5)
        .clamp(160.0, 380.0)
        .min((vh - margin * 2.0).max(120.0));
    let max_rows = ((max_height - BRANCH_POPUP_CHROME_HEIGHT) / BRANCH_POPUP_ROW_HEIGHT)
        .floor()
        .max(1.0) as usize;
    let visible_rows = row_count.clamp(1, max_rows.min(BRANCH_POPUP_MAX_VISIBLE_ROWS));
    let height = (BRANCH_POPUP_CHROME_HEIGHT + visible_rows as f32 * BRANCH_POPUP_ROW_HEIGHT)
        .min(max_height);
    let above = anchor.y - height - margin;
    let y = if above >= margin {
        above
    } else {
        (anchor.y + anchor.height + margin)
            .min(vh - height - margin)
            .max(margin)
    };
    BranchPopupPlacement {
        x,
        y,
        width,
        height,
        visible_rows,
    }
}

#[allow(clippy::too_many_arguments)]
fn compact_popup_icon_button<V: 'static>(
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
    tooltip: String,
    theme: &Theme,
    cx: &mut Context<V>,
    on_click: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let tooltip_theme = theme.clone();
    div()
        .id(id)
        .flex_none()
        .w(px(18.0))
        .h(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .text_size(px(11.0))
        .text_color(theme.foreground_muted)
        .cursor_pointer()
        .hover(|style| style.bg(theme.border).text_color(theme.foreground))
        .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .on_click(cx.listener(move |view, _ev, _win, cx| {
            cx.stop_propagation();
            on_click(view, cx);
        }))
        .hoverable_tooltip(move |_window, cx| {
            cx.new(|_| TooltipBubble::new(&tooltip_theme, tooltip.clone(), None::<String>))
                .into()
        })
        .tooltip_show_delay(std::time::Duration::from_millis(180))
        .child(glyph)
        .into_any_element()
}

/// Renders the branch switcher popup anchored in window coordinates.
#[allow(clippy::too_many_arguments)]
pub fn render_branch_popup<V: 'static>(
    state: &BranchPopupState,
    placement: BranchPopupPlacement,
    theme: &Theme,
    i18n: &I18n,
    cx: &mut Context<V>,
    on_select: impl Fn(&mut V, usize, &mut Context<V>) + Copy + 'static,
    on_scroll: impl Fn(&mut V, i32, &mut Context<V>) + Copy + 'static,
    on_dismiss: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_prev: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
    on_next: impl Fn(&mut V, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let mut panel = div()
        .id("git-branch-popup")
        .w(px(placement.width))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p(px(4.0))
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
        .on_mouse_down(gpui::MouseButton::Right, |_ev, _win, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(move |view, _ev, _win, cx| {
            on_dismiss(view, cx);
        }))
        .on_scroll(cx.listener(
            move |view, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<V>| {
                let delta_y = match event.delta {
                    ScrollDelta::Lines(lines) => lines.y,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / BRANCH_POPUP_ROW_HEIGHT,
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

    let title = i18n.t(MessageId::GitBranchSwitchTitle);
    let placeholder = i18n.t(MessageId::GitBranchSearchPlaceholder);
    let query_text = if state.query.is_empty() {
        placeholder
    } else {
        format!("{}▏", state.query)
    };
    let close_label = i18n.t(MessageId::ActionClose);
    let prev_label = i18n.t(MessageId::ActionPreviousMatch);
    let next_label = i18n.t(MessageId::ActionNextMatch);
    let header = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .h(px(42.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(2.0))
                .h(px(16.0))
                .px(px(4.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(div().flex_1().min_w(px(0.0)).truncate().child(title))
                .child(compact_popup_icon_button(
                    "git-branch-prev",
                    "↑",
                    prev_label,
                    theme,
                    cx,
                    on_prev,
                ))
                .child(compact_popup_icon_button(
                    "git-branch-next",
                    "↓",
                    next_label,
                    theme,
                    cx,
                    on_next,
                ))
                .child(compact_popup_icon_button(
                    "git-branch-close",
                    "×",
                    close_label,
                    theme,
                    cx,
                    on_dismiss,
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .bg(theme.background)
                .border_1()
                .border_color(if state.query.is_empty() {
                    theme.border
                } else {
                    theme.accent.opacity(0.55)
                })
                .text_size(px(12.0))
                .text_color(if state.query.is_empty() {
                    theme.foreground_muted
                } else {
                    theme.foreground
                })
                .child(div().min_w(px(0.0)).truncate().child(query_text)),
        );
    panel = panel.child(header);

    if state.loading && state.branches.is_empty() {
        let loading = i18n.t(MessageId::GitBranchLoading);
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .h(px(BRANCH_POPUP_ROW_HEIGHT))
                .px(px(8.0))
                .text_color(theme.foreground_muted)
                .child(loading),
        );
    } else if state.load_failed {
        let failed = i18n.t(MessageId::GitBranchError);
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .h(px(BRANCH_POPUP_ROW_HEIGHT))
                .px(px(8.0))
                .text_color(theme.error)
                .child(failed),
        );
    } else if !state.repo_found {
        let none = i18n.t(MessageId::GitBranchNone);
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .h(px(BRANCH_POPUP_ROW_HEIGHT))
                .px(px(8.0))
                .text_color(theme.foreground_muted)
                .child(none),
        );
    } else if state.filtered.is_empty() {
        let empty = i18n.t(MessageId::GitBranchEmpty);
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .h(px(BRANCH_POPUP_ROW_HEIGHT))
                .px(px(8.0))
                .text_color(theme.foreground_muted)
                .child(empty),
        );
    } else {
        let total = state.filtered.len();
        let visible_rows = placement.visible_rows.clamp(1, total);
        let max_scroll = total.saturating_sub(visible_rows);
        let start = state.scroll_offset.min(max_scroll);
        let end = (start + visible_rows).min(total);
        let list_height = visible_rows as f32 * BRANCH_POPUP_ROW_HEIGHT;
        let geometry = compute_overflow_scrollbar_geometry(
            list_height,
            start as f32 * BRANCH_POPUP_ROW_HEIGHT,
            max_scroll as f32 * BRANCH_POPUP_ROW_HEIGHT,
        );
        let mut rows = div().flex().flex_col().w_full().h(px(list_height));
        for filtered_idx in start..end {
            let Some(branch) = state.branch_at_filtered(filtered_idx) else {
                continue;
            };
            let branch_index = state.filtered[filtered_idx];
            let is_selected = filtered_idx == state.selected;
            let row_bg = if is_selected {
                theme.selection
            } else {
                theme.surface_elevated
            };
            let name_color = if branch.is_current {
                theme.accent
            } else {
                theme.foreground
            };
            let mut name_row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0))
                .flex_1()
                .child(
                    div()
                        .w(px(14.0))
                        .flex_none()
                        .text_color(if branch.is_current {
                            theme.accent
                        } else {
                            theme.foreground_muted
                        })
                        .child(if branch.is_current { "✓" } else { "⎇" }),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(name_color)
                        .child(branch.name.clone()),
                );
            if let Some(remote) = &branch.remote {
                let remote_label = i18n.t(MessageId::GitBranchRemote);
                name_row = name_row.child(
                    div()
                        .flex_none()
                        .px(px(4.0))
                        .rounded(px(3.0))
                        .bg(theme.surface)
                        .text_size(px(10.0))
                        .text_color(theme.foreground_muted)
                        .child(format!("{remote_label} · {remote}")),
                );
            }
            if branch.is_current {
                let current_label = i18n.t(MessageId::GitBranchCurrent);
                name_row = name_row.child(
                    div()
                        .flex_none()
                        .px(px(4.0))
                        .rounded(px(3.0))
                        .bg(theme.surface)
                        .text_size(px(10.0))
                        .text_color(theme.accent)
                        .child(current_label),
                );
            }
            let item = div()
                .id(("git-branch-row", branch_index))
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .h(px(BRANCH_POPUP_ROW_HEIGHT))
                .px(px(8.0))
                .rounded(px(6.0))
                .bg(row_bg)
                .border_l_2()
                .border_color(if is_selected { theme.accent } else { row_bg })
                .cursor_pointer()
                .hover(|style| style.bg(theme.selection))
                .on_mouse_down(gpui::MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |view, _ev, _win, cx| {
                    cx.stop_propagation();
                    on_select(view, branch_index, cx);
                }))
                .child(name_row);
            rows = rows.child(item);
        }
        let mut list_box = div().relative().w_full().child(rows);
        if geometry.visible {
            list_box = list_box.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .h(px(list_height))
                    .child(render_scrollbar(geometry, list_height, theme)),
            );
        }
        panel = panel.child(list_box);
    }

    let hint = i18n.t(MessageId::GitBranchHintKeys);
    panel = panel.child(
        div()
            .flex()
            .items_center()
            .h(px(22.0))
            .px(px(4.0))
            .border_t_1()
            .border_color(theme.border.opacity(0.5))
            .text_size(px(10.0))
            .text_color(theme.foreground_muted)
            .child(hint),
    );

    deferred(
        anchored()
            .position(point(px(placement.x), px(placement.y)))
            .snap_to_window_with_margin(px(6.0))
            .child(panel),
    )
    .into_any_element()
}

/// Computes the popup anchor from GPUI window bounds.
pub fn anchor_from_bounds(bounds: gpui::Bounds<Pixels>) -> BranchPopupAnchor {
    BranchPopupAnchor {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    }
}
