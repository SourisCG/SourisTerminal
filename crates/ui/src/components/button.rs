//! Reusable localized button primitives styled with [`crate::theme::Theme`].

use gpui::{AnyElement, ClickEvent, Context, ElementId, Window, div, prelude::*, px};

use crate::components::tooltip::TooltipBubble;
use crate::theme::Theme;

/// Renders a compact themed toolbar button with hover feedback.
pub fn toolbar_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    active: bool,
    theme: &Theme,
    cx: &mut Context<V>,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let bg = if active { theme.accent } else { theme.surface };
    let hover_bg = if active {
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
        .rounded(px(5.0))
        .bg(bg)
        .text_color(fg)
        .border_1()
        .border_color(if active {
            theme.accent
        } else {
            theme.border.opacity(0.75)
        })
        .text_size(px(11.5))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(cx.listener(on_click))
        .child(label.into())
        .into_any_element()
}

/// Renders a borderless icon/caption button for window controls and compact chrome actions.
pub fn ghost_icon_button<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    tooltip: impl Into<String>,
    danger_hover: bool,
    theme: &Theme,
    cx: &mut Context<V>,
    on_click: impl Fn(&mut V, &ClickEvent, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let hover_bg = if danger_hover {
        theme.error
    } else {
        theme.surface_elevated
    };
    let hover_fg = if danger_hover {
        theme.accent_foreground
    } else {
        theme.foreground
    };
    let tooltip_theme = theme.clone();
    let tooltip_label = tooltip.into();

    div()
        .id(id)
        .w(px(28.0))
        .h(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .text_size(px(13.0))
        .text_color(theme.foreground_muted)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .on_click(cx.listener(on_click))
        .hoverable_tooltip(move |_window, cx| {
            cx.new(|_| TooltipBubble::new(&tooltip_theme, tooltip_label.clone(), None::<String>))
                .into()
        })
        .tooltip_show_delay(std::time::Duration::from_millis(180))
        .child(label.into())
        .into_any_element()
}
