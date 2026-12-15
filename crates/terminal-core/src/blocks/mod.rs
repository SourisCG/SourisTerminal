//! Command block model tracking prompt, command text, output bounds, exit code, and duration.

pub mod model;

pub use model::{BlockId, BlockStatus, CommandBlock, CommandBlockList};
