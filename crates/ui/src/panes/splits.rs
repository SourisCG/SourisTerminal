//! Recursive horizontal/vertical split pane tree with enforced minimum pane bounds.

/// Unique identifier for a terminal pane inside a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PaneId(pub u64);

/// Direction of a pane split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Side-by-side panes (left | right).
    Horizontal,
    /// Stacked panes (top / bottom).
    Vertical,
}

/// Path step selecting the first or second child of a split node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplitStep {
    First,
    Second,
}

/// Minimum allowed logical pane width/height so panes never collapse to unusable slivers.
pub const MIN_PANE_WIDTH: f32 = 160.0;
pub const MIN_PANE_HEIGHT: f32 = 96.0;
/// Logical thickness of a split divider handle.
pub const SPLIT_DIVIDER_PX: f32 = 6.0;
/// Minimum fraction of a split allocated to its first child.
pub const MIN_SPLIT_RATIO: f32 = 0.15;
/// Maximum fraction of a split allocated to its first child.
pub const MAX_SPLIT_RATIO: f32 = 0.85;

/// Logical 2D rectangle used for headless split-tree layout geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Maps a pointer position inside a split container to a clamped split ratio for `axis`.
pub fn split_ratio_from_pointer(
    axis: SplitAxis,
    bounds: LayoutRect,
    pointer_x: f32,
    pointer_y: f32,
) -> f32 {
    let (usable, position) = match axis {
        SplitAxis::Horizontal => (
            (bounds.width - SPLIT_DIVIDER_PX).max(1.0),
            pointer_x - bounds.x - SPLIT_DIVIDER_PX * 0.5,
        ),
        SplitAxis::Vertical => (
            (bounds.height - SPLIT_DIVIDER_PX).max(1.0),
            pointer_y - bounds.y - SPLIT_DIVIDER_PX * 0.5,
        ),
    };
    let ratio = position / usable;
    if ratio.is_finite() {
        ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO)
    } else {
        0.5
    }
}

