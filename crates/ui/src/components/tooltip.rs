//! Reusable themed hover tooltip bubble for icon buttons and compact controls.

use gpui::{Render, SharedString, Window, div, prelude::*, px};

use crate::theme::Theme;

/// Tooltip content rendered by GPUI's `hoverable_tooltip`.
#[derive(Debug, Clone)]
pub struct TooltipBubble {
    label: SharedString,
    shortcut: Option<SharedString>,
    theme: Theme,
}

impl TooltipBubble {
    /// Builds a localized tooltip bubble with an optional shortcut hint.
    pub fn new(
        theme: &Theme,
        label: impl Into<SharedString>,
        shortcut: Option<impl Into<SharedString>>,
    ) -> Self {
        Self {
            label: label.into(),
            shortcut: shortcut.map(Into::into),
            theme: theme.clone(),
        }
    }
}

impl Render for TooltipBubble {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .text_size(px(11.5))
            .text_color(self.theme.foreground)
            .child(self.label.clone());
        if let Some(shortcut) = &self.shortcut {
            row = row.child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(self.theme.background)
                    .border_1()
                    .border_color(self.theme.border)
                    .text_size(px(10.5))
                    .text_color(self.theme.foreground_muted)
                    .child(shortcut.clone()),
            );
        }
        row
    }
}
