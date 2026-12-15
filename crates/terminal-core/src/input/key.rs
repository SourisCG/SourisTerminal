//! Keyboard encoding (legacy VT, application cursor/keypad, modifyOtherKeys, Kitty protocol).
//!
//! Full protocol matrix is implemented in Phase 2; Phase 1 exposes the core types.

/// Logical keyboard modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub super_key: bool,
}

/// Key event transition type (used by Kitty keyboard `REPORT_EVENT_TYPES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyEventKind {
    #[default]
    Press,
    Repeat,
    Release,
}

/// Encodes a focus gain/loss notification when DECSET 1004 is enabled.
pub fn encode_focus_event(focused: bool, focus_mode_enabled: bool) -> Option<Vec<u8>> {
    if !focus_mode_enabled {
        return None;
    }
    Some(if focused {
        b"\x1b[I".to_vec()
    } else {
        b"\x1b[O".to_vec()
    })
}
