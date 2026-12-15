//! Prompt lifecycle state machine for Warp-style editor activation and TUI safety.

pub mod state_machine;

pub use state_machine::{HiddenRegion, PromptState, PromptStateMachine, PromptTransition};
