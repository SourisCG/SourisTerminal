//! GPUI user interface crate for SourisTerminal.
//!
//! All `gpui` usage is isolated inside this crate. Every visible text element
//! resolves through `souris-i18n` — no user-facing strings are hardcoded.

#![forbid(unsafe_code)]

pub mod blocks;
pub mod completion;
pub mod components;
pub mod editor;
pub mod layout;
pub mod panes;
pub mod terminal;
pub mod theme;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Entity, IntoElement, KeyDownEvent, Render, Window, div, prelude::*, px,
};
use souris_command_history::HistoryStore;
use souris_completion::CompletionEngine;
use souris_i18n::{I18n, Locale, MessageId};
use souris_shell_integration::{IntegrationInstall, LaunchOptions};
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySessionConfig, PtySessionState};

use crate::blocks::header::truncate_header_text;
use crate::components::button::toolbar_button;
use crate::layout::responsive::{ViewportBreakpoint, classify_breakpoint, compute_tab_bar_layout};
use crate::panes::splits::{PaneId, SplitAxis, SplitNode};
use crate::panes::tabs::TabManager;
use crate::terminal::metrics::ZOOM_STEP;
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
    zoom: f32,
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
    /// Creates a new root window view with one initial tab and terminal pane.
    pub fn new(i18n: I18n, options: RootViewOptions, cx: &mut Context<Self>) -> Self {
        let theme =
            Theme::load_preset(options.theme_preset).expect("bundled theme JSON must be valid");
        let (tabs, _tab_id, initial_pane) = TabManager::new();
        let pane_entity = Self::spawn_pane(&options, &theme, &i18n, cx);
        let mut panes = HashMap::new();
        panes.insert(initial_pane, pane_entity);

        Self {
            i18n,
            theme,
            options,
            tabs,
            panes,
            settings_open: false,
            spec_warnings_dismissed: false,
            zoom: 1.0,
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

        cx.new(|cx| {
            TerminalView::new(
                command_spec,
                integration_guard,
                session_config,
                history,
                completion,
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
    pub fn new_tab(&mut self, cx: &mut Context<Self>) {
        let (_tab_id, pane_id) = self.tabs.add_tab();
        let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, cx);
        entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
        self.panes.insert(pane_id, entity);
        cx.notify();
    }

    /// Splits the currently focused pane horizontally or vertically.
    pub fn split_active_pane(&mut self, axis: SplitAxis, cx: &mut Context<Self>) {
        if let Some(new_pane) = self.tabs.split_active(axis) {
            let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, cx);
            entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
            self.panes.insert(new_pane, entity);
            cx.notify();
        }
    }

    /// Closes the active pane (or its tab if it was the last pane in that tab).
    pub fn close_active_pane(&mut self, cx: &mut Context<Self>) {
        if let Some(removed) = self.tabs.close_active_pane() {
            self.panes.remove(&removed);
            cx.notify();
        }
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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if mods.control && mods.shift && !mods.alt {
            match key {
                "t" => self.new_tab(cx),
                "w" => self.close_active_pane(cx),
                "d" => self.split_active_pane(SplitAxis::Horizontal, cx),
                "e" => self.split_active_pane(SplitAxis::Vertical, cx),
                "l" => self.set_locale(self.i18n.locale().next(), cx),
                _ => {}
            }
        } else if mods.control && !mods.shift && !mods.alt && key == "," {
            self.settings_open = !self.settings_open;
            cx.notify();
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
                    .size_full()
                    .border_1()
                    .border_color(border)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |view, _ev, _win, cx| {
                            view.tabs.active_tab_mut().active_pane = pid;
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
                first,
                second,
                ..
            } => {
                let first_el = self.render_split_node(first, active_pane, cx);
                let second_el = self.render_split_node(second, active_pane, cx);
                let divider = match axis {
                    SplitAxis::Horizontal => div().w(px(3.0)).h_full().bg(self.theme.border),
                    SplitAxis::Vertical => div().h(px(3.0)).w_full().bg(self.theme.border),
                };

                let container = match axis {
                    SplitAxis::Horizontal => div().flex().flex_row().flex_1().size_full(),
                    SplitAxis::Vertical => div().flex().flex_col().flex_1().size_full(),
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
                        |view, _ev, _win, cx| {
                            view.settings_open = false;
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
        let (grid_dims, zoom_pct, alt_screen, session_state) =
            if let Some(active_entity) = self.panes.get(&active_pane_id) {
                let term = active_entity.read(cx);
                (
                    term.grid_dimensions(),
                    term.metrics().zoom_percent(),
                    term.is_alt_screen(),
                    term.session_state(),
                )
            } else {
                (
                    crate::terminal::layout::GridDimensions { cols: 80, rows: 24 },
                    100,
                    false,
                    PtySessionState::Running,
                )
            };

        let status_label = match session_state {
            PtySessionState::Exited(code) => self
                .i18n
                .t_args(MessageId::StatusShellExited, &[("code", code.to_string())]),
            _ if alt_screen => self.i18n.t(MessageId::StatusRawMode),
            _ => self.i18n.t(MessageId::StatusReady),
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
        let new_tab_label = self.i18n.t(MessageId::TabNew);
        let split_right_label = self.i18n.t(MessageId::PaneSplitRight);
        let split_down_label = self.i18n.t(MessageId::PaneSplitDown);
        let settings_label = self.i18n.t(MessageId::MenuSettings);
        let untitled_tab = self.i18n.t(MessageId::TabUntitled);

        // Adaptive tab strip honoring computed visible/overflow count.
        let mut tab_strip = div().flex().flex_row().items_center().gap(px(4.0));
        let active_idx = self.tabs.active_index();
        for (idx, tab) in self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .take(tab_layout.visible_tabs)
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
            tab_strip = tab_strip.child(toolbar_button(
                ("tab-item", tab.id.0),
                label,
                is_active,
                &self.theme,
                cx,
                move |view, _ev, _win, cx| {
                    view.tabs.select_tab(idx);
                    cx.notify();
                },
            ));
        }
        if tab_layout.hidden_tabs > 0 {
            let overflow_label = self.i18n.t_args(
                MessageId::TabOverflowTooltip,
                &[("count", tab_layout.hidden_tabs.to_string())],
            );
            tab_strip = tab_strip.child(
                div()
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(self.theme.surface_elevated)
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(overflow_label),
            );
        }

        let mut actions = div().flex().flex_row().items_center().gap(px(6.0));
        actions = actions.child(toolbar_button(
            "btn-new-tab",
            new_tab_label,
            false,
            &self.theme,
            cx,
            |view, _ev, _win, cx| view.new_tab(cx),
        ));
        if breakpoint != ViewportBreakpoint::Compact {
            actions = actions
                .child(toolbar_button(
                    "btn-split-right",
                    split_right_label,
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, _win, cx| view.split_active_pane(SplitAxis::Horizontal, cx),
                ))
                .child(toolbar_button(
                    "btn-split-down",
                    split_down_label,
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, _win, cx| view.split_active_pane(SplitAxis::Vertical, cx),
                ));
        }
        actions = actions.child(toolbar_button(
            "btn-settings",
            settings_label,
            self.settings_open,
            &self.theme,
            cx,
            |view, _ev, _win, cx| {
                view.settings_open = !view.settings_open;
                cx.notify();
            },
        ));

        let active_tree = self.tabs.active_tab().root.clone();
        let pane_content = self.render_split_node(&active_tree, active_pane_id, cx);

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .on_key_down(cx.listener(Self::handle_window_shortcuts))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(self.theme.surface)
                    .border_b_1()
                    .border_color(self.theme.border)
                    .child(tab_strip)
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
                        |view, _ev, _win, cx| {
                            view.spec_warnings_dismissed = true;
                            cx.notify();
                        },
                    )),
            );
        }

        root = root
            .child(div().flex_1().size_full().child(pane_content))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(4.0))
                    .bg(self.theme.surface)
                    .border_t_1()
                    .border_color(self.theme.border)
                    .text_size(px(12.0))
                    .text_color(self.theme.foreground_muted)
                    .child(status_label)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(12.0))
                            .child(grid_label)
                            .child(zoom_label),
                    ),
            );

        root
    }
}
