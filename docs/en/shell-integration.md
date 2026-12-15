# Shell Integration

> [Versión en español](../es/shell-integration.md)

## Protocol

SourisTerminal tracks shell lifecycle using:
- **OSC 133 (`A`, `B`, `C`, `D`)**: Prompt start, prompt end/input start, command pre-exec (with optional cmdline), and command completion (with exit code).
- **OSC 7**: Sanitized working directory notifications.
- **OSC 7337**: SourisTerminal private namespace for auxiliary state (`ps2=0|1`, `shell=<flavor>`).

## Non-Invasive Target Shells (v1)

SourisTerminal never modifies user dotfiles:
- **bash** (Linux & WSL): launched with a temporary `--rcfile` wrapper that sources the user's `~/.bashrc` and installs prompt/preexec hooks.
- **zsh** (Linux & WSL): launched with a temporary `ZDOTDIR` wrapper delegating to the user's original `ZDOTDIR`/`$HOME` dotfiles.
- **PowerShell 7 (`pwsh`) & Windows PowerShell 5.1**: loads user `$PROFILE` then registers prompt and PSReadLine hooks, with multiline submission fallbacks for PS 5.1.
- **WSL**: copies integration scripts with restrictive permissions (`0700`/`0600`) inside the distro and spawns via `wsl.exe`.
- **cmd.exe (best-effort)**: configures session `PROMPT` with `$E]133;A$E\...$E]133;B$E\`; exit codes are not reliably available without external hooks like Clink.

*Full hook scripts, row-alignment notes, and per-shell tests are completed in Phase 3.*
