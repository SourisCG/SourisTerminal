use souris_app::keybindings::{AppAction, KeyStrokeSpec, Keymap};

#[test]
fn default_raw_mode_keybindings_never_conflict_with_standard_tui_ctrl_keys() {
    let keymap = Keymap::default();
    for binding in &keymap.bindings {
        if binding.active_in_raw_mode {
            assert!(
                !binding.stroke.conflicts_with_raw_tui(),
                "raw-mode app shortcut {:?} ({:?}) conflicts with TUI Ctrl keys",
                binding.action,
                binding.stroke
            );
        }
    }
}

#[test]
fn trigger_completion_does_not_intercept_ctrl_space_in_raw_tui_mode() {
    let keymap = Keymap::default();
    let ctrl_space = KeyStrokeSpec::ctrl("space");
    assert_eq!(
        keymap.resolve(&ctrl_space, false),
        Some(AppAction::TriggerCompletion)
    );
    assert_eq!(keymap.resolve(&ctrl_space, true), None);

    // Copy remains available in raw mode via Ctrl+Shift+C.
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl_shift("c"), true),
        Some(AppAction::Copy)
    );
}
