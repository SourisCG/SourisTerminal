//! GPUI user interface crate for SourisTerminal.
//!
//! All `gpui` usage is isolated inside this crate. Every visible text element
//! resolves through `souris-i18n` — no user-facing strings are hardcoded.

#![forbid(unsafe_code)]

pub mod blocks;
pub mod completion;
pub mod components;
pub mod editor;
pub mod keybindings;
pub mod layout;
pub mod panes;
pub mod terminal;
pub mod theme;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Decorations, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    MouseButton, Render, ResizeEdge, Window, WindowControlArea, div, prelude::*, px, relative,
};
use souris_command_history::HistoryStore;
use souris_completion::CompletionEngine;
use souris_i18n::{I18n, Locale, MessageId};
use souris_shell_integration::{IntegrationInstall, LaunchOptions};
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySessionConfig, PtySessionState};

use crate::blocks::header::truncate_header_text;
use crate::components::button::{ghost_icon_button, toolbar_button};
use crate::keybindings::{AppAction, KeyStrokeSpec, Keymap};
use crate::layout::responsive::{ViewportBreakpoint, classify_breakpoint, compute_tab_bar_layout};
use crate::panes::splits::{MIN_PANE_HEIGHT, MIN_PANE_WIDTH, PaneId, SplitAxis, SplitNode};
use crate::panes::tabs::TabManager;
use crate::terminal::metrics::ZOOM_STEP;
use crate::terminal::text_cache::resolve_ui_font;
use crate::terminal::view::TerminalView;
use crate::theme::{Theme, ThemePreset};

/// Initial launch options passed from `souris-terminal` (`app`) into [`SourisRootView`].
#[derive(Debug, Clone)]
pub struct RootViewOptions {
    pub theme_preset: ThemePreset,
    pub font_family: String,
    pub font_size: f32,
    pub shell_program: String,
    pub session_config: PtySessionConfig,
    pub history: Arc<HistoryStore>,
    pub completion: Arc<CompletionEngine>,
    pub keymap: Keymap,
}

/// Root GPUI view for a SourisTerminal window hosting adaptive tabs, recursive
/// splits, live zoom/DPI propagation, and a localized Settings drawer with hot
/// locale switching.
pub struct SourisRootView {
    i18n: I18n,
    theme: Theme,
    options: RootViewOptions,
    tabs: TabManager,
    panes: HashMap<PaneId, Entity<TerminalView>>,
    settings_open: bool,
    spec_warnings_dismissed: bool,
    resolved_ui_font: Option<String>,
    zoom: f32,
    keymap: Keymap,
}

impl std::fmt::Debug for SourisRootView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourisRootView")
            .field("locale", &self.i18n.locale())
            .field("theme", &self.theme.preset)
            .field("tabs", &self.tabs.tabs().len())
            .field("panes", &self.panes.len())
            .finish_non_exhaustive()
    }
}

impl SourisRootView {
    /// Creates a new root window view with one initial tab and terminal pane,
    /// immediately focusing the active terminal pane so keyboard input works at launch.
    pub fn new(
        i18n: I18n,
        options: RootViewOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme =
            Theme::load_preset(options.theme_preset).expect("bundled theme JSON must be valid");
        let (tabs, _tab_id, initial_pane) = TabManager::new();
        let pane_entity = Self::spawn_pane(&options, &theme, &i18n, cx);
        let initial_focus = pane_entity.read(cx).focus_handle(cx);
        let mut panes = HashMap::new();
        panes.insert(initial_pane, pane_entity);
        let keymap = options.keymap.clone();

        window.focus(&initial_focus, cx);
        window.activate_window();
        // Re-assert focus after the first render has registered the focusable node.
        cx.defer_in(window, |view, window, cx| {
            view.focus_active_pane(window, cx);
        });

        Self {
            i18n,
            theme,
            options,
            tabs,
            panes,
            settings_open: false,
            spec_warnings_dismissed: false,
            resolved_ui_font: resolve_ui_font(&window.text_system().all_font_names()),
            zoom: 1.0,
            keymap,
        }
    }

