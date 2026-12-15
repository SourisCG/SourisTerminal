//! Merged registry combining bundled specs (`crates/completion/specs/`) with
//! user-defined specs from `~/.config/souris-terminal/completions/*.json` (Linux)
//! or `%APPDATA%\SourisTerminal\completions\*.json` (Windows).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::spec::loader::{SpecLoadError, load_spec_file, parse_spec_str};
use crate::spec::schema::{CommandSpec, FlagSpec, SubcommandSpec};

const BUNDLED_SPECS: &[(&str, &str)] = &[
    ("git.json", include_str!("../../specs/git.json")),
    ("cargo.json", include_str!("../../specs/cargo.json")),
    ("docker.json", include_str!("../../specs/docker.json")),
    ("kubectl.json", include_str!("../../specs/kubectl.json")),
    ("npm.json", include_str!("../../specs/npm.json")),
    ("systemctl.json", include_str!("../../specs/systemctl.json")),
    ("ls.json", include_str!("../../specs/ls.json")),
    ("cd.json", include_str!("../../specs/cd.json")),
    ("grep.json", include_str!("../../specs/grep.json")),
    ("rg.json", include_str!("../../specs/rg.json")),
    ("find.json", include_str!("../../specs/find.json")),
    ("curl.json", include_str!("../../specs/curl.json")),
    ("ssh.json", include_str!("../../specs/ssh.json")),
    ("tar.json", include_str!("../../specs/tar.json")),
    ("gh.json", include_str!("../../specs/gh.json")),
    ("tmux.json", include_str!("../../specs/tmux.json")),
];

/// Maximum number of user `.json` files scanned in one completions directory.
const MAX_USER_SPEC_FILES: usize = 256;

/// Registry of validated declarative command completion specs.
#[derive(Debug, Default, Clone)]
pub struct SpecRegistry {
    specs: BTreeMap<String, CommandSpec>,
}

impl SpecRegistry {
    /// Creates a registry containing all built-in bundled specs.
    pub fn with_bundled() -> Self {
        let mut reg = Self::default();
        for &(name, json) in BUNDLED_SPECS {
            let spec = parse_spec_str(name, json)
                .unwrap_or_else(|e| panic!("bundled spec `{name}` must be valid: {e}"));
            reg.insert_or_merge(spec);
        }
        reg
    }

    /// Returns the default platform-specific user completions directory.
    pub fn default_user_specs_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            ProjectDirs::from("", "", "SourisTerminal").map(|d| d.config_dir().join("completions"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            ProjectDirs::from("", "", "souris-terminal").map(|d| d.config_dir().join("completions"))
        }
    }

    /// Loads bundled specs and merges any valid user `.json` specs found in `user_dir`,
    /// returning both the merged registry and any non-fatal validation errors.
    pub fn load_with_user_dir(user_dir: Option<&Path>) -> (Self, Vec<SpecLoadError>) {
        let mut reg = Self::with_bundled();
        let mut errors = Vec::new();
        if let Some(dir) = user_dir {
            reg.merge_from_dir(dir, &mut errors);
        }
        (reg, errors)
    }

    /// Reloads user `.json` specs from `dir` on top of existing entries, collecting errors
    /// without crashing on invalid files.
    pub fn merge_from_dir(&mut self, dir: &Path, errors: &mut Vec<SpecLoadError>) {
        if !dir.is_dir() {
            return;
        }
        let entries = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(err) => {
                errors.push(SpecLoadError::Io {
                    file: dir.to_string_lossy().into_owned(),
                    reason: err.to_string(),
                });
                return;
            }
        };

        let mut files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        files.sort();
        files.truncate(MAX_USER_SPEC_FILES);

        for path in files {
            match load_spec_file(&path) {
                Ok(spec) => self.insert_or_merge(spec),
                Err(err) => errors.push(err),
            }
        }
    }

    /// Inserts `spec` or deep-merges it into an existing spec for the same command
    /// (user flags/subcommands override or extend bundled definitions).
    pub fn insert_or_merge(&mut self, spec: CommandSpec) {
        if let Some(existing) = self.specs.get_mut(&spec.command) {
            if spec.description.is_some() {
                existing.description = spec.description;
            }
            merge_flags(&mut existing.flags, spec.flags);
            if !spec.args.is_empty() {
                existing.args = spec.args;
            }
            for (sub_name, sub_spec) in spec.subcommands {
                if let Some(existing_sub) = existing.subcommands.get_mut(&sub_name) {
                    merge_subcommand(existing_sub, sub_spec);
                } else {
                    existing.subcommands.insert(sub_name, sub_spec);
                }
            }
        } else {
            self.specs.insert(spec.command.clone(), spec);
        }
    }

    /// Looks up a command specification by executable name (stripping `.exe` suffix on Windows).
    pub fn get(&self, command: &str) -> Option<&CommandSpec> {
        let base = command.rsplit(['/', '\\']).next().unwrap_or(command);
        let stem = base.strip_suffix(".exe").unwrap_or(base);
        self.specs.get(stem)
    }

    /// Iterates over all registered command specifications.
    pub fn all(&self) -> impl Iterator<Item = &CommandSpec> {
        self.specs.values()
    }

    /// Returns total number of registered commands.
    pub fn len(&self) -> usize {
        self.specs.len()
    }

    /// Returns `true` if the registry has no specs.
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
}

fn merge_subcommand(target: &mut SubcommandSpec, incoming: SubcommandSpec) {
    if incoming.description.is_some() {
        target.description = incoming.description;
    }
    merge_flags(&mut target.flags, incoming.flags);
    if !incoming.args.is_empty() {
        target.args = incoming.args;
    }
    for (name, sub) in incoming.subcommands {
        if let Some(existing) = target.subcommands.get_mut(&name) {
            merge_subcommand(existing, sub);
        } else {
            target.subcommands.insert(name, sub);
        }
    }
}

fn merge_flags(target: &mut Vec<FlagSpec>, incoming: Vec<FlagSpec>) {
    for flag in incoming {
        if let Some(existing) = target
            .iter_mut()
            .find(|e| e.names.iter().any(|n| flag.names.contains(n)))
        {
            *existing = flag;
        } else {
            target.push(flag);
        }
    }
}
