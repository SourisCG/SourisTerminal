# Shell Integration

> [Versión en español](../es/shell-integration.md)

SourisTerminal integrates with interactive shells **without modifying any user dotfiles** (`~/.bashrc`, `~/.zshrc`, `$PROFILE`, etc.). All wrapper files are materialized per session in a private temporary directory with strict Unix permissions (`0700` directories, `0600` files) and cleaned up automatically when the session ends.

## Protocol Markers

`OscTap` (`crates/terminal-core/src/protocol/osc_tap.rs`) scans the raw PTY stream without interfering with `rio-vt`:

- `OSC 133;A` — Prompt start (records starting grid row).
- `OSC 133;B` — Prompt end / input start (captures styled prompt cells from A→B and transitions to `PromptReady`).
- `OSC 133;C[;cmdline=<text>]` — Pre-execution (sanitizes cmdline, starts a `CommandBlock`, masks A→C, switches keyboard immediately to raw PTY mode).
- `OSC 133;D[;exit_code]` — Command finished (records exit status & duration on active block).
- `OSC 7;file://<host>/<path>` — Working directory notification (safely percent-decoded & sanitized).
- `OSC 7337;shell=<flavor>` & `OSC 7337;ps2=0|1` — Private SourisTerminal namespace for shell flavor and continuation prompt state.

## Supported Shells (v1)

| Shell | Launch Mechanism | Multiline Submission | Limitations / Notes |
| --- | --- | --- | --- |
| **bash** (Linux & WSL) | `--rcfile <temp>/integration.sh -i` (sources `/etc/bash.bashrc` and `~/.bashrc`) | Bracketed paste (`ESC[200~...ESC[201~\r`) | Uses `PROMPT_COMMAND` wrapper + `PS0`/`PS1`/`PS2` markers, preserving user `PROMPT_COMMAND` (string or array), `$?`, and modified `.bashrc`/profile hooks. |
| **zsh** (Linux & WSL) | Temporary `ZDOTDIR` wrapper preserving user `.zshenv` changes to `ZDOTDIR` and sourcing user `.zshenv`/`.zshrc` | Bracketed paste (`ESC[200~...ESC[201~\r`) | Uses `add-zsh-hook precmd` & `preexec` + `PROMPT`/`PROMPT2`. |
| **PowerShell 7 (`pwsh`)** | `-NoLogo -NoExit -ExecutionPolicy Bypass -File <temp>/integration.ps1` (loads user `$PROFILE`) | Bracketed paste | Wraps `prompt` and `PSConsoleHostReadLine` without overriding user PSReadLine key bindings; missing markers fall back to raw mode. |
| **Windows PowerShell 5.1** | Same wrapper script (`PSEdition` auto-detected) | `PowerShell5Fallback` (`\r\n` normalization when bracketed paste unavailable) | Tested fallback path avoiding PSReadLine quirks. |
| **WSL** | Copies scripts inside distro via `install.sh` (`umask 077`, `0700`/`0600`) + spawns via `wsl.exe` | Bracketed paste | UNC paths (`\\wsl.localhost\<distro>\...`) mapped for completion. |
| **cmd.exe (best-effort)** | Session `PROMPT` set to `$E]133;A$E\$P$G$E]133;B$E\` | `CmdFallback` (` & ` join) | No native pre-exec hook or reliable exit code without optional external tools like Clink. |

*`fish` is intentionally out of scope for v1 and runs cleanly in 100% native raw terminal mode.*


## Modified Profiles & Fallbacks

- User dotfiles are sourced unchanged; SourisTerminal never shadows shell builtins such as `source`/`.`.
- Custom prompt frameworks, dynamic `PS1`/`PROMPT` updates, `PROMPT_COMMAND` arrays or strings, aliases, and `.zshenv` overrides of `ZDOTDIR` are supported by integration fixtures.
- If markers are missing or a shell cannot provide reliable pre-exec hooks, the pane automatically remains in 100% raw PTY mode so typing and TUIs never block.
- WSL sessions install scripts inside the distro with `0700`/`0600` permissions and launch bash or zsh with the appropriate wrapper; `cmd.exe` remains documented as best-effort.
- If `ble.sh` is already installed and attached by the user profile, SourisTerminal hooks into `_ble_edit_PROMPT_COMMAND` after user prompt hooks (e.g. oh-my-posh) and forces a prompt rebuild instead of disabling or skipping `ble.sh`; dotfiles are never edited.
