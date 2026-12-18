//! Chrome/Warp-style tab strip geometry, silhouette painting, and animated layout.
//!
//! The pure geometry/interpolation helpers live here so motion and sizing can be
//! covered by headless tests while GPUI element rendering stays in the root view.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Styled, Window, canvas, point, px,
};

/// Height of the top titlebar/tab strip row (logical px); matches `WindowChrome`.
pub const TAB_STRIP_HEIGHT: f32 = 38.0;
/// Height of an individual Chrome-style tab shape (logical px).
pub const TAB_ITEM_HEIGHT: f32 = 34.0;
/// Top offset of a tab so it sits flush on the titlebar's bottom edge.
pub const TAB_ITEM_TOP: f32 = TAB_STRIP_HEIGHT - TAB_ITEM_HEIGHT;
/// Concave foot flare at the bottom corners of a tab shape.
pub const TAB_FOOT: f32 = 6.0;
/// Rounded top corner radius of a tab shape.
pub const TAB_RADIUS: f32 = 10.0;
/// Horizontal padding inside the tab content row.
pub const TAB_CONTENT_PADDING_X: f32 = 9.0;
/// Gap between icon, title, and close slot inside a tab.
pub const TAB_CONTENT_GAP: f32 = 4.0;
/// Width of the favicon/icon slot inside a tab.
pub const TAB_ICON_SIZE: f32 = 14.0;
/// Width of the close button/hit area inside a tab.
pub const TAB_CLOSE_SIZE: f32 = 16.0;
/// Left inset of the accent dot at the start of the tab strip.
pub const TAB_STRIP_INSET_X: f32 = 4.0;
/// Diameter of the accent dot at the start of the tab strip.
pub const TAB_ACCENT_DOT_SIZE: f32 = 8.0;
/// Gap between the strip accent dot and the first tab.
pub const TAB_ACCENT_DOT_GAP: f32 = 6.0;
/// X position where the first tab starts (after the strip accent dot).
pub const TAB_ITEMS_START_X: f32 = TAB_STRIP_INSET_X + TAB_ACCENT_DOT_SIZE + TAB_ACCENT_DOT_GAP;
/// Duration of tab open/close/width/reorder motion.
pub const TAB_MOTION_DURATION: Duration = Duration::from_millis(180);
/// Duration of the closing-tab collapse ghost.
pub const TAB_CLOSE_DURATION: Duration = Duration::from_millis(160);
/// Subtle fade-in for newly created tabs (their geometric width snaps).
pub const TAB_APPEAR_DURATION: Duration = Duration::from_millis(90);

/// Horizontal position and width of a strip item in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripRect {
    pub x: f32,
    pub width: f32,
}

impl StripRect {
    /// Creates a rect at `x` with `width`.
    pub const fn new(x: f32, width: f32) -> Self {
        Self { x, width }
    }

    /// Horizontal center of the rect.
    pub fn center_x(self) -> f32 {
        self.x + self.width * 0.5
    }
}

/// Ease-out cubic progress mapping for Chrome-like tab motion.
pub fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    1.0 - (1.0 - clamped).powi(3)
}

/// Linearly interpolates between two strip rects with progress `t` in `0..=1`.
pub fn lerp_strip_rect(from: StripRect, to: StripRect, t: f32) -> StripRect {
    let t = t.clamp(0.0, 1.0);
    StripRect {
        x: from.x + (to.x - from.x) * t,
        width: from.width + (to.width - from.width) * t,
    }
}

/// Animation state for one strip item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripTransition {
    pub from: StripRect,
    pub to: StripRect,
    pub generation: u64,
    started_at: Instant,
}

impl StripTransition {
    /// Returns the interpolated rect at `now`.
    pub fn rect_at(&self, now: Instant) -> StripRect {
        if self.from == self.to {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.started_at).as_secs_f32();
        let total = TAB_MOTION_DURATION.as_secs_f32().max(f32::EPSILON);
        lerp_strip_rect(self.from, self.to, ease_out_cubic(elapsed / total))
    }
}

/// Animated target layout for tab strip items keyed by stable ids.
#[derive(Debug)]
pub struct AnimatedStrip<K: Eq + Hash + Copy> {
    targets: HashMap<K, StripRect>,
    transitions: HashMap<K, StripTransition>,
    next_generation: u64,
    initialized: bool,
}

impl<K: Eq + Hash + Copy> Default for AnimatedStrip<K> {
    fn default() -> Self {
        Self {
            targets: HashMap::new(),
            transitions: HashMap::new(),
            next_generation: 1,
            initialized: false,
        }
    }
}

impl<K: Eq + Hash + Copy> AnimatedStrip<K> {
    /// Updates the target layout and returns the transition to render for each
    /// key (in the same order as `targets`).
    ///
    /// The first call after creation snaps everything into place. Later calls
    /// animate moved/resized keys from their current visual rect and grow new
    /// keys from zero width.
    pub fn prepare(
        &mut self,
        now: Instant,
        targets: &[(K, StripRect)],
    ) -> Vec<(K, StripTransition)> {
        self.prepare_with_snap(now, targets, |_| false)
    }

