//! Bridge converting GPUI keyboard and mouse events into `terminal-core` input types.

use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers as GpuiModifiers, MouseButton as GpuiMouseButton,
};
use souris_terminal_core::input::key::{KeyCode, KeyEventKind, KeyInput, Modifiers};
use souris_terminal_core::input::mouse::MouseButton;

/// Converts GPUI modifier flags into `terminal-core` [`Modifiers`].
pub fn convert_modifiers(mods: GpuiModifiers) -> Modifiers {
    Modifiers {
        shift: mods.shift,
        alt: mods.alt,
        ctrl: mods.control,
        super_key: mods.platform,
    }
}

/// Converts a GPUI `MouseButton` into `terminal-core` [`MouseButton`].
pub fn convert_mouse_button(button: GpuiMouseButton) -> MouseButton {
    match button {
        GpuiMouseButton::Left => MouseButton::Left,
        GpuiMouseButton::Middle => MouseButton::Middle,
        GpuiMouseButton::Right => MouseButton::Right,
        _ => MouseButton::None,
    }
}

/// Converts a GPUI `KeyDownEvent` into a `terminal-core` [`KeyInput`].
pub fn key_down_to_input(event: &KeyDownEvent) -> Option<KeyInput> {
    let kind = if event.is_held {
        KeyEventKind::Repeat
    } else {
        KeyEventKind::Press
    };
    keystroke_to_input(&event.keystroke, kind)
}

/// Converts a GPUI `KeyUpEvent` into a `terminal-core` [`KeyInput`].
pub fn key_up_to_input(event: &KeyUpEvent) -> Option<KeyInput> {
    keystroke_to_input(&event.keystroke, KeyEventKind::Release)
}

/// Converts a GPUI `Keystroke` + [`KeyEventKind`] into [`KeyInput`].
pub fn keystroke_to_input(stroke: &Keystroke, kind: KeyEventKind) -> Option<KeyInput> {
    let modifiers = convert_modifiers(stroke.modifiers);
    let code = parse_gpui_key(&stroke.key, stroke.key_char.as_deref())?;
    let text = stroke.key_char.clone().or_else(|| match code {
        KeyCode::Char(c) if !modifiers.ctrl && !modifiers.alt && !modifiers.super_key => {
            Some(c.to_string())
        }
        _ => None,
    });
    let shifted_key = if modifiers.shift {
        text.as_deref().and_then(|s| s.chars().next())
    } else {
        None
    };
    let base_key = stroke
        .key
        .chars()
        .next()
        .filter(|_| stroke.key.chars().count() == 1);

    Some(KeyInput {
        code,
        modifiers,
        kind,
        text,
        shifted_key,
        base_key,
    })
}

fn parse_gpui_key(key: &str, key_char: Option<&str>) -> Option<KeyCode> {
    match key {
        "enter" | "return" => Some(KeyCode::Enter),
        "tab" => Some(KeyCode::Tab),
        "backspace" => Some(KeyCode::Backspace),
        "escape" => Some(KeyCode::Escape),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" => Some(KeyCode::PageUp),
        "pagedown" => Some(KeyCode::PageDown),
        "insert" => Some(KeyCode::Insert),
        "delete" => Some(KeyCode::Delete),
        "space" => Some(KeyCode::Char(' ')),
        "f1" => Some(KeyCode::F(1)),
        "f2" => Some(KeyCode::F(2)),
        "f3" => Some(KeyCode::F(3)),
        "f4" => Some(KeyCode::F(4)),
        "f5" => Some(KeyCode::F(5)),
        "f6" => Some(KeyCode::F(6)),
        "f7" => Some(KeyCode::F(7)),
        "f8" => Some(KeyCode::F(8)),
        "f9" => Some(KeyCode::F(9)),
        "f10" => Some(KeyCode::F(10)),
        "f11" => Some(KeyCode::F(11)),
        "f12" => Some(KeyCode::F(12)),
        _ => {
            if let Some(ch) = key_char.and_then(|s| s.chars().next())
                && key_char.is_some_and(|s| s.chars().count() == 1)
            {
                return Some(KeyCode::Char(ch));
            }
            let mut chars = key.chars();
            let first = chars.next()?;
            if chars.next().is_none() {
                Some(KeyCode::Char(first))
            } else {
                None
            }
        }
    }
}
