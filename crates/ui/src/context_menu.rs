//! Right-click context menu model for composer input, stream selections, and blocks.

use souris_terminal_core::blocks::BlockId;

/// Surface where the context menu was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuTarget {
    /// Prompt composer input (supports editing and select-all).
    Composer,
    /// Block stream selection spanning outputs/commands (copy only).
    Stream,
    /// A specific command block in the stream.
    Block(BlockId),
}

/// Available context menu commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
    CopyCommand,
    CopyOutput,
    CopyBlock,
    Rerun,
    ToggleCollapse,
    ToggleBookmark,
}

/// Returns the ordered context menu entries for `target`.
pub const fn items_for_target(target: ContextMenuTarget) -> &'static [ContextMenuAction] {
    match target {
        ContextMenuTarget::Composer => &[
            ContextMenuAction::Cut,
            ContextMenuAction::Copy,
            ContextMenuAction::Paste,
            ContextMenuAction::SelectAll,
        ],
        ContextMenuTarget::Stream => &[ContextMenuAction::Copy],
        ContextMenuTarget::Block(_) => &[
            ContextMenuAction::CopyCommand,
            ContextMenuAction::CopyOutput,
            ContextMenuAction::CopyBlock,
            ContextMenuAction::Rerun,
            ContextMenuAction::ToggleCollapse,
            ContextMenuAction::ToggleBookmark,
        ],
    }
}
