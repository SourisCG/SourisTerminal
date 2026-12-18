use souris_ui::keybindings::{AppAction, KeyStrokeSpec, Keymap};

#[test]
fn key_stroke_normalization_matches_gpui_and_config_spellings() {
    assert_eq!(KeyStrokeSpec::normalize_key("Return"), "enter");
    assert_eq!(KeyStrokeSpec::normalize_key("ESC"), "escape");
    assert_eq!(KeyStrokeSpec::normalize_key(" "), "space");
    assert_eq!(KeyStrokeSpec::normalize_key("C"), "c");
    assert_eq!(
        KeyStrokeSpec::from_parts(true, true, false, "C"),
        KeyStrokeSpec::ctrl_shift("c")
    );
}

#[test]
fn default_keymap_keeps_raw_tui_keys_and_editor_actions_separate() {
    let keymap = Keymap::default();
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl_shift("c"), true),
        Some(AppAction::Copy)
    );
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl_shift("v"), true),
        Some(AppAction::Paste)
    );
    assert_eq!(keymap.resolve(&KeyStrokeSpec::ctrl("space"), true), None);
    assert_eq!(
        keymap.resolve(&KeyStrokeSpec::ctrl("space"), false),
        Some(AppAction::TriggerCompletion)
    );
    assert_eq!(keymap.resolve(&KeyStrokeSpec::ctrl("c"), true), None);
    assert_eq!(keymap.resolve(&KeyStrokeSpec::ctrl("a"), true), None);
    assert_eq!(keymap.resolve(&KeyStrokeSpec::ctrl("a"), false), None);
    assert_eq!(keymap.resolve(&KeyStrokeSpec::ctrl("v"), false), None);
}

#[test]
fn custom_keymap_override_is_respected() {
    let mut keymap = Keymap::default();
    let custom = KeyStrokeSpec::ctrl_shift("j");
    keymap.bindings.push(souris_ui::keybindings::Keybinding {
        action: AppAction::TriggerCompletion,
        stroke: custom.clone(),
        active_in_raw_mode: false,
    });
    assert_eq!(
        keymap.resolve(&custom, false),
        Some(AppAction::TriggerCompletion)
    );
    assert_eq!(keymap.resolve(&custom, true), None);
}
