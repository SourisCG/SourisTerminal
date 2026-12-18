//! Headless-testable responsive layout algorithms (breakpoints, tab overflow,
//! completion popup flip/clamp/scroll, header truncation, and resize coalescing).

use std::time::{Duration, Instant};

/// Minimum window dimensions enforced by the application window and layout solvers.
pub const MIN_WINDOW_WIDTH: f32 = 360.0;
pub const MIN_WINDOW_HEIGHT: f32 = 240.0;

/// Responsive layout width breakpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewportBreakpoint {
    /// Narrow window (< 640 px): compact tabs, condensed composer chrome, truncated headers.
    Compact,
    /// Standard window (640..1080 px).
    Medium,
    /// Wide desktop window (>= 1080 px).
    Expanded,
}

/// Classifies a logical viewport width into a [`ViewportBreakpoint`].
pub fn classify_breakpoint(width: f32) -> ViewportBreakpoint {
    if width < 640.0 {
        ViewportBreakpoint::Compact
    } else if width < 1080.0 {
        ViewportBreakpoint::Medium
    } else {
        ViewportBreakpoint::Expanded
    }
}

/// Adaptive density mode for the top tab strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabDensity {
    Full,
    Compact,
    Overflow,
}

/// Computed layout plan for the adaptive tab bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabBarLayout {
    pub density: TabDensity,
    pub visible_tabs: usize,
    pub hidden_tabs: usize,
    pub tab_width: f32,
}

/// Solves how many tabs fit in `available_width` and at what density (`Full`, `Compact`, `Overflow`).
/// Compact default tab minimum width (logical px).
pub const TAB_MIN_WIDTH: f32 = 84.0;
/// Maximum natural width for the active Chrome-style tab (logical px).
pub const TAB_MAX_WIDTH: f32 = 220.0;
/// Maximum natural width for inactive tabs (keeps long names compact like Chrome/Warp).
pub const TAB_INACTIVE_MAX_WIDTH: f32 = 180.0;
/// Width reserved for the overflow pill.
pub const TAB_OVERFLOW_BADGE_WIDTH: f32 = 44.0;
/// Horizontal gap between Chrome-style tabs (they sit flush against each other).
pub const TAB_GAP: f32 = 0.0;
/// Fixed horizontal chrome around a tab title (icon, close slot, and padding).
pub const TAB_CHROME_WIDTH: f32 = 56.0;

pub fn compute_tab_bar_layout(available_width: f32, tab_count: usize) -> TabBarLayout {
    let max_tab_width = TAB_MAX_WIDTH;
    let min_tab_width = TAB_MIN_WIDTH;
    let overflow_badge_width = TAB_OVERFLOW_BADGE_WIDTH;
    let tab_gap = TAB_GAP;

    if tab_count == 0 {
        return TabBarLayout {
            density: TabDensity::Full,
            visible_tabs: 0,
            hidden_tabs: 0,
            tab_width: max_tab_width,
        };
    }

    let width = available_width.max(min_tab_width);
    let gaps = (tab_count.saturating_sub(1) as f32) * tab_gap;
    let per_tab = ((width - gaps) / tab_count as f32).max(1.0);

    if per_tab >= max_tab_width {
        return TabBarLayout {
            density: TabDensity::Full,
            visible_tabs: tab_count,
            hidden_tabs: 0,
            tab_width: max_tab_width,
        };
    }

    if per_tab >= min_tab_width {
        return TabBarLayout {
            density: TabDensity::Compact,
            visible_tabs: tab_count,
            hidden_tabs: 0,
            tab_width: per_tab,
        };
    }

    let usable = (width - overflow_badge_width).max(min_tab_width);
    let visible = ((usable + tab_gap) / (min_tab_width + tab_gap))
        .floor()
        .max(1.0) as usize;
    let visible = visible.min(tab_count);
    let hidden = tab_count.saturating_sub(visible);
    let final_gaps = (visible.saturating_sub(1) as f32) * tab_gap;
    let tab_width = ((usable - final_gaps) / visible as f32).clamp(min_tab_width, max_tab_width);

    TabBarLayout {
        density: TabDensity::Overflow,
        visible_tabs: visible,
        hidden_tabs: hidden,
        tab_width,
    }
}

/// Computes a compact content-aware tab width from measured title text width.
/// The active tab may claim more room (Chrome/Warp-style) while inactive long
/// titles stay more compact.
pub fn tab_width_for_title_width(title_width: f32, active: bool) -> f32 {
    let measured = if title_width.is_finite() && title_width > 0.0 {
        title_width
    } else {
        0.0
    };
    let max_width = if active {
        TAB_MAX_WIDTH
    } else {
        TAB_INACTIVE_MAX_WIDTH
    };
    (measured + TAB_CHROME_WIDTH).clamp(TAB_MIN_WIDTH, max_width)
}

/// Computes a compact content-aware tab width from title character count and glyph advance.
pub fn tab_natural_width(title_chars: usize, char_advance: f32) -> f32 {
    let advance = if char_advance.is_finite() && char_advance > 0.5 {
        char_advance
    } else {
        7.0
    };
    tab_width_for_title_width(title_chars as f32 * advance, false)
}

