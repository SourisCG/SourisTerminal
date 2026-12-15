use souris_terminal_core::engine::TerminalModesSnapshot;
use souris_terminal_core::input::key::Modifiers;
use souris_terminal_core::input::mouse::{
    MouseButton, MouseEventKind, MouseInput, encode_mouse, mouse_reporting_active,
};

#[test]
fn sgr_mouse_press_release_wheel_and_modifiers() {
    let sgr = TerminalModesSnapshot {
        mouse_report_click: true,
        mouse_sgr: true,
        ..TerminalModesSnapshot::default()
    };
    assert!(mouse_reporting_active(sgr));

    let press = MouseInput {
        button: MouseButton::Left,
        kind: MouseEventKind::Press,
        col: 10,
        row: 4,
        modifiers: Modifiers::default(),
    };
    assert_eq!(encode_mouse(press, sgr), Some(b"\x1b[<0;11;5M".to_vec()));

    let release = MouseInput {
        kind: MouseEventKind::Release,
        ..press
    };
    assert_eq!(encode_mouse(release, sgr), Some(b"\x1b[<0;11;5m".to_vec()));

    let wheel_up_ctrl = MouseInput {
        button: MouseButton::WheelUp,
        kind: MouseEventKind::Press,
        col: 2,
        row: 3,
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    };
    // WheelUp (64) | Ctrl (16) = 80
    assert_eq!(
        encode_mouse(wheel_up_ctrl, sgr),
        Some(b"\x1b[<80;3;4M".to_vec())
    );
}

#[test]
fn filters_drag_and_motion_by_mode_1000_1002_1003() {
    let click_only = TerminalModesSnapshot {
        mouse_report_click: true,
        mouse_sgr: true,
        ..TerminalModesSnapshot::default()
    };
    let drag = MouseInput {
        button: MouseButton::Left,
        kind: MouseEventKind::Drag,
        col: 5,
        row: 5,
        modifiers: Modifiers::default(),
    };
    let motion = MouseInput {
        button: MouseButton::None,
        kind: MouseEventKind::Motion,
        col: 5,
        row: 5,
        modifiers: Modifiers::default(),
    };

    assert_eq!(encode_mouse(drag, click_only), None);
    assert_eq!(encode_mouse(motion, click_only), None);

    let mode_1002 = TerminalModesSnapshot {
        mouse_drag: true,
        mouse_sgr: true,
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_mouse(drag, mode_1002),
        Some(b"\x1b[<32;6;6M".to_vec())
    );
    assert_eq!(encode_mouse(motion, mode_1002), None);

    let mode_1003 = TerminalModesSnapshot {
        mouse_motion: true,
        mouse_sgr: true,
        ..TerminalModesSnapshot::default()
    };
    assert_eq!(
        encode_mouse(motion, mode_1003),
        Some(b"\x1b[<35;6;6M".to_vec())
    );
}

#[test]
fn legacy_x10_and_utf8_1005_encoding() {
    let x10 = TerminalModesSnapshot {
        mouse_report_click: true,
        ..TerminalModesSnapshot::default()
    };
    let ev = MouseInput {
        button: MouseButton::Right,
        kind: MouseEventKind::Press,
        col: 0,
        row: 0,
        modifiers: Modifiers::default(),
    };
    // button=2 (+32 = 34), x=1 (+32 = 33), y=1 (+32 = 33)
    assert_eq!(
        encode_mouse(ev, x10),
        Some(vec![0x1b, b'[', b'M', 34, 33, 33])
    );

    // Large coordinate rejected in X10, supported in 1005 UTF-8.
    let far = MouseInput {
        col: 250,
        row: 10,
        ..ev
    };
    assert_eq!(encode_mouse(far, x10), None);

    let utf8_mode = TerminalModesSnapshot {
        mouse_report_click: true,
        mouse_utf8: true,
        ..TerminalModesSnapshot::default()
    };
    let encoded = encode_mouse(far, utf8_mode).expect("1005 supports >223 coords");
    assert!(encoded.starts_with(b"\x1b[M"));
    assert!(encoded.len() > 6);
}
