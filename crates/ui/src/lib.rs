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

use gpui::{Context, IntoElement, Render, Window, div, prelude::*, px};
use souris_i18n::{I18n, Locale, MessageId};

use crate::theme::{Theme, ThemePreset};

/// Root GPUI view for a SourisTerminal window.
///
/// Phase 1 provides the verified localized GPUI window shell with live
/// hot-swappable locale and theme controls; Phases 2–5 progressively mount
/// the GPU terminal grid, command blocks, line editor, splits, and completion UI.
#[derive(Debug)]
pub struct SourisRootView {
    i18n: I18n,
    theme: Theme,
}

impl SourisRootView {
    /// Creates a new root window view with the supplied localization handle and theme.
    pub fn new(i18n: I18n, preset: ThemePreset) -> Self {
        let theme = Theme::load_preset(preset).expect("bundled theme JSON must be valid");
        Self { i18n, theme }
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
            self.theme = loaded;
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
        let title = self.i18n.t(MessageId::AppTitle);
        let tagline = self.i18n.t(MessageId::AppTagline);
        let empty_title = self.i18n.t(MessageId::EmptyTerminalTitle);
        let empty_subtitle = self.i18n.t(MessageId::EmptyTerminalSubtitle);
        let status_ready = self.i18n.t(MessageId::StatusReady);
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
                    .py(px(8.0))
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
                                    .py(px(4.0))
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
                                    .py(px(4.0))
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(empty_title),
                    )
                    .child(
                        div()
                            .text_color(self.theme.foreground_muted)
                            .child(empty_subtitle),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(self.theme.foreground_muted)
                            .child(tagline),
                    ),
            )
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
                    .child(status_ready),
            )
    }
}