/// Fits visible tab widths into `available_width`. When everything fits, each
/// compact content-aware width is preserved; under pressure, only the extra
/// width above `TAB_MIN_WIDTH` is reduced proportionally so longer/active tabs
/// shrink more than short ones (Chrome-style compression).
pub fn fit_tab_widths(
    available_width: f32,
    natural_widths: &[f32],
    reserve_overflow: bool,
) -> Vec<f32> {
    if natural_widths.is_empty() {
        return Vec::new();
    }
    let gaps = natural_widths.len().saturating_sub(1) as f32 * TAB_GAP;
    let overflow = if reserve_overflow {
        TAB_OVERFLOW_BADGE_WIDTH + TAB_GAP
    } else {
        0.0
    };
    let usable = (available_width - gaps - overflow).max(0.0);
    let desired: Vec<f32> = natural_widths
        .iter()
        .map(|width| {
            let finite = if width.is_finite() {
                *width
            } else {
                TAB_MIN_WIDTH
            };
            finite.clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH)
        })
        .collect();
    let desired_sum: f32 = desired.iter().sum();
    if desired_sum <= usable + 0.01 {
        return desired;
    }
    let min_total = desired.len() as f32 * TAB_MIN_WIDTH;
    if usable <= min_total + 0.01 {
        return vec![TAB_MIN_WIDTH; desired.len()];
    }
    let reducible: f32 = desired.iter().map(|width| width - TAB_MIN_WIDTH).sum();
    if reducible <= 0.001 {
        return desired;
    }
    let ratio = ((desired_sum - usable) / reducible).clamp(0.0, 1.0);
    desired
        .iter()
        .map(|width| (width - (width - TAB_MIN_WIDTH) * ratio).max(TAB_MIN_WIDTH))
        .collect()
}

/// Width available for the title text inside a tab of `tab_width`.
pub fn tab_title_available_width(tab_width: f32) -> f32 {
    (tab_width - TAB_CHROME_WIDTH).max(0.0)
}

/// Returns whether a measured title needs ellipsis/tooltip at `tab_width`.
pub fn tab_title_truncated(measured_title_width: f32, tab_width: f32) -> bool {
    measured_title_width > tab_title_available_width(tab_width) + 0.5
}

/// Character budget for a tab title at `tab_width` logical pixels (approx. ellipsis-safe).
pub fn tab_title_char_budget(tab_width: f32) -> usize {
    let usable = (tab_width - 44.0).max(16.0);
    ((usable / 7.0).floor() as usize).max(4)
}

/// Returns whether a live tab drag should swap left (`-1`) or right (`+1`) with a neighbor.
pub fn tab_drag_swap_target(
    pointer_x: f32,
    left_center: Option<f32>,
    right_center: Option<f32>,
) -> Option<i8> {
    if let Some(left) = left_center
        && pointer_x < left
    {
        return Some(-1);
    }
    if let Some(right) = right_center
        && pointer_x > right
    {
        return Some(1);
    }
    None
}

/// Accumulates wheel delta and returns a tab-navigation step (`-1`, `0`, or `+1`).
pub fn tab_wheel_step(accumulated_delta: f32) -> i32 {
    if accumulated_delta >= 1.0 {
        1
    } else if accumulated_delta <= -1.0 {
        -1
    } else {
        0
    }
}

/// Inputs to the completion popup / tooltip placement solver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopupPlacementRequest {
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub anchor_line_height: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub desired_width: f32,
    pub item_count: usize,
    pub item_height: f32,
    pub max_visible_items: usize,
    /// Extra vertical chrome reserved for list padding, footer hints, and borders.
    pub chrome_height: f32,
    pub margin: f32,
}

/// Solved screen-space geometry for a completion popup or overlay menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopupPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub flipped_above: bool,
    pub scrollable: bool,
    pub visible_items: usize,
}

/// Places a popup anchored to the prompt cursor with automatic vertical flip
/// (below vs. above), horizontal & vertical viewport clamping, and scroll budgeting.
pub fn compute_popup_placement(req: PopupPlacementRequest) -> PopupPlacement {
    let margin = req.margin.max(0.0);
    let vp_w = req.viewport_width.max(margin * 2.0 + 40.0);
    let vp_h = req.viewport_height.max(margin * 2.0 + 40.0);

    let max_width = (vp_w - margin * 2.0).max(40.0);
    let width = req.desired_width.clamp(120.0_f32.min(max_width), max_width);

    let x = req
        .anchor_x
        .clamp(margin, (vp_w - margin - width).max(margin));

    let item_h = req.item_height.max(16.0);
    let chrome_h = req.chrome_height.max(0.0);
    let capped_items = req.item_count.min(req.max_visible_items.max(1));
    let desired_h = (capped_items as f32 * item_h + chrome_h).max(item_h + chrome_h);

    let below_top = req.anchor_y + req.anchor_line_height + 2.0;
    let space_below = (vp_h - margin - below_top).max(0.0);
    let space_above = (req.anchor_y - margin - 2.0).max(0.0);

    let flipped_above = space_below < desired_h && space_above > space_below;
    let avail_h = if flipped_above {
        space_above
    } else {
        space_below
    }
    .max(item_h + 8.0);

    let height = desired_h.min(avail_h).min(vp_h - margin * 2.0);
    let visible_items = (((height - chrome_h).max(item_h)) / item_h)
        .floor()
        .max(1.0) as usize;
    let scrollable = req.item_count > visible_items;

    let y = if flipped_above {
        (req.anchor_y - 2.0 - height).clamp(margin, (vp_h - margin - height).max(margin))
    } else {
        below_top.clamp(margin, (vp_h - margin - height).max(margin))
    };

    PopupPlacement {
        x,
        y,
        width,
        height,
        flipped_above,
        scrollable,
        visible_items: visible_items.min(req.item_count.max(1)),
    }
}