    /// Focuses the currently active terminal pane in `window`.
    pub fn focus_active_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        let active_id = self.tabs.active_tab().active_pane;
        if let Some(pane) = self.panes.get(&active_id) {
            let handle = pane.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    fn spawn_pane(
        options: &RootViewOptions,
        theme: &Theme,
        i18n: &I18n,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalView> {
        let (command_spec, integration_guard) = match IntegrationInstall::prepare_command(
            &options.shell_program,
            &LaunchOptions::default(),
        ) {
            Ok((spec, guard)) => (spec, Some(guard)),
            Err(err) => {
                tracing::warn!(error = %err, "shell integration unavailable; falling back to raw shell");
                (PtyCommandSpec::new(&options.shell_program), None)
            }
        };

        let term_theme = theme.clone();
        let term_i18n = i18n.clone();
        let font_family = options.font_family.clone();
        let font_size = options.font_size;
        let session_config = options.session_config.clone();
        let history = Arc::clone(&options.history);
        let completion = Arc::clone(&options.completion);
        let keymap = options.keymap.clone();

        cx.new(|cx| {
            TerminalView::new(
                command_spec,
                integration_guard,
                session_config,
                history,
                completion,
                keymap,
                term_theme,
                term_i18n,
                font_family,
                font_size,
                cx,
            )
        })
    }

    /// Switches the active UI locale in place without recreating the window or PTYs.
    pub fn set_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        for pane in self.panes.values() {
            pane.update(cx, |_term, cx| cx.notify());
        }
        cx.notify();
    }

    /// Toggles between bundled dark and light themes across all open panes.
    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.theme.preset.toggle();
        self.set_theme_preset(next, cx);
    }

    /// Applies an explicit [`ThemePreset`] across chrome and every open terminal pane.
    pub fn set_theme_preset(&mut self, preset: ThemePreset, cx: &mut Context<Self>) {
        if let Ok(loaded) = Theme::load_preset(preset) {
            self.theme = loaded.clone();
            for pane in self.panes.values() {
                pane.update(cx, |term, cx| {
                    term.set_theme(loaded.clone(), cx);
                });
            }
            cx.notify();
        }
    }

