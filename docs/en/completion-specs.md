# Completion Engine & Declarative JSON v1 Specs

> [Versión en español](../es/completion-specs.md)

## Completion Sources & Ranking

`crates/completion` combines four structured sources on a cancellable background worker (`AtomicU64` generation per keystroke + `20 ms` filesystem debounce), with an instant zero-I/O in-memory fast path for specs:

1. **JSON v1 Specs**: Nested subcommands, flags (`-f`, `--flag`), and typed arguments (`none`, `string`, `file`, `directory`, `executable`, `choice`) scored via `nucleo-matcher`.
   - **Git Branches** (dynamic source): in branch-argument positions for `git checkout`, `switch`, `merge`, `rebase`, `cherry-pick`, `reset`, `branch -d/-D/-m/-M/-c/-C/--delete/--move/--copy/--set-upstream-to` and ref commands, reports cached local and remote branches read from `.git` refs/`packed-refs` (`HEAD`, loose refs, worktrees). Current/local branches rank ahead of remotes; fuzzy scoring uses `nucleo-matcher`; generic path completion is suppressed in branch position (routes still complete after `checkout --`). New-branch forms (`checkout -b`, `switch -c`) do not suggest existing branches. For `git switch`, a unique remote-only branch inserts its local tracking name; other ref-taking commands insert the full `origin/branch` ref.
