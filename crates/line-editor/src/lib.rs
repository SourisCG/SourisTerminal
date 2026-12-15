//! Pure-Rust Unicode/grapheme line editor for SourisTerminal prompts.
//!
//! Intentionally independent of GPUI so all editing, wrapping, undo/redo,
//! kill-ring, and Up/Down history navigation logic is headless-testable.
//! Full implementation arrives in Phase 3.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod commands;
pub mod cursor;
pub mod kill_ring;
pub mod selection;
pub mod session_history;
pub mod undo;
pub mod wrap;
