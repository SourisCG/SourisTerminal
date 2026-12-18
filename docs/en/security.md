# Security Policy & Threat Model

> [Versión en español](../es/security.md)

SourisTerminal treats terminal output, clipboard contents, file names, completion specs, and embedded images as **untrusted input**.

## Threat Model & Defenses

| Threat Surface | Policy & Defense | Verification Tests |
| --- | --- | --- |
| **OSC 52 clipboard** | Writes allowed by default (1 MiB cap) for `tmux`/`neovim`; **reads denied by default** (`osc52_allow_read = false`), displaying a localized warning banner (`security-osc52-denied`) if a process attempts to read. | `terminal-core/tests/security_osc52.rs` |
| **Bracketed paste** | Sanitized prior to PTY write: strips C0/C1 control sequences and embedded `ESC[201~`/`ESC[200~` breakouts, normalizes line endings, chunks large writes (`4 KiB`). | `terminal-core/tests/security_paste.rs` |
| **Untrusted metadata** | Window titles (OSC 0/2), CWD (OSC 7), command lines (OSC 133;C), filenames, and spec descriptions strip control & bidi override characters, safely percent-decode, and truncate lengths; never passed to shell `eval`. | `terminal-core/tests/security_sanitize.rs` |
| **Git branch names** | Branch/ref names read from `.git` refs are sanitized and length-bounded; option-like (`-…`) and malformed names are rejected for switching; branch-switch commands quote arguments for POSIX, PowerShell, or cmd (`cmd` rejects unsafe characters) and are executed as ordinary blocks through the PTY, never via string-built shell evaluation. | `terminal-core/tests/git.rs`, `ui/tests/git_branch.rs` |
| **OSC 8 hyperlinks** | Opened only on explicit click; strict scheme allowlist (`http`, `https`, and `file` only with explicit confirmation). Arbitrary schemes (`javascript:`, `cmd:`, `ssh:`, `data:`) are denied. | `terminal-core/tests/security_sanitize.rs` |
| **Shell integration** | Never modifies user dotfiles; session wrapper dirs/files created with Unix `0700`/`0600` permissions and removed on drop; WSL installer enforces `umask 077`. | `shell-integration/tests/security_permissions.rs` |
| **Command history** | Used only for ↑/↓ recency navigation (never autocomplete). Parameterized SQLite queries only, Unix `0700` dir / `0600` DB file, live enable/disable, default retention 10,000 (`history_max_entries`), Clear history deletes memory + rows, zero logging of command text, zero network transmission, never auto-executed. *Note*: inline secrets typed in commands can be recorded like standard shell history unless disabled. | `command-history/tests/security_sql.rs`, `persistence.rs`, `management.rs` |
| **Configuration file** | Saved with Unix `0700` dir / `0600` file permissions; numeric bounds clamped on load. | `app/tests/config.rs` |
| **Completion specs (JSON v1)** | Strictly declarative data (`#[serde(deny_unknown_fields)]`), never executes scripts; caps file size (`512 KiB`), JSON depth (`16`), subcommand depth (`6`), total entries (`10,000`), validates shell/platform/alias lists, strips control/bidi from descriptions; bad files show localized warning (`error-spec-invalid`) without crashing. | `completion/tests/security_specs.rs`, `spec_registry.rs`, `shell_filtering.rs` |
| **Embedded images** | Payload (`16 MiB`), dimension (`4096×4096`), and total pixel (`16,777,216`) bounds enforced before decoding; Sixel/Kitty image support is **not advertised in DA1** until sprite drawing is enabled. | `terminal-core/tests/security_limits.rs` |
| **Password prompts** | Detected only outside alternate screen; input stays in the masked bottom dock as `*`, is never echoed to the grid, stored in history/blocks/logs, or copyable to the clipboard. | `terminal-core/tests/password_prompt.rs` |
| **Memory & supply chain** | `#![forbid(unsafe_code)]` across **all 9 workspace crates** (zero `unsafe` blocks in workspace source); pinned `Cargo.lock`; `cargo deny check` enforcing GPL-3.0-compatible dependency licenses, security advisories, and explicit ban on `tokio` for Linux & Windows targets. | `deny.toml` + CI `cargo deny check` |
