//! Strict, bounded JSON v1 completion spec loader and validator.
//!
//! Enforces maximum file size, JSON nesting depth, total entry count, schema
//! version, unknown-field rejection, and control/bidi sanitization so untrusted
//! user spec files cannot crash, DoS, or inject UI spoofing characters.

use std::fs;
use std::path::Path;

use crate::spec::schema::{CommandSpec, FlagSpec, SPEC_SCHEMA_VERSION, SubcommandSpec};

/// Maximum spec file size accepted (256 KiB).
pub const MAX_SPEC_FILE_BYTES: usize = 512 * 1024;
/// Maximum allowed JSON value nesting depth.
pub const MAX_JSON_DEPTH: usize = 16;
/// Maximum allowed subcommand nesting depth.
pub const MAX_SUBCOMMAND_DEPTH: usize = 6;
/// Maximum total entries (flags + subcommands + choices + args) per spec file.
pub const MAX_SPEC_ENTRIES: usize = 10_000;
/// Maximum description string length after sanitization.
pub const MAX_DESCRIPTION_CHARS: usize = 256;

/// Structured validation or I/O error for a completion spec file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpecLoadError {
    #[error("spec `{file}` could not be read: {reason}")]
    Io { file: String, reason: String },
    #[error("spec `{file}` exceeds maximum size of {max} bytes (got {actual})")]
    TooLarge {
        file: String,
        actual: usize,
        max: usize,
    },
    #[error("spec `{file}` exceeds maximum JSON nesting depth of {max}")]
    NestingTooDeep { file: String, max: usize },
    #[error("spec `{file}` is not valid JSON: {reason}")]
    InvalidJson { file: String, reason: String },
    #[error("spec `{file}` has unsupported schema version {version} (expected {expected})")]
    UnsupportedVersion {
        file: String,
        version: u32,
        expected: u32,
    },
    #[error("spec `{file}` failed validation: {reason}")]
    Validation { file: String, reason: String },
}

impl SpecLoadError {
    /// Returns the filename associated with this error for localized UI display.
    pub fn file_name(&self) -> &str {
        match self {
            Self::Io { file, .. }
            | Self::TooLarge { file, .. }
            | Self::NestingTooDeep { file, .. }
            | Self::InvalidJson { file, .. }
            | Self::UnsupportedVersion { file, .. }
            | Self::Validation { file, .. } => file,
        }
    }
}

/// Loads, validates, and sanitizes a JSON v1 spec from disk with hard size limits.
pub fn load_spec_file(path: &Path) -> Result<CommandSpec, SpecLoadError> {
    let file_label = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("<unknown>")
        .to_owned();

    let meta = fs::metadata(path).map_err(|e| SpecLoadError::Io {
        file: file_label.clone(),
        reason: e.to_string(),
    })?;
    let size = usize::try_from(meta.len()).unwrap_or(usize::MAX);
    if size > MAX_SPEC_FILE_BYTES {
        return Err(SpecLoadError::TooLarge {
            file: file_label,
            actual: size,
            max: MAX_SPEC_FILE_BYTES,
        });
    }

    let raw = fs::read_to_string(path).map_err(|e| SpecLoadError::Io {
        file: file_label.clone(),
        reason: e.to_string(),
    })?;
    parse_spec_str(&file_label, &raw)
}

/// Parses, strictly validates, and sanitizes a JSON v1 spec from a string slice.
pub fn parse_spec_str(file_label: &str, raw: &str) -> Result<CommandSpec, SpecLoadError> {
    if raw.len() > MAX_SPEC_FILE_BYTES {
        return Err(SpecLoadError::TooLarge {
            file: file_label.to_owned(),
            actual: raw.len(),
            max: MAX_SPEC_FILE_BYTES,
        });
    }

    // Check raw nesting depth BEFORE serde recursion to defend against stack exhaustion.
    if json_brace_depth_exceeds(raw, MAX_JSON_DEPTH) {
        return Err(SpecLoadError::NestingTooDeep {
            file: file_label.to_owned(),
            max: MAX_JSON_DEPTH,
        });
    }

    let mut spec: CommandSpec =
        serde_json::from_str(raw).map_err(|e| SpecLoadError::InvalidJson {
            file: file_label.to_owned(),
            reason: e.to_string(),
        })?;

    if spec.version != SPEC_SCHEMA_VERSION {
        return Err(SpecLoadError::UnsupportedVersion {
            file: file_label.to_owned(),
            version: spec.version,
            expected: SPEC_SCHEMA_VERSION,
        });
    }

    spec.command = sanitize_identifier(&spec.command);
    if spec.command.is_empty() || spec.command.contains(char::is_whitespace) {
        return Err(SpecLoadError::Validation {
            file: file_label.to_owned(),
            reason: "command name must be non-empty without whitespace".to_owned(),
        });
    }
    spec.description = spec.description.map(|d| sanitize_description(&d));
    sanitize_name_list(&mut spec.shells);
    sanitize_name_list(&mut spec.platforms);
    for alias in &mut spec.aliases {
        *alias = sanitize_identifier(alias);
    }
    spec.aliases.retain(|a| !a.is_empty());

    let mut total_entries = 0usize;
    validate_flags(file_label, &mut spec.flags, &mut total_entries)?;
    validate_args(file_label, &mut spec.args, &mut total_entries)?;
    validate_subcommands(file_label, &mut spec.subcommands, 1, &mut total_entries)?;

    Ok(spec)
}

