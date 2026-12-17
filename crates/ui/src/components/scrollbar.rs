//! Pure scrollbar geometry and GPUI scrollback thumb indicator.

use gpui::{AnyElement, div, prelude::*, px};

use crate::theme::Theme;

/// Computed normalized thumb position and size for a terminal scrollback bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarGeometry {
    /// Top offset as a fraction `[0.0, 1.0]` of track height.
    pub thumb_top_ratio: f32,
    /// Thumb height as a fraction `(0.0, 1.0]` of track height.
    pub thumb_height_ratio: f32,
    /// `true` when scrollback exists and the scrollbar should be displayed.
    pub visible: bool,
}

/// Computes scrollbar geometry from visible viewport rows, total scrollback lines,
/// and current `display_offset` (`0` = pinned to live bottom).
pub fn compute_scrollbar_geometry(
    visible_rows: usize,
    history_size: usize,
    display_offset: usize,
) -> ScrollbarGeometry {
    if history_size == 0 || visible_rows == 0 {
        return ScrollbarGeometry {
            thumb_top_ratio: 0.0,
            thumb_height_ratio: 1.0,
            visible: false,
        };
    }

    let total = (visible_rows + history_size) as f32;
    let thumb_height_ratio = (visible_rows as f32 / total).clamp(0.08, 1.0);
    let max_top = (1.0 - thumb_height_ratio).max(0.0);
    let scroll_fraction = 1.0 - (display_offset.min(history_size) as f32 / history_size as f32);
    let thumb_top_ratio = (scroll_fraction * max_top).clamp(0.0, max_top);

    ScrollbarGeometry {
        thumb_top_ratio,
        thumb_height_ratio,
        visible: true,
    }
}

/// Renders a subtle vertical scrollbar strip alongside a scrolled terminal grid.
pub fn render_scrollbar(geom: ScrollbarGeometry, track_height: f32, theme: &Theme) -> AnyElement {
    if !geom.visible {
        return div().w(px(0.0)).into_any_element();
    }
    let track_h = track_height.max(24.0);
    let top_px = geom.thumb_top_ratio * track_h;
    let thumb_h = (geom.thumb_height_ratio * track_h).max(16.0);

    div()
        .w(px(6.0))
        .h_full()
        .bg(theme.surface)
        .relative()
        .child(
            div()
                .absolute()
                .top(px(top_px))
                .left(px(1.0))
                .w(px(4.0))
                .h(px(thumb_h))
                .rounded(px(2.0))
                .bg(theme.border),
        )
        .into_any_element()
}

/// Computes scrollbar geometry for a free pixel-scrolled viewport (e.g. tooltips).
pub fn compute_overflow_scrollbar_geometry(
    viewport_height: f32,
    offset_px: f32,
    max_offset_px: f32,
) -> ScrollbarGeometry {
    if viewport_height <= 0.0 || max_offset_px <= 0.5 {
        return ScrollbarGeometry {
            thumb_top_ratio: 0.0,
            thumb_height_ratio: 1.0,
            visible: false,
        };
    }
    let content_height = viewport_height + max_offset_px;
    let thumb_height_ratio = (viewport_height / content_height).clamp(0.08, 1.0);
    let max_top = (1.0 - thumb_height_ratio).max(0.0);
    let fraction = if offset_px.is_finite() {
        (offset_px / max_offset_px).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ScrollbarGeometry {
        thumb_top_ratio: (fraction * max_top).clamp(0.0, max_top),
        thumb_height_ratio,
        visible: true,
    }
}
