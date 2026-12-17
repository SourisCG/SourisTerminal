//! Pure scrolling math for the prompt composer when input grows beyond its viewport.

use crate::components::scrollbar::{ScrollbarGeometry, compute_scrollbar_geometry};

/// Maximum number of wrapped visual rows visible inside the prompt input box.
pub const MAX_COMPOSER_VISIBLE_ROWS: usize = 8;
/// Vertical gap between wrapped composer rows in logical pixels.
pub const COMPOSER_ROW_GAP: f32 = 2.0;

/// Returns the capped content height of the composer viewport.
pub fn max_composer_content_height(visible_rows: usize, row_line_height: f32) -> f32 {
    let rows = visible_rows.max(1) as f32;
    rows * row_line_height.max(0.0) + (rows - 1.0).max(0.0) * COMPOSER_ROW_GAP
}

/// Returns the maximum positive scroll-top offset in logical pixels.
pub fn max_composer_scroll_offset(total_rows: usize, visible_rows: usize, row_pitch: f32) -> f32 {
    total_rows.saturating_sub(visible_rows.max(1)) as f32 * row_pitch.max(0.0)
}

/// Clamps a scroll-top offset into `[0, max]`.
pub fn clamp_composer_scroll_offset(
    scroll_top: f32,
    total_rows: usize,
    visible_rows: usize,
    row_pitch: f32,
) -> f32 {
    if !scroll_top.is_finite() {
        return 0.0;
    }
    scroll_top.clamp(
        0.0,
        max_composer_scroll_offset(total_rows, visible_rows, row_pitch),
    )
}

/// Returns the first visible row index for a scroll-top offset.
pub fn composer_top_row(
    scroll_top: f32,
    total_rows: usize,
    visible_rows: usize,
    row_pitch: f32,
) -> usize {
    let max_scroll_rows = total_rows.saturating_sub(visible_rows.max(1));
    if max_scroll_rows == 0 || row_pitch <= 0.0 {
        return 0;
    }
    ((scroll_top.max(0.0) / row_pitch).floor() as usize).min(max_scroll_rows)
}

/// Adjusts `scroll_top` minimally so `caret_row` stays inside the visible rows.
pub fn ensure_composer_row_visible(
    scroll_top: f32,
    caret_row: usize,
    total_rows: usize,
    visible_rows: usize,
    row_pitch: f32,
) -> f32 {
    let visible = visible_rows.max(1);
    if total_rows <= visible {
        return 0.0;
    }
    let pitch = row_pitch.max(1.0);
    let mut top = clamp_composer_scroll_offset(scroll_top, total_rows, visible, pitch);
    let top_row = (top / pitch).floor() as usize;
    if caret_row < top_row {
        top = caret_row as f32 * pitch;
    } else if caret_row >= top_row + visible {
        top = (caret_row + 1 - visible) as f32 * pitch;
    }
    clamp_composer_scroll_offset(top, total_rows, visible, pitch)
}

/// Maps a y coordinate inside the scrolled content to a row index.
pub fn composer_row_at_content_y(content_y: f32, row_pitch: f32, total_rows: usize) -> usize {
    if total_rows == 0 {
        return 0;
    }
    ((content_y.max(0.0) / row_pitch.max(1.0)).floor() as usize).min(total_rows - 1)
}

/// Computes scrollbar geometry for the capped composer viewport.
pub fn composer_scrollbar_geometry(
    total_rows: usize,
    visible_rows: usize,
    scroll_top: f32,
    row_pitch: f32,
) -> ScrollbarGeometry {
    let visible = total_rows.min(visible_rows.max(1));
    let hidden = total_rows.saturating_sub(visible);
    if hidden == 0 {
        return compute_scrollbar_geometry(visible, 0, 0);
    }
    let top_row = composer_top_row(scroll_top, total_rows, visible, row_pitch);
    let display_offset = hidden.saturating_sub(top_row);
    compute_scrollbar_geometry(visible, hidden, display_offset)
}