/// Recursive binary split tree.
#[derive(Debug, Clone, PartialEq)]
pub enum SplitNode {
    Leaf(PaneId),
    Split {
        axis: SplitAxis,
        /// Fraction allocated to `first` child in `0.1..=0.9`.
        ratio: f32,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    /// Splits the leaf matching `target` along `axis`, creating `new_pane` as the second child.
    ///
    /// Returns `true` if `target` was found and split.
    pub fn split_pane(&mut self, target: PaneId, axis: SplitAxis, new_pane: PaneId) -> bool {
        match self {
            Self::Leaf(id) if *id == target => {
                *self = Self::Split {
                    axis,
                    ratio: 0.5,
                    first: Box::new(Self::Leaf(target)),
                    second: Box::new(Self::Leaf(new_pane)),
                };
                true
            }
            Self::Leaf(_) => false,
            Self::Split { first, second, .. } => {
                first.split_pane(target, axis, new_pane)
                    || second.split_pane(target, axis, new_pane)
            }
        }
    }

    /// Removes `target` from the tree, collapsing its parent split into the remaining sibling.
    ///
    /// Returns `Some(replacement_focus)` if removed (or `None` if `target` is the sole root leaf).
    pub fn remove_pane(&mut self, target: PaneId) -> Option<PaneId> {
        match self {
            Self::Leaf(_) => None,
            Self::Split { first, second, .. } => {
                if matches!(**first, Self::Leaf(id) if id == target) {
                    let replacement = second.first_pane();
                    let kept = std::mem::replace(second.as_mut(), Self::Leaf(PaneId(0)));
                    *self = kept;
                    return Some(replacement);
                }
                if matches!(**second, Self::Leaf(id) if id == target) {
                    let replacement = first.first_pane();
                    let kept = std::mem::replace(first.as_mut(), Self::Leaf(PaneId(0)));
                    *self = kept;
                    return Some(replacement);
                }
                first
                    .remove_pane(target)
                    .or_else(|| second.remove_pane(target))
            }
        }
    }

    /// Adjusts the split ratio of the split node directly containing `target` by `delta`,
    /// clamping within `[0.15, 0.85]` so both panes remain usable.
    pub fn adjust_ratio_for(&mut self, target: PaneId, delta: f32) -> bool {
        match self {
            Self::Leaf(_) => false,
            Self::Split {
                ratio,
                first,
                second,
                ..
            } => {
                if first.contains(target) && first.is_leaf()
                    || second.contains(target) && second.is_leaf()
                {
                    *ratio = (*ratio + delta).clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                    return true;
                }
                first.adjust_ratio_for(target, delta) || second.adjust_ratio_for(target, delta)
            }
        }
    }

    /// Returns the split node addressed by `path` (empty path = root).
    pub fn node_at_path(&self, path: &[SplitStep]) -> Option<&SplitNode> {
        let Some((first_step, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Self::Split { first, second, .. } => match first_step {
                SplitStep::First => first.node_at_path(rest),
                SplitStep::Second => second.node_at_path(rest),
            },
            Self::Leaf(_) => None,
        }
    }

    /// Returns the mutable split node addressed by `path` (empty path = root).
    pub fn node_at_path_mut(&mut self, path: &[SplitStep]) -> Option<&mut SplitNode> {
        let Some((first_step, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Self::Split { first, second, .. } => match first_step {
                SplitStep::First => first.node_at_path_mut(rest),
                SplitStep::Second => second.node_at_path_mut(rest),
            },
            Self::Leaf(_) => None,
        }
    }

    /// Returns the ratio of the split node addressed by `path`.
    pub fn ratio_at_path(&self, path: &[SplitStep]) -> Option<f32> {
        match self.node_at_path(path)? {
            Self::Split { ratio, .. } => Some(*ratio),
            Self::Leaf(_) => None,
        }
    }

    /// Sets the ratio of the split node addressed by `path`, clamped to `[0.15, 0.85]`.
    pub fn set_ratio_at_path(&mut self, path: &[SplitStep], ratio: f32) -> bool {
        if !ratio.is_finite() {
            return false;
        }
        let Some(node) = self.node_at_path_mut(path) else {
            return false;
        };
        match node {
            Self::Split { ratio: current, .. } => {
                *current = ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                true
            }
            Self::Leaf(_) => false,
        }
    }

    /// Resets the split node addressed by `path` to an even 50/50 ratio.
    pub fn reset_ratio_at_path(&mut self, path: &[SplitStep]) -> bool {
        self.set_ratio_at_path(path, 0.5)
    }

    /// Returns `true` if this node is a leaf.
    pub const fn is_leaf(&self) -> bool {
        matches!(self, Self::Leaf(_))
    }

    /// Returns `true` if `target` exists anywhere in this subtree.
    pub fn contains(&self, target: PaneId) -> bool {
        match self {
            Self::Leaf(id) => *id == target,
            Self::Split { first, second, .. } => first.contains(target) || second.contains(target),
        }
    }

    /// Returns the leftmost/topmost leaf [`PaneId`] in this subtree.
    pub fn first_pane(&self) -> PaneId {
        match self {
            Self::Leaf(id) => *id,
            Self::Split { first, .. } => first.first_pane(),
        }
    }

    /// Collects all leaf [`PaneId`]s in deterministic pre-order.
    pub fn pane_ids(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_panes(&mut out);
        out
    }

    fn collect_panes(&self, out: &mut Vec<PaneId>) {
        match self {
            Self::Leaf(id) => out.push(*id),
            Self::Split { first, second, .. } => {
                first.collect_panes(out);
                second.collect_panes(out);
            }
        }
    }

    /// Computes exact non-overlapping [`LayoutRect`] bounds for every leaf pane,
    /// respecting [`MIN_PANE_WIDTH`] and [`MIN_PANE_HEIGHT`] whenever space permits.
    pub fn compute_rects(&self, bounds: LayoutRect) -> Vec<(PaneId, LayoutRect)> {
        let mut out = Vec::new();
        self.compute_rects_inner(bounds, &mut out);
        out
    }

    fn compute_rects_inner(&self, bounds: LayoutRect, out: &mut Vec<(PaneId, LayoutRect)>) {
        match self {
            Self::Leaf(id) => out.push((*id, bounds)),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => match axis {
                SplitAxis::Horizontal => {
                    let usable = (bounds.width - SPLIT_DIVIDER_PX).max(2.0);
                    let raw_first = usable * ratio.clamp(0.1, 0.9);
                    let first_w = if usable >= MIN_PANE_WIDTH * 2.0 {
                        raw_first.clamp(MIN_PANE_WIDTH, usable - MIN_PANE_WIDTH)
                    } else {
                        (usable * 0.5).max(1.0)
                    };
                    let second_w = (usable - first_w).max(1.0);
                    first.compute_rects_inner(
                        LayoutRect {
                            x: bounds.x,
                            y: bounds.y,
                            width: first_w,
                            height: bounds.height,
                        },
                        out,
                    );
                    second.compute_rects_inner(
                        LayoutRect {
                            x: bounds.x + first_w + SPLIT_DIVIDER_PX,
                            y: bounds.y,
                            width: second_w,
                            height: bounds.height,
                        },
                        out,
                    );
                }
                SplitAxis::Vertical => {
                    let usable = (bounds.height - SPLIT_DIVIDER_PX).max(2.0);
                    let raw_first = usable * ratio.clamp(0.1, 0.9);
                    let first_h = if usable >= MIN_PANE_HEIGHT * 2.0 {
                        raw_first.clamp(MIN_PANE_HEIGHT, usable - MIN_PANE_HEIGHT)
                    } else {
                        (usable * 0.5).max(1.0)
                    };
                    let second_h = (usable - first_h).max(1.0);
                    first.compute_rects_inner(
                        LayoutRect {
                            x: bounds.x,
                            y: bounds.y,
                            width: bounds.width,
                            height: first_h,
                        },
                        out,
                    );
                    second.compute_rects_inner(
                        LayoutRect {
                            x: bounds.x,
                            y: bounds.y + first_h + SPLIT_DIVIDER_PX,
                            width: bounds.width,
                            height: second_h,
                        },
                        out,
                    );
                }
            },
        }
    }
}
