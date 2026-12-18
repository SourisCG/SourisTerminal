//! Non-invasive temporary wrapper installation with restrictive permissions (`0700`/`0600`).
//!
//! SourisTerminal never modifies user dotfiles (`~/.bashrc`, `~/.zshrc`, `$PROFILE`).
//! Instead, each shell session materializes read/write-owner-only wrapper scripts in
//! a private session directory and removes them on drop.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use directories::ProjectDirs;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::wsl::{sanitize_wsl_distro, sanitize_wsl_linux_path};

use crate::scripts;
use crate::shell::ShellKind;

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Errors emitted while materializing shell-integration wrapper files.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("failed to create shell integration directory `{path}`: {source}")]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to write shell integration script `{path}`: {source}")]
    WriteScript {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Options controlling how a shell integration wrapper session is prepared.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// Optional explicit base directory for materialized wrappers (tests can pass a tempdir).
    pub base_dir: Option<PathBuf>,
    /// Optional initial working directory.
    pub cwd: Option<PathBuf>,
    /// Skip sourcing user's `~/.bashrc`, `~/.zshrc`, or `$PROFILE` (useful in hermetic tests).
    pub skip_user_rc: bool,
    /// Optional WSL distribution name when launching `wsl.exe`.
    pub wsl_distro: Option<String>,
    /// Optional Linux working directory (`~` or absolute path) for WSL shells.
    pub wsl_cwd: Option<String>,
    /// Initial terminal grid dimensions.
    pub cols: u16,
    pub rows: u16,
}

/// Materialized temporary shell-integration directory cleaned up automatically on [`Drop`].
#[derive(Debug)]
pub struct IntegrationInstall {
    root: PathBuf,
    shell: ShellKind,
    cleanup_on_drop: bool,
}

impl IntegrationInstall {
    /// Returns the root directory holding the materialized wrapper scripts.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the shell flavor this installation was prepared for.
    pub const fn shell(&self) -> ShellKind {
        self.shell
    }

