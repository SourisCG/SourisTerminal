//! VSCode-style autocompletion engine (history, JSON specs, paths, PATH executables).
//! Full implementation arrives in Phase 5.

#![forbid(unsafe_code)]

pub mod candidate;
pub mod context;
pub mod engine;
pub mod ranking;
pub mod sources;
pub mod spec;