fn validate_flags(
    file_label: &str,
    flags: &mut [FlagSpec],
    total_entries: &mut usize,
) -> Result<(), SpecLoadError> {
    for flag in flags {
        bump_entries(file_label, total_entries, 1)?;
        if flag.names.is_empty() {
            return Err(SpecLoadError::Validation {
                file: file_label.to_owned(),
                reason: "flag must define at least one name".to_owned(),
            });
        }
        for name in &mut flag.names {
            *name = sanitize_identifier(name);
            if name.is_empty()
                || !(name.starts_with('-') || name.starts_with('/'))
                || name.contains(char::is_whitespace)
            {
                return Err(SpecLoadError::Validation {
                    file: file_label.to_owned(),
                    reason: format!("invalid flag name `{name}`"),
                });
            }
        }
        flag.description = flag.description.take().map(|d| sanitize_description(&d));
        for choice in &mut flag.choices {
            bump_entries(file_label, total_entries, 1)?;
            choice.value = sanitize_identifier(&choice.value);
            choice.description = choice.description.take().map(|d| sanitize_description(&d));
        }
    }
    Ok(())
}

fn validate_args(
    file_label: &str,
    args: &mut [crate::spec::schema::ArgSpec],
    total_entries: &mut usize,
) -> Result<(), SpecLoadError> {
    for arg in args {
        bump_entries(file_label, total_entries, 1)?;
        arg.description = arg.description.take().map(|d| sanitize_description(&d));
        for choice in &mut arg.choices {
            bump_entries(file_label, total_entries, 1)?;
            choice.value = sanitize_identifier(&choice.value);
            choice.description = choice.description.take().map(|d| sanitize_description(&d));
        }
    }
    Ok(())
}

fn validate_subcommands(
    file_label: &str,
    subcommands: &mut std::collections::BTreeMap<String, SubcommandSpec>,
    depth: usize,
    total_entries: &mut usize,
) -> Result<(), SpecLoadError> {
    if depth > MAX_SUBCOMMAND_DEPTH {
        return Err(SpecLoadError::NestingTooDeep {
            file: file_label.to_owned(),
            max: MAX_SUBCOMMAND_DEPTH,
        });
    }
    for (name, sub) in subcommands.iter_mut() {
        bump_entries(file_label, total_entries, 1)?;
        if name.trim().is_empty()
            || name.contains(char::is_whitespace)
            || name.chars().any(is_control_or_bidi)
        {
            return Err(SpecLoadError::Validation {
                file: file_label.to_owned(),
                reason: format!("invalid subcommand name `{name}`"),
            });
        }
        sub.description = sub.description.take().map(|d| sanitize_description(&d));
        validate_flags(file_label, &mut sub.flags, total_entries)?;
        validate_args(file_label, &mut sub.args, total_entries)?;
        validate_subcommands(file_label, &mut sub.subcommands, depth + 1, total_entries)?;
    }
    Ok(())
}

fn bump_entries(
    file_label: &str,
    total_entries: &mut usize,
    add: usize,
) -> Result<(), SpecLoadError> {
    *total_entries = total_entries.saturating_add(add);
    if *total_entries > MAX_SPEC_ENTRIES {
        return Err(SpecLoadError::Validation {
            file: file_label.to_owned(),
            reason: format!("spec exceeds maximum entry count of {MAX_SPEC_ENTRIES}"),
        });
    }
    Ok(())
}

fn json_brace_depth_exceeds(raw: &str, max_depth: usize) -> bool {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for ch in raw.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => {
                depth += 1;
                if depth > max_depth {
                    return true;
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    false
}

fn sanitize_name_list(items: &mut Vec<String>) {
    for item in items.iter_mut() {
        *item = sanitize_identifier(item).to_ascii_lowercase();
    }
    items.retain(|item| !item.is_empty());
}

fn sanitize_identifier(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| !is_control_or_bidi(c))
        .take(128)
        .collect()
}

fn sanitize_description(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| !is_control_or_bidi(c))
        .take(MAX_DESCRIPTION_CHARS)
        .collect()
}

fn is_control_or_bidi(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{200E}' | '\u{200F}'
        )
}
