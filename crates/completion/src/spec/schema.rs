//! Pure-data JSON v1 completion specification schema.
//!
//! Specifications are strictly declarative data and NEVER execute commands or scripts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Supported specification schema version.
pub const SPEC_SCHEMA_VERSION: u32 = 1;

/// Supported declarative argument value kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArgType {
    #[default]
    None,
    String,
    File,
    Directory,
    Executable,
    Choice,
}

/// Static choice value with an optional human-readable description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceSpec {
    pub value: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Positional argument specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArgSpec {
    #[serde(rename = "type")]
    pub arg_type: ArgType,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub choices: Vec<ChoiceSpec>,
}

/// Flag / option specification (e.g. `-m`, `--message`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlagSpec {
    pub names: Vec<String>,
    #[serde(default)]
    pub arg: ArgType,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub choices: Vec<ChoiceSpec>,
}

/// Subcommand specification (supports nested subcommands, flags, and positional args).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubcommandSpec {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub flags: Vec<FlagSpec>,
    #[serde(default)]
    pub subcommands: BTreeMap<String, SubcommandSpec>,
    #[serde(default)]
    pub args: Vec<ArgSpec>,
}

/// Root JSON v1 command completion specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub version: u32,
    pub command: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub flags: Vec<FlagSpec>,
    #[serde(default)]
    pub subcommands: BTreeMap<String, SubcommandSpec>,
    #[serde(default)]
    pub args: Vec<ArgSpec>,
}
