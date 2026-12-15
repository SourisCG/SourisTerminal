//! Complete terminal mouse reporting encoder (X10/1000/1002/1003/1005/1006 + wheel).

use crate::engine::snapshot::TerminalModesSnapshot;
use crate::input::key::Modifiers;

/// Mouse buttons recognized by terminal reporting protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    None,
}

/// Mouse action kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEventKind {
    Press,
    Release,
    Drag,
    Motion,
}

/// Mouse input event positioned in zero-based terminal grid coordinates `(col, row)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseInput {
    pub button: MouseButton,
    pub kind: MouseEventKind,
    pub col: usize,
    pub row: usize,
    pub modifiers: Modifiers,
}

/// Returns `true` when any mouse reporting mode is currently enabled by the active TUI.
pub const fn mouse_reporting_active(modes: TerminalModesSnapshot) -> bool {
    modes.mouse_report_click || modes.mouse_drag || modes.mouse_motion
}

/// Encodes a [`MouseInput`] into terminal escape bytes according to `modes`.
///
/// Supports:
/// - Mode 1000 (click + release + wheel)
/// - Mode 1002 (click + release + drag + wheel)
/// - Mode 1003 (any motion)
/// - Mode 1006 SGR extended coordinates (`CSI < Cb ; Cx ; Cy M/m`)
/// - Mode 1005 UTF-8 extended coordinates (`CSI M Cb Cx Cy` UTF-8 encoded)
/// - Legacy X10 / X11 byte encoding (`CSI M Cb Cx Cy`)
pub fn encode_mouse(event: MouseInput, modes: TerminalModesSnapshot) -> Option<Vec<u8>> {
    if !mouse_reporting_active(modes) {
        return None;
    }

    match event.kind {
        MouseEventKind::Motion if !modes.mouse_motion => return None,
        MouseEventKind::Drag if !(modes.mouse_drag || modes.mouse_motion) => return None,
        _ => {}
    }

    let mut cb: u8 = match (event.button, event.kind) {
        (MouseButton::WheelUp, _) => 64,
        (MouseButton::WheelDown, _) => 65,
        (_, MouseEventKind::Release) if !modes.mouse_sgr => 3,
        (MouseButton::Left, _) => 0,
        (MouseButton::Middle, _) => 1,
        (MouseButton::Right, _) => 2,
        (MouseButton::None, _) => 3,
    };

    if matches!(event.kind, MouseEventKind::Drag | MouseEventKind::Motion) {
        cb |= 32;
    }
    if event.modifiers.shift {
        cb |= 4;
    }
    if event.modifiers.alt {
        cb |= 8;
    }
    if event.modifiers.ctrl {
        cb |= 16;
    }

    let x = event.col.saturating_add(1);
    let y = event.row.saturating_add(1);

    if modes.mouse_sgr {
        let suffix = match event.kind {
            MouseEventKind::Release
                if !matches!(event.button, MouseButton::WheelUp | MouseButton::WheelDown) =>
            {
                'm'
            }
            _ => 'M',
        };
        return Some(format!("\x1b[<{cb};{x};{y}{suffix}").into_bytes());
    }

    if modes.mouse_utf8 {
        let mut out = Vec::with_capacity(12);
        out.extend_from_slice(b"\x1b[M");
        push_utf8_coord(&mut out, u32::from(cb) + 32);
        push_utf8_coord(&mut out, (x.min(2015) as u32) + 32);
        push_utf8_coord(&mut out, (y.min(2015) as u32) + 32);
        return Some(out);
    }

    // Legacy X10/X11 encoding clamps coordinates to 223 (223 + 32 = 255).
    if x > 223 || y > 223 {
        return None;
    }
    Some(vec![
        0x1b,
        b'[',
        b'M',
        cb.saturating_add(32),
        (x as u8).saturating_add(32),
        (y as u8).saturating_add(32),
    ])
}

fn push_utf8_coord(out: &mut Vec<u8>, value: u32) {
    if let Some(ch) = char::from_u32(value) {
        let mut buf = [0u8; 4];
        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    }
}
