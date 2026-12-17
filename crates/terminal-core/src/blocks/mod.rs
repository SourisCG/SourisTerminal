//! Command block model tracking prompt, command text, output bounds, exit code, and duration.

pub mod git;
pub mod model;
pub mod reflow;
pub use git::{
    GitBranch, GitCommandError, GitRepository, GitShellKind, MAX_GIT_BRANCH_NAME_CHARS,
    MAX_GIT_BRANCHES, git_branch_for_cwd, git_switch_command, list_git_branches, parse_git_head,
    quote_shell_arg, resolve_git_repo, sanitize_branch, valid_git_branch_ref,
};

pub use model::{BlockId, BlockStatus, CommandBlock, CommandBlockList};
pub use reflow::{natural_content_cols, reflow_cell_rows};
