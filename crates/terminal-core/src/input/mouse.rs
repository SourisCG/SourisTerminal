//! Mouse reporting encoder (X10/1000/1002/1003/1005/1006 + scroll wheel).
//!
//! Full reporting matrix is implemented in Phase 2.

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