3. **Filesystem Paths**: Non-recursive bounded directory listing (max 512 entries, short-TTL cache, symlink-loop safe, hidden-file `.` filter, `~/` expansion, Windows WSL `\\wsl.localhost\<distro>\...` UNC mapping). In WSL panes relative/absolute/`~/` completion stays in Linux path space (`/` separators and Linux `$HOME`) while host reads go through `\\wsl.localhost\<distro>\...`. Paths are only suggested when a spec declares a `file`/`directory` argument or the current token is an explicit path (`/`, `\`, `.`, `./`, `~/`, `C:\`); unknown commands never fall back to listing the current directory.
4. **PATH Executables**: Cached `PATH` scan respecting Unix `+x` bits and Windows `PATHEXT` (`.EXE`, `.CMD`, `.BAT`, `.PS1`, `.COM`), scored via `nucleo-matcher`. WSL panes scan the distro's Linux `PATH` via UNC and never offer Windows host executables; Windows host `PATH` names dedupe case-insensitively.

Command-line parsing and quoting are shell-aware: POSIX escaping for bash/zsh/WSL, backtick and doubled single quotes for PowerShell, caret escaping and `&` command separators for `cmd` (with `2>&1`/`&>` redirections preserved), and backslashes stay literal in Windows paths. Accepted paths, executables and branches containing spaces or metacharacters are quoted for the target shell; directory completion preserves the typed separator and defaults to `\` for native PowerShell/cmd and `/` for POSIX/WSL.

Priority order is `GitBranch → Spec → Path → Executable`. Candidates are deduplicated across sources by resulting command line while preserving the highest-priority source metadata. Command history is intentionally **not** a completion source: it is used only by classic ↑/↓ recency navigation.

## Keyboard Interaction

- **Typing**: Updates ghost text immediately from in-memory sources and refreshes popup asynchronously.
- **`Ctrl+Space`**: Explicitly opens the completion popup (shows localized empty state if no suggestions match).
- **`Up` / `Down`**: Navigates popup rows (always takes priority over prompt Up/Down history while popup is open).
- **`Tab` / `Enter` (when popup open) / `Right` (at end with ghost text)**: Accepts the selected suggestion.
- **`Esc`**: Dismisses the popup without altering input.
- **Display**: Popup rows show only the candidate text to insert. Kind and description are displayed in a hover tooltip only (VS Code-style), never inline in the row or persistent footer.
- **Popup scrolling**: When candidates exceed the visible row budget, the popup renders a vertical scrollbar, supports mouse wheel scrolling over the list, and reserves footer height so key hints stay visible.
- **Responsive hover detail**: The hover card scales with the window width/height, wraps descriptions to fit, and switches the description body to an internal scrollable area with its own scrollbar when a description is too tall.

## Authoring Custom JSON v1 Specs

Drop `.json` files in:
- **Linux**: `~/.config/souris-terminal/completions/*.json`
- **Windows**: `%APPDATA%\SourisTerminal\config\completions\*.json`

User specs deep-merge on top of bundled specs (which cover 240+ commands across Linux/Windows shells and developer ecosystems) so you can add custom subcommands or flags without duplicating the entire file.

Optional root fields: `kind` (`command`, `builtin`, `cmdlet`, `alias`), `shells` (`bash`, `zsh`, `pwsh`, `powershell`, `cmd`, `wsl-bash`, `wsl-zsh`, `wsl`), `platforms` (`linux`, `windows`, `wsl`) and `aliases`. Specs with `shells`/`platforms` are filtered against the detected pane shell before suggesting candidates.

### Schema Example

```json
{
  "version": 1,
  "command": "git",
  "description": "Distributed version control",
  "flags": [
    { "names": ["-C"], "arg": "directory", "description": "Run in another path" }
  ],
  "subcommands": {
    "commit": {
      "description": "Record changes",
      "flags": [
        { "names": ["-m", "--message"], "arg": "string", "description": "Commit message" },
        { "names": ["--amend"], "arg": "none", "description": "Amend the last commit" }
      ],
      "args": [{ "type": "file" }]
    }
  }
}
```

### Security & Validation Guarantees

- **Pure data only**: Specs never execute shell commands or scripts; unknown fields are strictly rejected (`#[serde(deny_unknown_fields)]`).
- **Hard bounds**: Max file size `512 KiB`, max JSON nesting depth `16`, max subcommand depth `6`, max `10,000` entries per file, control/bidi characters stripped from descriptions.
- **Fault isolation**: Invalid user spec files emit a localized warning (`error-spec-invalid`) and are skipped without crashing the terminal.


## Shell-Aware Filtering & Bundled Command Corpus

- Every completion query carries the active pane's shell context (`bash`, `zsh`, `pwsh`, `powershell`, `cmd`, WSL bash/zsh, and the host platform). Specs declare optional `shells`, `platforms`, `kind` (`command`, `builtin`, `cmdlet`, `alias`) and `aliases`.
- PowerShell cmdlets appear only in PowerShell, cmd builtins only in cmd, and POSIX builtins only in bash/zsh/WSL; WSL accepts both `linux` and `wsl` platform specs (so `dnf`/`systemctl`/`apt` stay available) while rejecting `windows`-only specs. External CLI specs stay visible across shells when applicable. If the shell cannot be detected, only shell-agnostic executable/path suggestions are shown.
- The bundled corpus now covers 240+ commands with complete subcommands/flags/choices: git, gh, dnf, apt, pacman/rpm/dpkg/snap, flatpak, systemctl/journalctl, Linux core/system tools, cargo, npm/pnpm/yarn/bun/deno/node, maven, gradle, tauri, godot, VS Code (`code`/`code-insiders`), opencode, Java tools, Python (`python`, pip/pipx/poetry/uv/pyenv/pytest/ruff/mypy/black/tox/flask/django-admin, pipenv/conda/mamba/uvicorn/gunicorn/celery/jupyter), PHP (php/composer/artisan/laravel/phpunit/phpstan/psalm/pint/symfony), JS tooling (`npx`, `tsc`, `eslint`, `prettier`, `webpack`, `nvm`), PowerShell cmdlets (files, processes, services, jobs, networking, disks, users, archives, CIM, scheduled tasks) and Windows cmd/admin tools including `winget`, `choco`, `scoop`, and `wsl`.
- PATH executable scanning augments the process PATH with common user tool directories (`~/.local/bin`, `~/.cargo/bin`, pnpm/go/deno/bun locations, `%APPDATA%\npm`); WSL panes scan `wsl_path` directories reported by the distro wrapper instead.
- Command-line parsing unwraps leading assignments and wrappers (`sudo`, `doas`, `env`, `command`, `exec`, `nohup`, `time`, `nice`, `ionice`, `timeout`, `stdbuf`, `xargs`, `setsid`) so `sudo dnf install pkg --opt` completes the effective `dnf` command and its nested subcommands/flags. Flags work before/after positional arguments, `--flag=value` completes choice values in place, and `--` disables flag suggestions while positional/file completion continues.
