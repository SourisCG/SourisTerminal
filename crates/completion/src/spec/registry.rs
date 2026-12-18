//! Merged registry combining bundled specs (`crates/completion/specs/`) with
//! user-defined specs from `~/.config/souris-terminal/completions/*.json` (Linux)
//! or `%APPDATA%\SourisTerminal\config\completions\*.json` (Windows).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::spec::loader::{SpecLoadError, load_spec_file, parse_spec_str};
use crate::spec::schema::{CommandSpec, FlagSpec, SubcommandSpec};

const BUNDLED_SPECS: &[(&str, &str)] = &[
    (
        "Add-LocalGroupMember.json",
        include_str!("../../specs/Add-LocalGroupMember.json"),
    ),
    (
        "Compress-Archive.json",
        include_str!("../../specs/Compress-Archive.json"),
    ),
    ("Copy-Item.json", include_str!("../../specs/Copy-Item.json")),
    (
        "Expand-Archive.json",
        include_str!("../../specs/Expand-Archive.json"),
    ),
    (
        "ForEach-Object.json",
        include_str!("../../specs/ForEach-Object.json"),
    ),
    ("Get-Acl.json", include_str!("../../specs/Get-Acl.json")),
    (
        "Get-ChildItem.json",
        include_str!("../../specs/Get-ChildItem.json"),
    ),
    (
        "Get-CimInstance.json",
        include_str!("../../specs/Get-CimInstance.json"),
    ),
    (
        "Get-Command.json",
        include_str!("../../specs/Get-Command.json"),
    ),
    (
        "Get-ComputerInfo.json",
        include_str!("../../specs/Get-ComputerInfo.json"),
    ),
    (
        "Get-Content.json",
        include_str!("../../specs/Get-Content.json"),
    ),
    ("Get-Disk.json", include_str!("../../specs/Get-Disk.json")),
    (
        "Get-ExecutionPolicy.json",
        include_str!("../../specs/Get-ExecutionPolicy.json"),
    ),
    (
        "Get-FileHash.json",
        include_str!("../../specs/Get-FileHash.json"),
    ),
    ("Get-Help.json", include_str!("../../specs/Get-Help.json")),
    ("Get-Item.json", include_str!("../../specs/Get-Item.json")),
    (
        "Get-ItemProperty.json",
        include_str!("../../specs/Get-ItemProperty.json"),
    ),
    ("Get-Job.json", include_str!("../../specs/Get-Job.json")),
    (
        "Get-LocalUser.json",
        include_str!("../../specs/Get-LocalUser.json"),
    ),
    (
        "Get-Location.json",
        include_str!("../../specs/Get-Location.json"),
    ),
    (
        "Get-Module.json",
        include_str!("../../specs/Get-Module.json"),
    ),
    (
        "Get-NetAdapter.json",
        include_str!("../../specs/Get-NetAdapter.json"),
    ),
    (
        "Get-NetIPAddress.json",
        include_str!("../../specs/Get-NetIPAddress.json"),
    ),
    (
        "Get-Process.json",
        include_str!("../../specs/Get-Process.json"),
    ),
    (
        "Get-ScheduledTask.json",
        include_str!("../../specs/Get-ScheduledTask.json"),
    ),
    (
        "Get-Service.json",
        include_str!("../../specs/Get-Service.json"),
    ),
    (
        "Get-Variable.json",
        include_str!("../../specs/Get-Variable.json"),
    ),
    (
        "Get-Volume.json",
        include_str!("../../specs/Get-Volume.json"),
    ),
    (
        "Get-WinEvent.json",
        include_str!("../../specs/Get-WinEvent.json"),
    ),
    (
        "Import-Module.json",
        include_str!("../../specs/Import-Module.json"),
    ),
    (
        "Install-Module.json",
        include_str!("../../specs/Install-Module.json"),
    ),
    (
        "Invoke-Command.json",
        include_str!("../../specs/Invoke-Command.json"),
    ),
    (
        "Invoke-RestMethod.json",
        include_str!("../../specs/Invoke-RestMethod.json"),
    ),
    (
        "Invoke-WebRequest.json",
        include_str!("../../specs/Invoke-WebRequest.json"),
    ),
    (
        "Measure-Object.json",
        include_str!("../../specs/Measure-Object.json"),
    ),
    ("Move-Item.json", include_str!("../../specs/Move-Item.json")),
    ("New-Item.json", include_str!("../../specs/New-Item.json")),
    (
        "New-ItemProperty.json",
        include_str!("../../specs/New-ItemProperty.json"),
    ),
    (
        "New-LocalUser.json",
        include_str!("../../specs/New-LocalUser.json"),
    ),
    ("Out-File.json", include_str!("../../specs/Out-File.json")),
    (
        "Receive-Job.json",
        include_str!("../../specs/Receive-Job.json"),
    ),
    (
        "Register-ScheduledTask.json",
        include_str!("../../specs/Register-ScheduledTask.json"),
    ),
    (
        "Remove-Item.json",
        include_str!("../../specs/Remove-Item.json"),
    ),
    (
        "Remove-ItemProperty.json",
        include_str!("../../specs/Remove-ItemProperty.json"),
    ),
    (
        "Resolve-DnsName.json",
        include_str!("../../specs/Resolve-DnsName.json"),
    ),
    (
        "Restart-Service.json",
        include_str!("../../specs/Restart-Service.json"),
    ),
    (
        "Select-Object.json",
        include_str!("../../specs/Select-Object.json"),
    ),
    (
        "Select-String.json",
        include_str!("../../specs/Select-String.json"),
    ),
    ("Set-Acl.json", include_str!("../../specs/Set-Acl.json")),
    (
        "Set-Content.json",
        include_str!("../../specs/Set-Content.json"),
    ),
    (
        "Set-ExecutionPolicy.json",
        include_str!("../../specs/Set-ExecutionPolicy.json"),
    ),
    (
        "Set-ItemProperty.json",
        include_str!("../../specs/Set-ItemProperty.json"),
    ),
    (
        "Set-Location.json",
        include_str!("../../specs/Set-Location.json"),
    ),
    (
        "Set-Variable.json",
        include_str!("../../specs/Set-Variable.json"),
    ),
    (
        "Sort-Object.json",
        include_str!("../../specs/Sort-Object.json"),
    ),
    ("Start-Job.json", include_str!("../../specs/Start-Job.json")),
    (
        "Start-Process.json",
        include_str!("../../specs/Start-Process.json"),
    ),
    (
        "Start-Service.json",
        include_str!("../../specs/Start-Service.json"),
    ),
    ("Stop-Job.json", include_str!("../../specs/Stop-Job.json")),
    (
        "Stop-Process.json",
        include_str!("../../specs/Stop-Process.json"),
    ),
    (
        "Stop-Service.json",
        include_str!("../../specs/Stop-Service.json"),
    ),
    (
        "Test-Connection.json",
        include_str!("../../specs/Test-Connection.json"),
    ),
    ("Test-Path.json", include_str!("../../specs/Test-Path.json")),
    (
        "Unregister-ScheduledTask.json",
        include_str!("../../specs/Unregister-ScheduledTask.json"),
    ),
    (
        "Where-Object.json",
        include_str!("../../specs/Where-Object.json"),
    ),
    ("alias.json", include_str!("../../specs/alias.json")),
    ("apt-get.json", include_str!("../../specs/apt-get.json")),
    ("apt.json", include_str!("../../specs/apt.json")),
    ("artisan.json", include_str!("../../specs/artisan.json")),
    ("awk.json", include_str!("../../specs/awk.json")),
    ("black.json", include_str!("../../specs/black.json")),
    ("blkid.json", include_str!("../../specs/blkid.json")),
    ("bun.json", include_str!("../../specs/bun.json")),
    ("call.json", include_str!("../../specs/call.json")),
    ("cargo.json", include_str!("../../specs/cargo.json")),
    ("cd.json", include_str!("../../specs/cd.json")),
    ("celery.json", include_str!("../../specs/celery.json")),
    ("chkdsk.json", include_str!("../../specs/chkdsk.json")),
    ("chmod.json", include_str!("../../specs/chmod.json")),
    ("choco.json", include_str!("../../specs/choco.json")),
    ("chown.json", include_str!("../../specs/chown.json")),
    ("clang.json", include_str!("../../specs/clang.json")),
    ("cls.json", include_str!("../../specs/cls.json")),
    ("cmake.json", include_str!("../../specs/cmake.json")),
    (
        "code-insiders.json",
        include_str!("../../specs/code-insiders.json"),
    ),
    ("code.json", include_str!("../../specs/code.json")),
    ("comp.json", include_str!("../../specs/comp.json")),
    ("composer.json", include_str!("../../specs/composer.json")),
    ("conda.json", include_str!("../../specs/conda.json")),
    ("copy.json", include_str!("../../specs/copy.json")),
    ("cp.json", include_str!("../../specs/cp.json")),
    ("curl.json", include_str!("../../specs/curl.json")),
    ("del.json", include_str!("../../specs/del.json")),
    ("deno.json", include_str!("../../specs/deno.json")),
    ("df.json", include_str!("../../specs/df.json")),
    ("dig.json", include_str!("../../specs/dig.json")),
    ("dir.json", include_str!("../../specs/dir.json")),
    ("diskpart.json", include_str!("../../specs/diskpart.json")),
    (
        "django-admin.json",
        include_str!("../../specs/django-admin.json"),
    ),
    ("dnf.json", include_str!("../../specs/dnf.json")),
    ("docker.json", include_str!("../../specs/docker.json")),
    ("dpkg.json", include_str!("../../specs/dpkg.json")),
    ("du.json", include_str!("../../specs/du.json")),
    ("eslint.json", include_str!("../../specs/eslint.json")),
    ("expand.json", include_str!("../../specs/expand.json")),
    ("export.json", include_str!("../../specs/export.json")),
    ("fc.json", include_str!("../../specs/fc.json")),
    ("fd.json", include_str!("../../specs/fd.json")),
    ("find.json", include_str!("../../specs/find.json")),
    ("findstr.json", include_str!("../../specs/findstr.json")),
    (
        "firewall-cmd.json",
        include_str!("../../specs/firewall-cmd.json"),
    ),
    ("flake8.json", include_str!("../../specs/flake8.json")),
    ("flask.json", include_str!("../../specs/flask.json")),
    ("flatpak.json", include_str!("../../specs/flatpak.json")),
    ("free.json", include_str!("../../specs/free.json")),
    ("gcc.json", include_str!("../../specs/gcc.json")),
    ("gh.json", include_str!("../../specs/gh.json")),
    ("git.json", include_str!("../../specs/git.json")),
    ("godot.json", include_str!("../../specs/godot.json")),
    ("godot4.json", include_str!("../../specs/godot4.json")),
    ("gpresult.json", include_str!("../../specs/gpresult.json")),
    ("gpupdate.json", include_str!("../../specs/gpupdate.json")),
    ("gradle.json", include_str!("../../specs/gradle.json")),
    ("grep.json", include_str!("../../specs/grep.json")),
    ("gunicorn.json", include_str!("../../specs/gunicorn.json")),
    (
        "hostnamectl.json",
        include_str!("../../specs/hostnamectl.json"),
    ),
    ("htop.json", include_str!("../../specs/htop.json")),
    ("ip.json", include_str!("../../specs/ip.json")),
    ("ipconfig.json", include_str!("../../specs/ipconfig.json")),
    ("jar.json", include_str!("../../specs/jar.json")),
    ("java.json", include_str!("../../specs/java.json")),
    ("javac.json", include_str!("../../specs/javac.json")),
    ("javadoc.json", include_str!("../../specs/javadoc.json")),
    ("jcmd.json", include_str!("../../specs/jcmd.json")),
    ("jlink.json", include_str!("../../specs/jlink.json")),
    (
        "journalctl.json",
        include_str!("../../specs/journalctl.json"),
    ),
    ("jpackage.json", include_str!("../../specs/jpackage.json")),
    ("jps.json", include_str!("../../specs/jps.json")),
    ("jq.json", include_str!("../../specs/jq.json")),
    ("jshell.json", include_str!("../../specs/jshell.json")),
    ("jstat.json", include_str!("../../specs/jstat.json")),
    ("jupyter.json", include_str!("../../specs/jupyter.json")),
    ("keytool.json", include_str!("../../specs/keytool.json")),
    ("kill.json", include_str!("../../specs/kill.json")),
    ("kubectl.json", include_str!("../../specs/kubectl.json")),
    ("laravel.json", include_str!("../../specs/laravel.json")),
    ("less.json", include_str!("../../specs/less.json")),
    ("ls.json", include_str!("../../specs/ls.json")),
    ("lsblk.json", include_str!("../../specs/lsblk.json")),
    ("make.json", include_str!("../../specs/make.json")),
    ("mamba.json", include_str!("../../specs/mamba.json")),
    ("mkdir.json", include_str!("../../specs/mkdir.json")),
    ("more.json", include_str!("../../specs/more.json")),
    ("mount.json", include_str!("../../specs/mount.json")),
    ("move.json", include_str!("../../specs/move.json")),
    ("mv.json", include_str!("../../specs/mv.json")),
    ("mvn.json", include_str!("../../specs/mvn.json")),
    ("mypy.json", include_str!("../../specs/mypy.json")),
    ("nano.json", include_str!("../../specs/nano.json")),
    ("net.json", include_str!("../../specs/net.json")),
    ("netsh.json", include_str!("../../specs/netsh.json")),
    ("next.json", include_str!("../../specs/next.json")),
    ("nft.json", include_str!("../../specs/nft.json")),
    ("ninja.json", include_str!("../../specs/ninja.json")),
    ("node.json", include_str!("../../specs/node.json")),
    ("npm.json", include_str!("../../specs/npm.json")),
    ("npx.json", include_str!("../../specs/npx.json")),
    ("nvm.json", include_str!("../../specs/nvm.json")),
    ("opencode.json", include_str!("../../specs/opencode.json")),
    ("pacman.json", include_str!("../../specs/pacman.json")),
    ("php.json", include_str!("../../specs/php.json")),
    ("phpstan.json", include_str!("../../specs/phpstan.json")),
    ("phpunit.json", include_str!("../../specs/phpunit.json")),
    ("ping.json", include_str!("../../specs/ping.json")),
    ("pint.json", include_str!("../../specs/pint.json")),
    ("pip.json", include_str!("../../specs/pip.json")),
    ("pip3.json", include_str!("../../specs/pip3.json")),
    ("pipenv.json", include_str!("../../specs/pipenv.json")),
    ("pipx.json", include_str!("../../specs/pipx.json")),
    ("pnpm.json", include_str!("../../specs/pnpm.json")),
    ("podman.json", include_str!("../../specs/podman.json")),
    ("poetry.json", include_str!("../../specs/poetry.json")),
    (
        "powershell.json",
        include_str!("../../specs/powershell.json"),
    ),
    ("prettier.json", include_str!("../../specs/prettier.json")),
    ("ps.json", include_str!("../../specs/ps.json")),
    ("psalm.json", include_str!("../../specs/psalm.json")),
    ("pwsh.json", include_str!("../../specs/pwsh.json")),
    ("pyenv.json", include_str!("../../specs/pyenv.json")),
    ("pytest.json", include_str!("../../specs/pytest.json")),
    ("python.json", include_str!("../../specs/python.json")),
    ("python3.json", include_str!("../../specs/python3.json")),
    ("reg.json", include_str!("../../specs/reg.json")),
    ("rg.json", include_str!("../../specs/rg.json")),
    ("rm.json", include_str!("../../specs/rm.json")),
    ("robocopy.json", include_str!("../../specs/robocopy.json")),
    ("rpm.json", include_str!("../../specs/rpm.json")),
    ("rsync.json", include_str!("../../specs/rsync.json")),
    ("ruff.json", include_str!("../../specs/ruff.json")),
    ("rustc.json", include_str!("../../specs/rustc.json")),
    ("sc.json", include_str!("../../specs/sc.json")),
    ("schtasks.json", include_str!("../../specs/schtasks.json")),
    ("scoop.json", include_str!("../../specs/scoop.json")),
    ("scp.json", include_str!("../../specs/scp.json")),
    ("sed.json", include_str!("../../specs/sed.json")),
    ("setx.json", include_str!("../../specs/setx.json")),
    ("snap.json", include_str!("../../specs/snap.json")),
    ("source.json", include_str!("../../specs/source.json")),
    ("ss.json", include_str!("../../specs/ss.json")),
    ("ssh.json", include_str!("../../specs/ssh.json")),
    ("start.json", include_str!("../../specs/start.json")),
    ("symfony.json", include_str!("../../specs/symfony.json")),
    ("systemctl.json", include_str!("../../specs/systemctl.json")),
    (
        "systeminfo.json",
        include_str!("../../specs/systeminfo.json"),
    ),
    ("tar.json", include_str!("../../specs/tar.json")),
    ("taskkill.json", include_str!("../../specs/taskkill.json")),
    ("tasklist.json", include_str!("../../specs/tasklist.json")),
    ("tauri.json", include_str!("../../specs/tauri.json")),
    ("tmux.json", include_str!("../../specs/tmux.json")),
    ("touch.json", include_str!("../../specs/touch.json")),
    ("tox.json", include_str!("../../specs/tox.json")),
    ("tracert.json", include_str!("../../specs/tracert.json")),
    ("tree.json", include_str!("../../specs/tree.json")),
    ("tsc.json", include_str!("../../specs/tsc.json")),
    ("type.json", include_str!("../../specs/type.json")),
    ("ufw.json", include_str!("../../specs/ufw.json")),
    ("umount.json", include_str!("../../specs/umount.json")),
    ("unalias.json", include_str!("../../specs/unalias.json")),
    ("uname.json", include_str!("../../specs/uname.json")),
    ("useradd.json", include_str!("../../specs/useradd.json")),
    ("usermod.json", include_str!("../../specs/usermod.json")),
    ("uv.json", include_str!("../../specs/uv.json")),
    ("uvicorn.json", include_str!("../../specs/uvicorn.json")),
    ("vim.json", include_str!("../../specs/vim.json")),
    (
        "virtualenv.json",
        include_str!("../../specs/virtualenv.json"),
    ),
    ("vite.json", include_str!("../../specs/vite.json")),
    ("webpack.json", include_str!("../../specs/webpack.json")),
    ("wget.json", include_str!("../../specs/wget.json")),
    ("where.json", include_str!("../../specs/where.json")),
    ("winget.json", include_str!("../../specs/winget.json")),
    ("wmic.json", include_str!("../../specs/wmic.json")),
    ("wsl.json", include_str!("../../specs/wsl.json")),
    ("xcopy.json", include_str!("../../specs/xcopy.json")),
    ("yarn.json", include_str!("../../specs/yarn.json")),
    ("yq.json", include_str!("../../specs/yq.json")),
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

    /// Looks up a command spec by primary name or alias, honoring shell/platform filters.
    pub fn get_for_shell(
        &self,
        command: &str,
        shell: crate::shell::ShellContext,
    ) -> Option<&CommandSpec> {
        if let Some(spec) = self.specs.get(command)
            && shell.allows(&spec.shells, &spec.platforms)
        {
            return Some(spec);
        }
        self.specs.values().find(|spec| {
            spec.aliases.iter().any(|a| a.eq_ignore_ascii_case(command))
                && shell.allows(&spec.shells, &spec.platforms)
        })
    }

    /// Returns all specs applicable to `shell` in deterministic command-name order.
    pub fn all_for_shell(
        &self,
        shell: crate::shell::ShellContext,
    ) -> impl Iterator<Item = &CommandSpec> {
        self.specs
            .values()
            .filter(move |spec| shell.allows(&spec.shells, &spec.platforms))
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
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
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
