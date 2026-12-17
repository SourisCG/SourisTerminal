//! Prompt lifecycle state machine for Warp-style editor activation and TUI safety.

pub mod password;
pub mod state_machine;

pub use password::{PasswordPrompt, detect_password_prompt};
pub use state_machine::{HiddenRegion, PromptState, PromptStateMachine, PromptTransition};