    /// Opens a new tab with a fresh shell session.
    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (_tab_id, pane_id) = self.tabs.add_tab();
        let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, cx);
        entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
        self.panes.insert(pane_id, entity);
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    /// Splits the currently focused pane horizontally or vertically.
    pub fn split_active_pane(
        &mut self,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(new_pane) = self.tabs.split_active(axis) {
            let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, cx);
            entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
            self.panes.insert(new_pane, entity);
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    /// Closes the active pane (or its tab if it was the last pane in that tab).
    pub fn close_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(removed) = self.tabs.close_active_pane() {
            self.panes.remove(&removed);
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    /// Closes a specific tab by index (no-op if it is the last tab).
    pub fn close_tab_at(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(removed_panes) = self.tabs.close_tab(idx) else {
            return;
        };
        for pane_id in removed_panes {
            self.panes.remove(&pane_id);
        }
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    /// Adjusts zoom uniformly across every open pane.
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(
            crate::terminal::metrics::MIN_ZOOM,
            crate::terminal::metrics::MAX_ZOOM,
        );
        for pane in self.panes.values() {
            pane.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
        }
        cx.notify();
    }

    /// Returns the active localization handle.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// Returns the active theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    fn handle_window_shortcuts(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        let stroke =
            KeyStrokeSpec::from_parts(mods.control, mods.shift, mods.alt, &event.keystroke.key);
        let active_pane = self.tabs.active_pane();
        let in_raw_mode = self
            .panes
            .get(&active_pane)
            .is_none_or(|pane| !pane.read(cx).is_editor_active());
        let Some(action) = self.keymap.resolve(&stroke, in_raw_mode) else {
            return;
        };
        match action {
            AppAction::NewTab => {
                self.new_tab(window, cx);
                cx.stop_propagation();
            }
            AppAction::ClosePane => {
                self.close_active_pane(window, cx);
                cx.stop_propagation();
            }
            AppAction::SplitRight => {
                self.split_active_pane(SplitAxis::Horizontal, window, cx);
                cx.stop_propagation();
            }
            AppAction::SplitDown => {
                self.split_active_pane(SplitAxis::Vertical, window, cx);
                cx.stop_propagation();
            }
            AppAction::CycleLocale => {
                self.set_locale(self.i18n.locale().next(), cx);
                cx.stop_propagation();
            }
            AppAction::OpenSettings => {
                self.settings_open = !self.settings_open;
                self.focus_active_pane(window, cx);
                cx.notify();
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn render_split_node(
        &self,
        node: &SplitNode,
        active_pane: PaneId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            SplitNode::Leaf(pane_id) => {
                let is_active = *pane_id == active_pane;
                let border = if is_active && self.panes.len() > 1 {
                    self.theme.accent
                } else {
                    self.theme.border
                };
                let pid = *pane_id;
                let mut wrapper = div()
                    .id(("pane-leaf", pid.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .size_full()
                    .border_1()
                    .border_color(border)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |view, _ev, window, cx| {
                            view.tabs.active_tab_mut().active_pane = pid;
                            view.focus_active_pane(window, cx);
                            cx.notify();
                        }),
                    );
                if let Some(entity) = self.panes.get(pane_id) {
                    wrapper = wrapper.child(entity.clone());
                }
                wrapper.into_any_element()
            }
            SplitNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let r1 = ratio.clamp(0.15, 0.85);
                let r2 = 1.0 - r1;
                let min_w = px(MIN_PANE_WIDTH.min(120.0));
                let min_h = px(MIN_PANE_HEIGHT.min(80.0));
                let (first_min_w, first_min_h, second_min_w, second_min_h) = match axis {
                    SplitAxis::Horizontal => (min_w, px(0.0), min_w, px(0.0)),
                    SplitAxis::Vertical => (px(0.0), min_h, px(0.0), min_h),
                };
                let first_el = div()
                    .flex_basis(relative(r1))
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(first_min_w)
                    .min_h(first_min_h)
                    .child(self.render_split_node(first, active_pane, cx));
                let second_el = div()
                    .flex_basis(relative(r2))
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(second_min_w)
                    .min_h(second_min_h)
                    .child(self.render_split_node(second, active_pane, cx));
                let divider = match axis {
                    SplitAxis::Horizontal => div().w(px(3.0)).h_full().bg(self.theme.border),
                    SplitAxis::Vertical => div().h(px(3.0)).w_full().bg(self.theme.border),
                };

                let container = match axis {
                    SplitAxis::Horizontal => div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .size_full(),
                    SplitAxis::Vertical => div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .size_full(),
                };
                container
                    .child(first_el)
                    .child(divider)
                    .child(second_el)
                    .into_any_element()
            }
        }
    }

    fn render_settings_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.i18n.t(MessageId::SettingsTitle);
        let close_label = self.i18n.t(MessageId::SettingsClose);
        let lang_header = self.i18n.t(MessageId::MenuLanguage);
        let theme_header = self.i18n.t(MessageId::MenuTheme);
        let zoom_header = self.i18n.t(MessageId::SettingsZoom);
        let en_label = self.i18n.t(MessageId::LocaleEn);
        let es_label = self.i18n.t(MessageId::LocaleEs);
        let dark_label = self.i18n.t(MessageId::ThemeDark);
        let light_label = self.i18n.t(MessageId::ThemeLight);
        let zoom_in = self.i18n.t(MessageId::MenuZoomIn);
        let zoom_out = self.i18n.t(MessageId::MenuZoomOut);
        let zoom_reset = self.i18n.t(MessageId::MenuZoomReset);
        let current_locale = self.i18n.locale();
        let current_preset = self.theme.preset;
        let next_zoom_in = self.zoom + ZOOM_STEP;
        let next_zoom_out = self.zoom - ZOOM_STEP;

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(10.0))
            .bg(self.theme.surface)
            .border_b_1()
            .border_color(self.theme.accent)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                    .child(toolbar_button(
                        "settings-close-btn",
                        close_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, window, cx| {
                            view.settings_open = false;
                            view.focus_active_pane(window, cx);
                            cx.notify();
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(self.theme.foreground_muted)
                                    .child(lang_header),
                            )
                            .child(toolbar_button(
                                "settings-locale-en",
                                en_label,
                                current_locale == Locale::En,
                                &self.theme,
                                cx,
                                |view, _ev, _win, cx| view.set_locale(Locale::En, cx),
                            ))
                            .child(toolbar_button(
                                "settings-locale-es",
                                es_label,
                                current_locale == Locale::Es,
                                &self.theme,
                                cx,
                                |view, _ev, _win, cx| view.set_locale(Locale::Es, cx),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(self.theme.foreground_muted)
                                    .child(theme_header),
                            )
                            .child(toolbar_button(
                                "settings-theme-dark",
                                dark_label,
                                current_preset == ThemePreset::Dark,
                                &self.theme,
                                cx,
                                |view, _ev, _win, cx| view.set_theme_preset(ThemePreset::Dark, cx),
                            ))
                            .child(toolbar_button(
                                "settings-theme-light",
                                light_label,
                                current_preset == ThemePreset::Light,
                                &self.theme,
                                cx,
                                |view, _ev, _win, cx| view.set_theme_preset(ThemePreset::Light, cx),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(self.theme.foreground_muted)
                                    .child(zoom_header),
                            )
                            .child(toolbar_button(
                                "settings-zoom-out",
                                zoom_out,
                                false,
                                &self.theme,
                                cx,
                                move |view, _ev, _win, cx| view.set_zoom(next_zoom_out, cx),
                            ))
                            .child(toolbar_button(
                                "settings-zoom-reset",
                                zoom_reset,
                                false,
                                &self.theme,
                                cx,
                                |view, _ev, _win, cx| view.set_zoom(1.0, cx),
                            ))
                            .child(toolbar_button(
                                "settings-zoom-in",
                                zoom_in,
                                false,
                                &self.theme,
                                cx,
                                move |view, _ev, _win, cx| view.set_zoom(next_zoom_in, cx),
                            )),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SourisRootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_w: f32 = window.viewport_size().width.into();
        let breakpoint = classify_breakpoint(viewport_w);
        let tab_bar_budget = (viewport_w - 280.0).max(160.0);
        let tab_layout = compute_tab_bar_layout(tab_bar_budget, self.tabs.tabs().len());

        let active_pane_id = self.tabs.active_pane();
        let (grid_dims, zoom_pct, alt_screen, session_state, shell_flavor, prompt_state) =
            if let Some(active_entity) = self.panes.get(&active_pane_id) {
                let term = active_entity.read(cx);
                (
                    term.grid_dimensions(),
                    term.metrics().zoom_percent(),
                    term.is_alt_screen(),
                    term.session_state(),
                    term.shell_flavor(),
                    term.prompt_state(),
                )
            } else {
                (
                    crate::terminal::layout::GridDimensions { cols: 80, rows: 24 },
                    100,
                    false,
                    PtySessionState::Running,
                    None,
                    None,
                )
            };

        let (status_label, status_dot_color) = match session_state {
            PtySessionState::Exited(code) => (
                self.i18n
                    .t_args(MessageId::StatusShellExited, &[("code", code.to_string())]),
                self.theme.error,
            ),
            _ if alt_screen => (self.i18n.t(MessageId::StatusRawMode), self.theme.warning),
            _ if matches!(
                prompt_state,
                Some(PromptState::Running | PromptState::Submitting)
            ) =>
            {
                (self.i18n.t(MessageId::StatusRunning), self.theme.accent)
            }
            _ if matches!(prompt_state, Some(PromptState::PromptReady)) => {
                (self.i18n.t(MessageId::StatusReady), self.theme.success)
            }
            _ if prompt_state.is_some() => (
                self.i18n.t(MessageId::StatusShellNative),
                self.theme.warning,
            ),
            _ => (self.i18n.t(MessageId::StatusReady), self.theme.success),
        };
        let grid_label = self.i18n.t_args(
            MessageId::StatusGridSize,
            &[
                ("cols", grid_dims.cols.to_string()),
                ("rows", grid_dims.rows.to_string()),
            ],
        );
        let zoom_label = self
            .i18n
            .t_args(MessageId::StatusZoom, &[("percent", zoom_pct.to_string())]);
        let untitled_tab = self.i18n.t(MessageId::TabUntitled);

        // Adaptive tab strip honoring computed visible/overflow count.
        let mut tab_strip = div().flex().flex_row().items_center().gap(px(4.0));
        tab_strip = tab_strip.child(
            div()
                .w(px(8.0))
                .h(px(8.0))
                .mr(px(4.0))
                .rounded(px(4.0))
                .bg(self.theme.accent),
        );

        let active_idx = self.tabs.active_index();
        let multi_tab = self.tabs.tabs().len() > 1;
        let total_tabs = self.tabs.tabs().len();
        let visible_tabs = tab_layout.visible_tabs.max(1).min(total_tabs);
        let start_tab = if active_idx >= visible_tabs {
            active_idx + 1 - visible_tabs
        } else {
            0
        };
        for (idx, tab) in self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .skip(start_tab)
            .take(visible_tabs)
        {
            let is_active = idx == active_idx;
            let raw_title = tab
                .custom_title
                .clone()
                .or_else(|| {
                    self.panes
                        .get(&tab.active_pane)
                        .and_then(|p| p.read(cx).title())
                })
                .unwrap_or_else(|| format!("{untitled_tab} {}", idx + 1));
            let label = truncate_header_text(
                &raw_title,
                if breakpoint == ViewportBreakpoint::Compact {
                    12
                } else {
                    20
                },
            );
            let mut tab_pill = div()
                .id(("tab-item", tab.id.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .bg(if is_active {
                    self.theme.surface_elevated
                } else {
                    self.theme.surface
                })
                .border_b_2()
                .border_color(if is_active {
                    self.theme.accent
                } else {
                    self.theme.surface
                })
                .text_size(px(12.0))
                .text_color(if is_active {
                    self.theme.foreground
                } else {
                    self.theme.foreground_muted
                })
                .cursor_pointer()
                .hover(|s| s.bg(self.theme.surface_elevated))
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    view.tabs.select_tab(idx);
                    view.focus_active_pane(window, cx);
                    cx.notify();
                }))
                .child(label);

            if multi_tab {
                tab_pill = tab_pill.child(
                    div()
                        .id(("tab-close-btn", tab.id.0))
                        .px(px(3.0))
                        .rounded(px(3.0))
                        .text_size(px(11.0))
                        .text_color(self.theme.foreground_muted)
                        .hover(|s| s.bg(self.theme.border).text_color(self.theme.foreground))
                        .on_click(cx.listener(move |view, _ev, window, cx| {
                            cx.stop_propagation();
                            view.close_tab_at(idx, window, cx);
                        }))
                        .child("×"),
                );
            }
            tab_strip = tab_strip.child(tab_pill);
        }
        if tab_layout.hidden_tabs > 0 {
            let overflow_label = self.i18n.t_args(
                MessageId::TabOverflowTooltip,
                &[("count", tab_layout.hidden_tabs.to_string())],
            );
            tab_strip = tab_strip.child(
                div()
                    .id("tab-overflow")
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(self.theme.surface_elevated)
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(self.theme.foreground))
                    .on_click(cx.listener(|view, _ev, window, cx| {
                        let next = (view.tabs.active_index() + 1) % view.tabs.tabs().len();
                        view.tabs.select_tab(next);
                        view.focus_active_pane(window, cx);
                        cx.notify();
                    }))
                    .child(overflow_label),
            );
        }
        tab_strip = tab_strip.child(ghost_icon_button(
            "btn-new-tab",
            "+",
            false,
            &self.theme,
            cx,
            |view, _ev, window, cx| view.new_tab(window, cx),
        ));

        let drag_region = div()
            .id("titlebar-drag-region")
            .flex_1()
            .h_full()
            .min_w(px(32.0))
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |ev, window, _cx| {
                if ev.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .on_mouse_down(MouseButton::Right, |ev, window, _cx| {
                window.show_window_menu(ev.position);
            });

        let mut actions = div().flex().flex_row().items_center().gap(px(2.0));
        if breakpoint != ViewportBreakpoint::Compact {
            actions = actions
                .child(ghost_icon_button(
                    "btn-split-right",
                    "◫",
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| {
                        view.split_active_pane(SplitAxis::Horizontal, window, cx)
                    },
                ))
                .child(ghost_icon_button(
                    "btn-split-down",
                    "⬓",
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| view.split_active_pane(SplitAxis::Vertical, window, cx),
                ));
        }
        actions = actions.child(ghost_icon_button(
            "btn-settings",
            "⚙",
            false,
            &self.theme,
            cx,
            |view, _ev, _win, cx| {
                view.settings_open = !view.settings_open;
                cx.notify();
            },
        ));

        let is_csd = matches!(window.window_decorations(), Decorations::Client { .. });
        let is_maximized = window.is_maximized();
        if is_csd {
            let controls = window.window_controls();
            let mut win_btns = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .pl(px(6.0))
                .border_l_1()
                .border_color(self.theme.border);

            if controls.minimize {
                win_btns = win_btns.child(div().window_control_area(WindowControlArea::Min).child(
                    ghost_icon_button(
                        "win-btn-minimize",
                        "−",
                        false,
                        &self.theme,
                        cx,
                        |_view, _ev, window, _cx| window.minimize_window(),
                    ),
                ));
            }
            if controls.maximize {
                let max_glyph = if is_maximized { "❐" } else { "□" };
                win_btns = win_btns.child(div().window_control_area(WindowControlArea::Max).child(
                    ghost_icon_button(
                        "win-btn-maximize",
                        max_glyph,
                        false,
                        &self.theme,
                        cx,
                        |_view, _ev, window, _cx| window.zoom_window(),
                    ),
                ));
            }
            win_btns = win_btns.child(div().window_control_area(WindowControlArea::Close).child(
                ghost_icon_button(
                    "win-btn-close",
                    "×",
                    true,
                    &self.theme,
                    cx,
                    |_view, _ev, window, _cx| window.remove_window(),
                ),
            ));
            actions = actions.child(win_btns);
        }

        let active_tree = self.tabs.active_tab().root.clone();
        let pane_content = self.render_split_node(&active_tree, active_pane_id, cx);

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .capture_key_down(cx.listener(Self::handle_window_shortcuts));
        if is_csd && !is_maximized {
            root = root.border_1().border_color(self.theme.border);
        }
        if let Some(ui_font) = &self.resolved_ui_font {
            root = root.font_family(ui_font.clone());
        }
        root = root.child(
            div()
                .h(px(38.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .px(px(10.0))
                .bg(self.theme.surface)
                .border_b_1()
                .border_color(self.theme.border)
                .child(tab_strip)
                .child(drag_region)
                .child(actions),
        );

        if self.settings_open {
            root = root.child(self.render_settings_panel(cx));
        }

        if !self.spec_warnings_dismissed
            && let Some(first_err) = self.options.completion.spec_errors().first()
        {
            let warning_text = self.i18n.t_args(
                MessageId::ErrorSpecInvalid,
                &[
                    ("file", first_err.file_name().to_owned()),
                    ("reason", first_err.to_string()),
                ],
            );
            let dismiss_label = self.i18n.t(MessageId::ActionDismiss);
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(4.0))
                    .bg(self.theme.surface_elevated)
                    .border_b_1()
                    .border_color(self.theme.warning)
                    .text_size(px(12.0))
                    .text_color(self.theme.warning)
                    .child(warning_text)
                    .child(toolbar_button(
                        "dismiss-spec-warning",
                        dismiss_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, window, cx| {
                            view.spec_warnings_dismissed = true;
                            view.focus_active_pane(window, cx);
                            cx.notify();
                        },
                    )),
            );
        }

        let mut status_left = div().flex().flex_row().items_center().gap(px(8.0));
        status_left = status_left
            .child(
                div()
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded(px(4.0))
                    .bg(status_dot_color),
            )
            .child(status_label);
        if let Some(flavor) = shell_flavor {
            status_left = status_left.child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(self.theme.surface_elevated)
                    .text_size(px(10.5))
                    .text_color(self.theme.accent)
                    .child(flavor),
            );
        }

        let locale_badge = match self.i18n.locale() {
            Locale::En => "EN",
            Locale::Es => "ES",
        };
        let theme_badge = match self.theme.preset {
            ThemePreset::Dark => self.i18n.t(MessageId::ThemeDark),
            ThemePreset::Light => self.i18n.t(MessageId::ThemeLight),
        };

        root = root
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .w_full()
                    .child(pane_content),
            )
            .child(
                div()
                    .h(px(24.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .bg(self.theme.surface)
                    .border_t_1()
                    .border_color(self.theme.border)
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(status_left)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(grid_label)
                            .child(zoom_label)
                            .child(
                                div()
                                    .id("status-theme-toggle")
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(self.theme.foreground))
                                    .on_click(cx.listener(|view, _ev, window, cx| {
                                        view.toggle_theme(cx);
                                        view.focus_active_pane(window, cx);
                                    }))
                                    .child(theme_badge),
                            )
                            .child(
                                div()
                                    .id("status-locale-toggle")
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(self.theme.surface_elevated)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(self.theme.foreground))
                                    .on_click(cx.listener(|view, _ev, window, cx| {
                                        let next = view.i18n.locale().next();
                                        view.set_locale(next, cx);
                                        view.focus_active_pane(window, cx);
                                    }))
                                    .child(locale_badge),
                            ),
                    ),
            );

        if is_csd && !is_maximized {
            root = root
                .child(resize_edge_strip("resize-top", ResizeEdge::Top))
                .child(resize_edge_strip("resize-bottom", ResizeEdge::Bottom))
                .child(resize_edge_strip("resize-left", ResizeEdge::Left))
                .child(resize_edge_strip("resize-right", ResizeEdge::Right))
                .child(resize_corner_strip("resize-tl", ResizeEdge::TopLeft))
                .child(resize_corner_strip("resize-tr", ResizeEdge::TopRight))
                .child(resize_corner_strip("resize-bl", ResizeEdge::BottomLeft))
                .child(resize_corner_strip("resize-br", ResizeEdge::BottomRight));
        }

        root
    }
}

