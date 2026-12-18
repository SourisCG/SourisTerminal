//! VSCode-style autocompletion engine for SourisTerminal.
//!
//! Combines declarative JSON v1 specs, Git branches, bounded filesystem path
//! listings (with WSL UNC mapping), and cached `PATH`/`PATHEXT` executables
//! using `nucleo-matcher` fuzzy scoring.

#![forbid(unsafe_code)]

pub mod candidate;
pub mod context;
pub mod engine;
pub mod quoting;
pub mod ranking;
pub mod shell;
pub mod sources;
pub mod spec;
pub mod wsl;

pub use candidate::{CandidateKind, CandidateSource, CompletionCandidate};
pub use context::CompletionContext;
pub use engine::{
    CompletionEngine, CompletionRequest, CompletionResponse, DEFAULT_COMPLETION_LIMIT,
};
pub use quoting::quote_argument;
pub use shell::{ShellContext, ShellFlavor, ShellPlatform, ShellSyntax};
pub use sources::branches::{
    BranchCompleter, BranchCompletionResult, GitBranchArgContext, git_branch_argument_context,
};
pub use spec::loader::{SpecLoadError, load_spec_file, parse_spec_str};
pub use spec::registry::SpecRegistry;
pub use spec::schema::{
    ArgSpec, ArgType, ChoiceSpec, CommandSpec, FlagSpec, SpecKind, SubcommandSpec,
};
pub use wsl::WslHostContext;
