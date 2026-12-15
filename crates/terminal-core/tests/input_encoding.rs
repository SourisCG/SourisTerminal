use souris_terminal_core::engine::TerminalModesSnapshot;
use souris_terminal_core::input::key::{
    KeyCode, KeyEventKind, KeyInput, Modifiers, encode_focus_event, encode_key, kitty_flags,
};

#[test]
fn legacy_keys_and_application_cursor_keypad_modes() {
    let normal = TerminalModesSnapshot::default();
    assert_eq!(
        encode_key(&KeyInput::press(KeyCode::Up, Modifiers::default()), normal),
        Some(b"\x1b[A".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Up,
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                }
            ),
            normal
        ),
        Some(b"\x1b[1;5A".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Char('c'),
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                }
            ),
            normal
        ),
        Some(vec![0x03])
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Tab,
                Modifiers {
                    shift: true,
                    ..Modifiers::default()
                }
            ),
            normal
        ),
        Some(b"\x1b[Z".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(KeyCode::F(1), Modifiers::default()),
            normal
        ),
        Some(b"\x1bOP".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(KeyCode::F(5), Modifiers::default()),
            normal
        ),
        Some(b"\x1b[15~".to_vec())
    );

    // Application cursor & application keypad modes.
    let app = TerminalModesSnapshot {
        app_cursor: true,
        app_keypad: true,
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_key(&KeyInput::press(KeyCode::Up, Modifiers::default()), app),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        encode_key(&KeyInput::press(KeyCode::Home, Modifiers::default()), app),
        Some(b"\x1bOH".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(KeyCode::KeypadDigit(5), Modifiers::default()),
            app
        ),
        Some(b"\x1bOu".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(KeyCode::KeypadEnter, Modifiers::default()),
            app
        ),
        Some(b"\x1bOM".to_vec())
    );
}

#[test]
fn modify_other_keys_levels_one_and_two() {
    let level1 = TerminalModesSnapshot {
        modify_other_keys: Some(1),
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Enter,
                Modifiers {
                    shift: true,
                    ..Modifiers::default()
                }
            ),
            level1
        ),
        Some(b"\x1b[27;2;13~".to_vec())
    );

    let level2 = TerminalModesSnapshot {
        modify_other_keys: Some(2),
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Char('i'),
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                }
            ),
            level2
        ),
        Some(b"\x1b[27;5;105~".to_vec())
    );
}

#[test]
fn kitty_keyboard_all_flags_press_repeat_release_alternate_and_text() {
    // Disambiguate escape codes (flag 1).
    let disambig = TerminalModesSnapshot {
        kitty_keyboard_flags: kitty_flags::DISAMBIGUATE,
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_key(
            &KeyInput::press(KeyCode::Escape, Modifiers::default()),
            disambig
        ),
        Some(b"\x1b[27u".to_vec())
    );
    assert_eq!(
        encode_key(
            &KeyInput::press(
                KeyCode::Char('a'),
                Modifiers {
                    ctrl: true,
                    ..Modifiers::default()
                }
            ),
            disambig
        ),
        Some(b"\x1b[97;5u".to_vec())
    );
    // Release ignored when REPORT_EVENT_TYPES is not set.
    let release_a = KeyInput {
        code: KeyCode::Char('a'),
        modifiers: Modifiers::default(),
        kind: KeyEventKind::Release,
        text: None,
        shifted_key: None,
        base_key: None,
    };
    assert_eq!(encode_key(&release_a, disambig), None);

    // All 5 flags active: disambiguate + event types + alternate keys + all keys + associated text.
    let full_kitty = TerminalModesSnapshot {
        kitty_keyboard_flags: kitty_flags::DISAMBIGUATE
            | kitty_flags::REPORT_EVENT_TYPES
            | kitty_flags::REPORT_ALTERNATE_KEYS
            | kitty_flags::REPORT_ALL_KEYS
            | kitty_flags::REPORT_ASSOCIATED_TEXT,
        ..TerminalModesSnapshot::default()
    };

    let shifted_press = KeyInput {
        code: KeyCode::Char('a'),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        kind: KeyEventKind::Press,
        text: Some("A".to_owned()),
        shifted_key: Some('A'),
        base_key: Some('a'),
    };
    assert_eq!(
        encode_key(&shifted_press, full_kitty),
        Some(b"\x1b[97:65:97;2;65u".to_vec())
    );

    let repeat_up = KeyInput {
        code: KeyCode::Up,
        modifiers: Modifiers::default(),
        kind: KeyEventKind::Repeat,
        text: None,
        shifted_key: None,
        base_key: None,
    };
    assert_eq!(
        encode_key(&repeat_up, full_kitty),
        Some(b"\x1b[1;1:2A".to_vec())
    );

    // Release event produces `:3` and omits associated text per Kitty spec.
    assert_eq!(
        encode_key(&release_a, full_kitty),
        Some(b"\x1b[97;1:3u".to_vec())
    );
}

#[test]
fn focus_events_only_emit_when_decset_1004_is_active() {
    assert_eq!(encode_focus_event(true, false), None);
    assert_eq!(encode_focus_event(true, true), Some(b"\x1b[I".to_vec()));
    assert_eq!(encode_focus_event(false, true), Some(b"\x1b[O".to_vec()));
}