    /// Materializes non-invasive wrapper scripts for `program` and returns both the
    /// prepared [`PtyCommandSpec`] and the RAII [`IntegrationInstall`] cleanup guard.
    pub fn prepare_command(
        program: &str,
        options: &LaunchOptions,
    ) -> Result<(PtyCommandSpec, Self), InstallError> {
        let shell = ShellKind::from_executable(program);
        let base = options
            .base_dir
            .clone()
            .unwrap_or_else(default_integration_base_dir);
        let session_id = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = base.join(format!("session-{pid}-{session_id}"));
        create_private_dir(&root)?;

        let mut spec = PtyCommandSpec::new(program);
        if options.cols >= 2 && options.rows >= 1 {
            spec = spec.with_size(options.cols, options.rows);
        }
        if let Some(cwd) = &options.cwd {
            spec = spec.with_cwd(cwd.clone());
        }
        if options.skip_user_rc {
            spec = spec.with_env("SOURIS_SKIP_USER_RC", "1");
        }

        match shell {
            ShellKind::Bash => {
                let script_path = root.join("integration.sh");
                write_private_file(&script_path, scripts::BASH_INTEGRATION)?;
                spec.args.push("--rcfile".to_owned());
                spec.args.push(script_path.to_string_lossy().into_owned());
                spec.args.push("-i".to_owned());
            }
            ShellKind::Zsh => {
                let zdotdir = root.join("zsh");
                create_private_dir(&zdotdir)?;
                write_private_file(&zdotdir.join("integration.zsh"), scripts::ZSH_INTEGRATION)?;
                write_private_file(&zdotdir.join(".zshrc"), scripts::ZSH_WRAPPER_ZSHRC)?;
                write_private_file(&zdotdir.join(".zshenv"), scripts::ZSH_WRAPPER_ZSHENV)?;
                if let Ok(orig) = std::env::var("ZDOTDIR")
                    && !orig.is_empty()
                {
                    spec = spec.with_env("SOURIS_ORIG_ZDOTDIR", orig);
                }
                spec = spec.with_env("ZDOTDIR", zdotdir.to_string_lossy().into_owned());
                spec.args.push("-i".to_owned());
            }
            ShellKind::Pwsh | ShellKind::WindowsPowerShell => {
                let ps_path = root.join("integration.ps1");
                write_private_file(&ps_path, scripts::POWERSHELL_INTEGRATION)?;
                spec.args.push("-NoLogo".to_owned());
                spec.args.push("-NoProfile".to_owned());
                spec.args.push("-NoExit".to_owned());
                #[cfg(target_os = "windows")]
                {
                    spec.args.push("-ExecutionPolicy".to_owned());
                    spec.args.push("Bypass".to_owned());
                }
                let escaped = ps_path.to_string_lossy().replace('\'', "''");
                spec.args.push("-Command".to_owned());
                spec.args.push(format!(". '{escaped}'"));
            }
            ShellKind::Cmd => {
                // Best-effort cmd.exe prompt markers via session PROMPT variable.
                // Never evaluates untrusted input; limitations documented in docs/*/shell-integration.md.
                let prompt = scripts::CMD_PROMPT_SETUP.trim();
                spec = spec.with_env("PROMPT", prompt);
            }
            ShellKind::Wsl => {
                // Materialize WSL installer script locally for diagnostics and build a
                // self-contained bootstrap command that writes integration scripts inside
                // the distro with restrictive permissions, then execs the user's shell.
                let wsl_installer = root.join("install.sh");
                write_private_file(&wsl_installer, scripts::WSL_INSTALL_SCRIPT)?;
                let distro = options.wsl_distro.as_deref().and_then(sanitize_wsl_distro);
                if let Some(distro) = &distro {
                    spec.args.push("-d".to_owned());
                    spec.args.push(distro.clone());
                    spec = spec.with_env("SOURIS_WSL_DISTRO", distro.clone());
                }
                let wsl_cwd = options.wsl_cwd.as_deref().and_then(|raw| {
                    let trimmed = raw.trim();
                    if trimmed == "~" {
                        Some("~".to_owned())
                    } else {
                        sanitize_wsl_linux_path(trimmed)
                    }
                });
                let bootstrap = build_wsl_bootstrap(distro.as_deref(), wsl_cwd.as_deref());
                spec.args.push("--".to_owned());
                spec.args.push("sh".to_owned());
                spec.args.push("-c".to_owned());
                spec.args.push(bootstrap);
            }
            ShellKind::Unknown => {
                // Fallback to 100% raw native shell without modifying arguments.
            }
        }

        Ok((
            spec,
            Self {
                root,
                shell,
                cleanup_on_drop: true,
            },
        ))
    }

