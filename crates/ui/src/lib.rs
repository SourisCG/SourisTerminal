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

use gpui::{Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use souris_i18n::{I18n, Locale, MessageId};
use souris_shell_integration::IntegrationInstall;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySessionConfig, PtySessionState};

use crate::terminal::view::TerminalView;
use crate::theme::{Theme, ThemePreset};

/// Initial launch options passed from `souris-terminal` (`app`) into [`SourisRootView`].
#[derive(Debug)]
pub struct RootViewOptions {
    pub theme_preset: ThemePreset,
    pub font_family: String,
    pub font_size: f32,
    pub command_spec: PtyCommandSpec,
    pub integration_guard: Option<IntegrationInstall>,
    pub session_config: PtySessionConfig,
}

/// Root GPUI view for a SourisTerminal window.
pub struct SourisRootView {
    i18n: I18n,
    theme: Theme,
    terminal: Entity<TerminalView>,
}

impl std::fmt::Debug for SourisRootView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourisRootView")
            .field("locale", &self.i18n.locale())
            .field("theme", &self.theme.preset)
            .finish_non_exhaustive()
    }
}

impl SourisRootView {
    /// Creates a new root window view hosting a live [`TerminalView`].
    pub fn new(i18n: I18n, options: RootViewOptions, cx: &mut Context<Self>) -> Self {
        let theme =
            Theme::load_preset(options.theme_preset).expect("bundled theme JSON must be valid");
        let term_theme = theme.clone();
        let term_i18n = i18n.clone();
        let terminal = cx.new(|cx| {
            TerminalView::new(
                options.command_spec,
                options.integration_guard,
                options.session_config,
                term_theme,
                term_i18n,
                options.font_family,
                options.font_size,
                cx,
            )
        });
        Self {
            i18n,
            theme,
            terminal,
        }
    }

    /// Switches the active UI locale in place without recreating the window.
    pub fn set_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        cx.notify();
    }

    /// Toggles between bundled dark and light themes.
    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.theme.preset.toggle();
        if let Ok(loaded) = Theme::load_preset(next) {
            self.theme = loaded.clone();
            self.terminal.update(cx, |term, cx| {
                term.set_theme(loaded, cx);
            });
            cx.notify();
        }
    }

    /// Returns the active localization handle.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// Returns the active theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }
}

impl Render for SourisRootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let term_read = self.terminal.read(cx);
        let grid_dims = term_read.grid_dimensions();
        let zoom_pct = term_read.metrics().zoom_percent();
        let alt_screen = term_read.is_alt_screen();
        let session_state = term_read.session_state();
        let dynamic_title = term_read.title();

        let title = dynamic_title.unwrap_or_else(|| self.i18n.t(MessageId::AppTitle));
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
        let lang_label = match self.i18n.locale() {
            Locale::En => self.i18n.t(MessageId::LocaleEn),
            Locale::Es => self.i18n.t(MessageId::LocaleEs),
        };
        let theme_label = match self.theme.preset {
            ThemePreset::Dark => self.i18n.t(MessageId::ThemeDark),
            ThemePreset::Light => self.i18n.t(MessageId::ThemeLight),
        };
        let next_locale = self.i18n.locale().next();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(self.theme.surface)
                    .border_b_1()
                    .border_color(self.theme.border)
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("locale-toggle")
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(self.theme.surface_elevated)
                                    .border_1()
                                    .border_color(self.theme.border)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                                        view.set_locale(next_locale, cx);
                                    }))
                                    .child(lang_label),
                            )
                            .child(
                                div()
                                    .id("theme-toggle")
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(self.theme.surface_elevated)
                                    .border_1()
                                    .border_color(self.theme.border)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|view, _ev, _win, cx| {
                                        view.toggle_theme(cx);
                                    }))
                                    .child(theme_label),
                            ),
                    ),
            )
            .child(div().flex_1().size_full().child(self.terminal.clone()))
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
            )
    }
}
