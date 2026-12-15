//! Bounded local undo/redo snapshot stack for the prompt line editor.

/// Captured editor state saved for undo/redo transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditSnapshot {
    pub text: String,
    pub cursor: usize,
}

/// Local undo/redo stack with bounded history capacity.
#[derive(Debug, Clone)]
pub struct UndoStack {
    undo: Vec<EditSnapshot>,
    redo: Vec<EditSnapshot>,
    max_entries: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(256)
    }
}

impl UndoStack {
    /// Creates an undo/redo stack retaining at most `max_entries` snapshots.
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    /// Records the pre-mutation state and clears the redo stack.
    pub fn push(&mut self, snapshot: EditSnapshot) {
        if self.undo.last().is_some_and(|prev| prev == &snapshot) {
            return;
        }
        self.undo.push(snapshot);
        if self.undo.len() > self.max_entries {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Pops the previous snapshot for undo, pushing `current` onto redo.
    pub fn undo(&mut self, current: EditSnapshot) -> Option<EditSnapshot> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }

    /// Pops the next snapshot for redo, pushing `current` onto undo.
    pub fn redo(&mut self, current: EditSnapshot) -> Option<EditSnapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }

    /// Clears both undo and redo stacks.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// Returns whether an undo step is available.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Returns whether a redo step is available.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
