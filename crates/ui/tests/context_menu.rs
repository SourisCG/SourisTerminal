use souris_ui::context_menu::{ContextMenuAction, ContextMenuTarget, items_for_target};

#[test]
fn context_menu_entries_match_surface_capabilities() {
    assert_eq!(
        items_for_target(ContextMenuTarget::Composer),
        &[
            ContextMenuAction::Cut,
            ContextMenuAction::Copy,
            ContextMenuAction::Paste,
            ContextMenuAction::SelectAll,
        ]
    );
    assert_eq!(
        items_for_target(ContextMenuTarget::Stream),
        &[ContextMenuAction::Copy]
    );
    assert_eq!(
        items_for_target(ContextMenuTarget::Block(
            souris_terminal_core::blocks::BlockId(1)
        )),
        &[
            ContextMenuAction::CopyCommand,
            ContextMenuAction::CopyOutput,
            ContextMenuAction::CopyBlock,
            ContextMenuAction::Rerun,
            ContextMenuAction::ToggleCollapse,
            ContextMenuAction::ToggleBookmark,
        ]
    );
}
