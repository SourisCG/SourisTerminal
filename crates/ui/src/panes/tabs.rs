//! Multi-tab state model hosting recursive [`SplitNode`] pane trees.

use crate::panes::splits::{PaneId, SplitAxis, SplitNode};

/// Unique tab identifier within a SourisTerminal window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// Single terminal tab owning a recursive split tree and active focused pane.
#[derive(Debug, Clone)]
pub struct TabState {
    pub id: TabId,
    pub custom_title: Option<String>,
    pub root: SplitNode,
    pub active_pane: PaneId,
}

impl TabState {
    /// Creates a new tab with one initial leaf pane.
    pub fn new(id: TabId, pane: PaneId) -> Self {
        Self {
            id,
            custom_title: None,
            root: SplitNode::Leaf(pane),
            active_pane: pane,
        }
    }

    /// Splits the currently active pane along `axis` and focuses `new_pane`.
    pub fn split_active(&mut self, axis: SplitAxis, new_pane: PaneId) -> bool {
        if self.root.split_pane(self.active_pane, axis, new_pane) {
            self.active_pane = new_pane;
            true
        } else {
            false
        }
    }

    /// Closes a specific pane in this tab, returning `true` when removed.
    ///
    /// When the closed pane was active, focus moves to the sibling replacement.
    pub fn close_pane(&mut self, target: PaneId) -> bool {
        if self.root.is_leaf() || !self.root.contains(target) {
            return false;
        }
        let was_active = self.active_pane == target;
        let Some(replacement) = self.root.remove_pane(target) else {
            return false;
        };
        if was_active {
            self.active_pane = replacement;
        }
        true
    }

    /// Closes the active pane, returning `true` if the tab still has remaining panes
    /// or `false` if this was the last pane in the tab.
    pub fn close_active_pane(&mut self) -> bool {
        if let Some(next_focus) = self.root.remove_pane(self.active_pane) {
            self.active_pane = next_focus;
            true
        } else {
            false
        }
    }
}

/// Manages open tabs and pane/tab identifier allocation for a window.
#[derive(Debug, Clone)]
pub struct TabManager {
    tabs: Vec<TabState>,
    active_index: usize,
    next_tab_id: u64,
    next_pane_id: u64,
}

impl TabManager {
    /// Initializes a window with one tab and one pane (`PaneId(1)`).
    pub fn new() -> (Self, TabId, PaneId) {
        let tab_id = TabId(1);
        let pane_id = PaneId(1);
        let mgr = Self {
            tabs: vec![TabState::new(tab_id, pane_id)],
            active_index: 0,
            next_tab_id: 2,
            next_pane_id: 2,
        };
        (mgr, tab_id, pane_id)
    }

    /// Allocates and appends a new tab with one initial pane, activating it.
    pub fn add_tab(&mut self) -> (TabId, PaneId) {
        let tab_id = TabId(self.next_tab_id);
        self.next_tab_id += 1;
        let pane_id = PaneId(self.next_pane_id);
        self.next_pane_id += 1;
        self.tabs.push(TabState::new(tab_id, pane_id));
        self.active_index = self.tabs.len() - 1;
        (tab_id, pane_id)
    }

    /// Splits the active pane in the active tab, returning the newly allocated [`PaneId`].
    pub fn split_active(&mut self, axis: SplitAxis) -> Option<PaneId> {
        let new_pane = PaneId(self.next_pane_id);
        let tab = self.tabs.get_mut(self.active_index)?;
        if tab.split_active(axis, new_pane) {
            self.next_pane_id += 1;
            Some(new_pane)
        } else {
            None
        }
    }

    /// Closes the active pane (or its tab if it was the sole pane in that tab).
    ///
    /// Returns the removed [`PaneId`] if closed, or `None` if refusing to close the
    /// final remaining pane of the final tab.
    pub fn close_active_pane(&mut self) -> Option<PaneId> {
        let tab = self.tabs.get_mut(self.active_index)?;
        let closed_pane = tab.active_pane;
        if tab.close_active_pane() {
            return Some(closed_pane);
        }
        if self.tabs.len() <= 1 {
            return None;
        }
        self.tabs.remove(self.active_index);
        if self.active_index >= self.tabs.len() {
            self.active_index = self.tabs.len() - 1;
        }
        Some(closed_pane)
    }

    /// Closes a specific pane in any tab (used by per-pane close buttons).
    ///
    /// Refuses to close the last remaining pane of a tab.
    pub fn close_pane(&mut self, target: PaneId) -> Option<PaneId> {
        let tab = self.tabs.iter_mut().find(|tab| tab.root.contains(target))?;
        tab.close_pane(target).then_some(target)
    }

    /// Closes tab at `index`, returning all [`PaneId`]s owned by that tab if removed.
    pub fn close_tab(&mut self, index: usize) -> Option<Vec<PaneId>> {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(index);
        if self.active_index >= self.tabs.len() {
            self.active_index = self.tabs.len() - 1;
        }
        Some(removed.root.pane_ids())
    }

    /// Renames tab at `index`, clearing the manual title when `title` is `None`.
    pub fn rename_tab(&mut self, index: usize, title: Option<String>) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };
        tab.custom_title = title;
        true
    }

    /// Moves the tab at `from` to position `to`, preserving the active tab identity.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let active_id = self.tabs.get(self.active_index).map(|tab| tab.id);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(active_id) = active_id
            && let Some(index) = self.tabs.iter().position(|tab| tab.id == active_id)
        {
            self.active_index = index;
        }
        true
    }

    /// Moves the tab at `index` to the front and activates it.
    ///
    /// Used when selecting an overflowed tab so it becomes the first visible tab.
    pub fn promote_tab_to_front(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        let tab = self.tabs.remove(index);
        self.tabs.insert(0, tab);
        self.active_index = 0;
        true
    }

    /// Selects tab at `index`.
    pub fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_index = index;
        }
    }

    /// Returns all open tabs.
    pub fn tabs(&self) -> &[TabState] {
        &self.tabs
    }

    /// Returns the index of the active tab.
    pub const fn active_index(&self) -> usize {
        self.active_index
    }

    /// Returns a reference to the active tab.
    pub fn active_tab(&self) -> &TabState {
        &self.tabs[self.active_index]
    }

    /// Returns a mutable reference to the active tab.
    pub fn active_tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.active_index]
    }

    /// Returns the active [`PaneId`] in the active tab.
    pub fn active_pane(&self) -> PaneId {
        self.active_tab().active_pane
    }
}

/// Returns the inclusive-start/exclusive-end tab window for `visible` slots.
pub fn visible_tab_window(total: usize, active: usize, visible: usize) -> (usize, usize) {
    let total = total.max(1);
    let visible = visible.clamp(1, total);
    let active = active.min(total - 1);
    let start = if active >= visible {
        active + 1 - visible
    } else {
        0
    };
    (start, (start + visible).min(total))
}

/// Returns terminal tab indices hidden outside the visible window.
pub fn hidden_tab_indices(total: usize, active: usize, visible: usize) -> Vec<usize> {
    let (start, end) = visible_tab_window(total, active, visible);
    (0..total)
        .filter(|index| *index < start || *index >= end)
        .collect()
}