/// Computes maximum character budget for block/prompt headers given logical viewport width.
pub fn header_char_budget(viewport_width: f32, cell_width: f32) -> usize {
    let cols = if cell_width > 0.0 {
        (viewport_width / cell_width).floor() as usize
    } else {
        40
    };
    match classify_breakpoint(viewport_width) {
        ViewportBreakpoint::Compact => cols.saturating_sub(14).clamp(10, 32),
        ViewportBreakpoint::Medium => cols.saturating_sub(20).clamp(16, 64),
        ViewportBreakpoint::Expanded => cols.saturating_sub(24).clamp(24, 120),
    }
}

/// Coalesces rapid live resize requests (e.g. during window or split-divider drag)
/// so visual reflow stays instant while PTY `TIOCSWINSZ`/ConPTY ioctls are rate-limited.
#[derive(Debug, Clone)]
pub struct ResizeCoalescer {
    min_interval: Duration,
    last_applied: Option<Instant>,
    last_dims: Option<(usize, usize)>,
    pending: Option<(usize, usize)>,
}

impl ResizeCoalescer {
    /// Creates a new coalescer allowing at most one PTY resize per `min_interval`.
    pub fn new(min_interval: Duration) -> Self {
        Self {
            min_interval,
            last_applied: None,
            last_dims: None,
            pending: None,
        }
    }

    /// Submits a newly computed grid size at timestamp `now`.
    ///
    /// Returns `Some((cols, rows))` immediately when ready to apply to the PTY,
    /// or `None` if coalesced into `pending` for later flush.
    pub fn request(&mut self, cols: usize, rows: usize, now: Instant) -> Option<(usize, usize)> {
        let dims = (cols.max(1), rows.max(1));
        if self.last_dims == Some(dims) && self.pending.is_none() {
            return None;
        }
        let can_emit = self
            .last_applied
            .is_none_or(|prev| now.saturating_duration_since(prev) >= self.min_interval);
        if can_emit {
            self.last_applied = Some(now);
            self.last_dims = Some(dims);
            self.pending = None;
            Some(dims)
        } else {
            self.pending = Some(dims);
            None
        }
    }

    /// Flushes any pending coalesced size once `min_interval` has elapsed (or unconditionally if `force`).
    pub fn flush(&mut self, now: Instant, force: bool) -> Option<(usize, usize)> {
        let pending = self.pending?;
        if force
            || self
                .last_applied
                .is_none_or(|prev| now.saturating_duration_since(prev) >= self.min_interval)
        {
            self.pending = None;
            if self.last_dims == Some(pending) {
                return None;
            }
            self.last_applied = Some(now);
            self.last_dims = Some(pending);
            Some(pending)
        } else {
            None
        }
    }

    /// Returns whether a deferred resize is waiting to be flushed.
    pub const fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// Quiet period after the last observed bounds change before coalesced PTY
/// resize and a single final repaint are applied.
pub const RESIZE_SETTLE_QUIET: Duration = Duration::from_millis(90);

/// Returns `true` once `now` is at least [`RESIZE_SETTLE_QUIET`] after `requested_at`.
pub fn resize_settle_ready(requested_at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(requested_at) >= RESIZE_SETTLE_QUIET
}

/// Scales a previously observed pane/content width from the previous window
/// viewport width to the current one, providing synchronous layout during live
/// resize before GPUI's next prepaint updates exact bounds.
pub fn scale_width_for_viewport(
    last_width: f32,
    last_viewport_width: f32,
    current_viewport_width: f32,
) -> f32 {
    if last_width <= 0.0 {
        return last_width.max(0.0);
    }
    if last_viewport_width <= 0.0 || current_viewport_width <= 0.0 {
        return last_width;
    }
    last_width * (current_viewport_width / last_viewport_width)
}

/// Returns whether a PTY resize should be deferred until the next command
/// submission (prompt hidden behind the Warp block stream).
pub const fn should_defer_pty_resize(editor_active: bool, block_stream_active: bool) -> bool {
    editor_active && block_stream_active
}