impl Focusable for SourisRootView {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        let active_id = self.tabs.active_tab().active_pane;
        if let Some(pane) = self.panes.get(&active_id) {
            return pane.read(cx).focus_handle(cx);
        }
        if let Some(pane) = self.panes.values().next() {
            return pane.read(cx).focus_handle(cx);
        }
        cx.focus_handle()
    }
}

fn resize_edge_strip(id: &'static str, edge: ResizeEdge) -> AnyElement {
    let base = div().id(id).absolute();
    let positioned = match edge {
        ResizeEdge::Top => base
            .top(px(0.0))
            .left(px(8.0))
            .right(px(8.0))
            .h(px(4.0))
            .cursor_ns_resize(),
        ResizeEdge::Bottom => base
            .bottom(px(0.0))
            .left(px(8.0))
            .right(px(8.0))
            .h(px(5.0))
            .cursor_ns_resize(),
        ResizeEdge::Left => base
            .left(px(0.0))
            .top(px(8.0))
            .bottom(px(8.0))
            .w(px(5.0))
            .cursor_ew_resize(),
        ResizeEdge::Right => base
            .right(px(0.0))
            .top(px(8.0))
            .bottom(px(8.0))
            .w(px(5.0))
            .cursor_ew_resize(),
        _ => base,
    };
    positioned
        .on_mouse_down(MouseButton::Left, move |_ev, window, _cx| {
            window.start_window_resize(edge);
        })
        .into_any_element()
}

fn resize_corner_strip(id: &'static str, edge: ResizeEdge) -> AnyElement {
    let base = div().id(id).absolute().w(px(6.0)).h(px(6.0));
    let positioned = match edge {
        ResizeEdge::TopLeft => base.top(px(0.0)).left(px(0.0)).cursor_nwse_resize(),
        ResizeEdge::TopRight => base.top(px(0.0)).right(px(0.0)).cursor_nesw_resize(),
        ResizeEdge::BottomLeft => base.bottom(px(0.0)).left(px(0.0)).cursor_nesw_resize(),
        ResizeEdge::BottomRight => base.bottom(px(0.0)).right(px(0.0)).cursor_nwse_resize(),
        _ => base,
    };
    positioned
        .on_mouse_down(MouseButton::Left, move |_ev, window, _cx| {
            window.start_window_resize(edge);
        })
        .into_any_element()
}
