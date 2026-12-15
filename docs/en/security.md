# Security Policy & Threat Model

> [Versión en español](../es/security.md)

SourisTerminal treats terminal output, clipboard contents, file names, completion specs, and embedded images as **untrusted input**.

## Threat Model & Defenses

| Threat Surface | Policy & Defense |
| --- | --- |
| **OSC 52 clipboard** | Writes allowed by default (with 1 MiB cap) for `tmux`/`neovim`; **reads denied by default** and require explicit opt-in in config (`osc52_allow_read = false`). |
| **Bracketed paste** | Sanitized before writing to PTY: strips C0/C1 control sequences and embedded `ESC[201~`/`ESC[200~` breakouts, normalizes line endings, chunks large pastes. |
| **Untrusted metadata** | Window titles (OSC 0/2), CWD (OSC 7), command lines (OSC 133;C), filenames, and spec descriptions strip control/bidi override characters, safely percent-decode, and enforce length caps; never passed to shell `eval`. |
| **OSC 8 hyperlinks** | Opened only on explicit user click; strict scheme allowlist (`http`, `https`, and `file` only with explicit confirmation). Arbitrary schemes (`javascript:`, `cmd:`, etc.) are denied. |
| **Shell integration** | Never edits user dotfiles; temporary wrapper scripts use restrictive Unix permissions (`0700` dirs, `0600` files) and are cleaned up on exit. |
| **Command history** | Parameterized SQLite queries only, `0600` DB file / `0700` dir on Linux, opt-out toggle, retention cap, zero network transmission, never logged, never auto-executed. Note: like shell history files, commands containing inline secrets may be recorded unless disabled. |
| **Completion specs (JSON v1)** | Pure declarative data — never executes scripts or commands. Strict schema validation, file size, JSON nesting depth, and entry count caps; malformed user specs produce localized warnings without crashing. |
| **Embedded images** | Strict payload byte cap (16 MiB), width/height cap (4096×4096), and total pixel cap enforced prior to decoding off the UI thread. Image support is not advertised until sprite rendering is active. |
| **Memory & supply chain** | `#![forbid(unsafe_code)]` across workspace crates (any justified platform `unsafe` must be isolated and audited), pinned `Cargo.lock`, Apache-2.0 compatible dependency policy enforced via `deny.toml` (`cargo deny check`), and `tokio` explicitly banned. |