    /// Explicitly removes temporary wrapper files immediately.
    pub fn cleanup(&mut self) {
        self.cleanup_on_drop = false;
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Drop for IntegrationInstall {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// Builds a POSIX sh one-liner that writes the integration scripts inside the
/// WSL distro and launches bash/zsh with the appropriate non-invasive wrapper.
fn build_wsl_bootstrap(distro: Option<&str>, wsl_cwd: Option<&str>) -> String {
    let bash_b64 = base64_encode(scripts::BASH_INTEGRATION.as_bytes());
    let zsh_int_b64 = base64_encode(scripts::ZSH_INTEGRATION.as_bytes());
    let zsh_rc_b64 = base64_encode(scripts::ZSH_WRAPPER_ZSHRC.as_bytes());
    let zsh_env_b64 = base64_encode(scripts::ZSH_WRAPPER_ZSHENV.as_bytes());
    let distro_fallback = distro
        .map(|value| format!("'{}'", sh_single_quote_body(value)))
        .unwrap_or_else(|| "''".to_owned());
    let cwd_setup = match wsl_cwd {
        Some("~") => "cd -- \"$HOME\" 2>/dev/null || true;".to_owned(),
        Some(path) => format!(
            "cd -- '{}' 2>/dev/null || true;",
            sh_single_quote_body(path)
        ),
        None => String::new(),
    };
    format!(
        "set -eu; umask 077; if [ -n \"${{WSL_DISTRO_NAME:-}}\" ]; then export SOURIS_WSL_DISTRO=\"$WSL_DISTRO_NAME\"; else export SOURIS_WSL_DISTRO={distro_fallback}; fi; {cwd_setup}          d=\"${{XDG_DATA_HOME:-$HOME/.local/share}}/souris-terminal/shell-integration\";          mkdir -p \"$d/bash\" \"$d/zsh\"; chmod 700 \"$d\" \"$d/bash\" \"$d/zsh\";          printf '%s' '{bash_b64}' | base64 -d > \"$d/bash/integration.sh\";          printf '%s' '{zsh_int_b64}' | base64 -d > \"$d/zsh/integration.zsh\";          printf '%s' '{zsh_rc_b64}' | base64 -d > \"$d/zsh/.zshrc\";          printf '%s' '{zsh_env_b64}' | base64 -d > \"$d/zsh/.zshenv\";          chmod 600 \"$d/bash/integration.sh\" \"$d/zsh/integration.zsh\" \"$d/zsh/.zshrc\" \"$d/zsh/.zshenv\";          case \"${{SHELL##*/}}\" in            zsh) export ZDOTDIR=\"$d/zsh\"; exec zsh -i ;;            *) exec bash --rcfile \"$d/bash/integration.sh\" -i ;;          esac"
    )
}

fn sh_single_quote_body(value: &str) -> String {
    value.replace('\'', "'\\''")
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Returns the platform-appropriate private directory for shell integration wrappers.
pub fn default_integration_base_dir() -> PathBuf {
    #[cfg(unix)]
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR")
        && !runtime.trim().is_empty()
    {
        return PathBuf::from(runtime)
            .join("souris-terminal")
            .join("shell-integration");
    }

    #[cfg(target_os = "windows")]
    let project_dirs = ProjectDirs::from("", "", "SourisTerminal");
    #[cfg(not(target_os = "windows"))]
    let project_dirs = ProjectDirs::from("", "", "souris-terminal");
    if let Some(proj) = project_dirs {
        return proj.data_local_dir().join("shell-integration");
    }

    std::env::temp_dir()
        .join("souris-terminal")
        .join("shell-integration")
}

fn create_private_dir(path: &Path) -> Result<(), InstallError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder
            .create(path)
            .map_err(|source| InstallError::CreateDir {
                path: path.to_path_buf(),
                source,
            })?;
        // Ensure final leaf directory strictly has 0700 even if umask differed or dir existed.
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|source| {
            InstallError::CreateDir {
                path: path.to_path_buf(),
                source,
            }
        })?;
        Ok(())
    }

    #[cfg(not(unix))]
    {
        fs::create_dir_all(path).map_err(|source| InstallError::CreateDir {
            path: path.to_path_buf(),
            source,
        })
    }
}

fn write_private_file(path: &Path, contents: &str) -> Result<(), InstallError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|source| InstallError::WriteScript {
                path: path.to_path_buf(),
                source,
            })?;
        file.write_all(contents.as_bytes())
            .map_err(|source| InstallError::WriteScript {
                path: path.to_path_buf(),
                source,
            })?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|source| {
            InstallError::WriteScript {
                path: path.to_path_buf(),
                source,
            }
        })?;
        Ok(())
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(path).map_err(|source| InstallError::WriteScript {
            path: path.to_path_buf(),
            source,
        })?;
        file.write_all(contents.as_bytes())
            .map_err(|source| InstallError::WriteScript {
                path: path.to_path_buf(),
                source,
            })
    }
}
