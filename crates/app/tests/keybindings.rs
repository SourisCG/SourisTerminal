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

#[test]
fn warp_style_search_and_palette_shortcuts_stay_out_of_raw_tui_mode() {
    let keymap = Keymap::default();
    for stroke in [
        KeyStrokeSpec::ctrl("f"),
        KeyStrokeSpec::ctrl("r"),
        KeyStrokeSpec::ctrl_shift("p"),
        KeyStrokeSpec::ctrl_shift("k"),
    ] {
        assert!(
            keymap.resolve(&stroke, false).is_some(),
            "missing {stroke:?}"
        );
        assert_eq!(
            keymap.resolve(&stroke, true),
            None,
            "raw mode leaked {stroke:?}"
        );
    }
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl("f"), false),
        Some(AppAction::FindBlocks)
    );
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl("r"), false),
        Some(AppAction::HistorySearch)
    );
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl_shift("p"), false),
        Some(AppAction::CommandPalette)
    );
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl_shift("k"), false),
        Some(AppAction::ClearBlocks)
    );
}