    /// Like [`Self::prepare`], but keys matching `snap` apply their new target
    /// immediately without interpolation. This is used while a freshly opened
    /// tab's shell is still settling its title so repeated title/cwd updates do
    /// not cascade animations across the strip.
    pub fn prepare_with_snap<F>(
        &mut self,
        now: Instant,
        targets: &[(K, StripRect)],
        snap: F,
    ) -> Vec<(K, StripTransition)>
    where
        F: Fn(&K) -> bool,
    {
        let first_layout = !self.initialized;
        let active_keys: std::collections::HashSet<K> =
            targets.iter().map(|(key, _)| *key).collect();
        self.targets.retain(|key, _| active_keys.contains(key));
        self.transitions.retain(|key, _| active_keys.contains(key));

        let mut result = Vec::with_capacity(targets.len());
        for &(key, target) in targets {
            let previous_target = self.targets.get(&key).copied();
            let existing = self.transitions.get(&key).copied();
            let snap_key = !first_layout && snap(&key);
            let transition = if snap_key {
                if let Some(previous) = existing {
                    if previous_target == Some(target) && previous.from == previous.to {
                        previous
                    } else {
                        let transition = StripTransition {
                            from: target,
                            to: target,
                            generation: previous.generation,
                            started_at: now,
                        };
                        self.transitions.insert(key, transition);
                        transition
                    }
                } else {
                    let generation = self.alloc_generation();
                    let transition = StripTransition {
                        from: target,
                        to: target,
                        generation,
                        started_at: now,
                    };
                    self.transitions.insert(key, transition);
                    transition
                }
            } else if previous_target == Some(target) {
                match existing {
                    Some(transition) => transition,
                    None => {
                        let generation = self.alloc_generation();
                        let transition = StripTransition {
                            from: target,
                            to: target,
                            generation,
                            started_at: now,
                        };
                        self.transitions.insert(key, transition);
                        transition
                    }
                }
            } else {
                let from = if first_layout {
                    target
                } else if let Some(previous) = previous_target {
                    existing
                        .map(|transition| transition.rect_at(now))
                        .unwrap_or(previous)
                } else {
                    // Newly appearing regular control grows from its left anchor.
                    StripRect::new(target.x, 0.0)
                };
                let generation = self.alloc_generation();
                let transition = StripTransition {
                    from,
                    to: target,
                    generation,
                    started_at: now,
                };
                self.transitions.insert(key, transition);
                transition
            };
            self.targets.insert(key, target);
            result.push((key, transition));
        }
        self.initialized = true;
        result
    }

    /// Returns the current target rect for `key`, if present.
    pub fn target_rect(&self, key: &K) -> Option<StripRect> {
        self.targets.get(key).copied()
    }

    /// Returns the visual rect at `now` (interpolating an in-flight motion).
    pub fn rect_at(&self, key: &K, now: Instant) -> Option<StripRect> {
        self.transitions
            .get(key)
            .map(|transition| transition.rect_at(now))
            .or_else(|| self.targets.get(key).copied())
    }

    fn alloc_generation(&mut self) -> u64 {
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1);
        generation
    }
}

/// Paints a Chrome/Warp-style tab silhouette into `bounds` with concave bottom
/// feet and rounded top corners.
pub fn paint_chrome_tab(window: &mut Window, bounds: Bounds<Pixels>, color: Hsla) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0.5 || height <= 0.5 {
        return;
    }
    let foot = TAB_FOOT.min(width * 0.25).min(height * 0.3);
    let radius = TAB_RADIUS
        .min((width - foot * 2.60).max(0.0) * 0.5)
        .min(height * 0.5);
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    let right = x + width;
    let bottom = y + height;
    let left_side = x + foot;
    let right_side = right - foot;
    let top_radius = y + radius;

    let mut path = PathBuilder::fill();
    path.move_to(point(px(x), px(bottom)));
    path.curve_to(
        point(px(left_side), px(bottom - foot)),
        point(px(left_side), px(bottom)),
    );
    path.line_to(point(px(left_side), px(top_radius)));
    path.curve_to(
        point(px(left_side + radius), px(y)),
        point(px(left_side), px(y)),
    );
    path.line_to(point(px(right_side - radius), px(y)));
    path.curve_to(
        point(px(right_side), px(top_radius)),
        point(px(right_side), px(y)),
    );
    path.line_to(point(px(right_side), px(bottom - foot)));
    path.curve_to(
        point(px(right), px(bottom)),
        point(px(right_side), px(bottom)),
    );
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Builds an absolutely positioned full-size canvas painting a tab silhouette in `color`.
pub fn tab_silhouette_background(color: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint_chrome_tab(window, bounds, color),
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// Returns the visible slot index (`0..=other_count`) where a dragged tab should
/// be inserted for `pointer_x` given the horizontal centers of the other visible tabs.
pub fn tab_drag_insertion_index(pointer_x: f32, other_centers: &[f32]) -> usize {
    other_centers
        .iter()
        .filter(|&&center| pointer_x > center)
        .count()
}
