//! Reusable localized button primitive styled with [`crate::theme::Theme`].

use gpui::{AnyElement, ClickEvent, Context, ElementId, Window, div, prelude::*, px};

use crate::theme::Theme;

/// Renders a compact themed toolbar button.
pub fn toolbar_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    active: bool,
    theme: &Theme,
    cx: &mut Context<V>,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let bg = if active {
        theme.accent
    } else {
        theme.surface_elevated
    };
    let fg = if active {
        theme.accent_foreground
    } else {
        theme.foreground
    };

    div()
        .id(id)
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .bg(bg)
        .text_color(fg)
        .border_1()
        .border_color(theme.border)
        .text_size(px(12.0))
        .cursor_pointer()
        .on_click(cx.listener(on_click))
        .child(label.into())
        .into_any_element()
}
