//! Command block model tracking prompt, command text, output bounds, exit code, and duration.

pub mod git;
pub mod model;
pub mod reflow;
pub use git::{git_branch_for_cwd, parse_git_head};

pub use model::{BlockId, BlockStatus, CommandBlock, CommandBlockList};
pub use reflow::{natural_content_cols, reflow_cell_rows};
