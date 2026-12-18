# Development Guide (Linux & Windows)

> [Versión en español](../es/development.md)

## Prerequisites

### Common
- Rust `stable` toolchain (minimum supported Rust version: **1.98**, edition **2024**; `rust-toolchain.toml` selects `stable` with `rustfmt` and `clippy`).
- [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/) (`cargo install cargo-deny`) for license, advisory, and dependency ban checks.

### Linux (Wayland / X11 + wgpu)
Install system development libraries required by GPUI (`=0.3.0`):

**Ubuntu / Debian**:
```bash
sudo apt-get update
sudo apt-get install -y \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libfontconfig1-dev libfreetype-dev libvulkan-dev libasound2-dev pkg-config
```

**Fedora**:
```bash
sudo dnf install -y \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel \
  libxcb-devel fontconfig-devel freetype-devel vulkan-loader-devel alsa-lib-devel pkgconf-pkg-config
```

### Windows (Win32 + DirectWrite + Direct3D 11)
- **Visual Studio 2022 Build Tools** (Desktop development with C++ workload).
- **Windows 10/11 SDK** (provides DirectWrite, Direct3D 11, and `fxc.exe` shader compiler required for release builds of GPUI's Windows renderer).
- Verify `fxc.exe` is discoverable on `PATH` or via the standard Windows Kits SDK directory when building `--release`.

## Common Commands

```bash
# Format verification
cargo fmt --all -- --check

# Strict lint gate (warnings are errors)
cargo clippy --workspace --all-targets -- -D warnings

# Run the entire test suite (all tests live under crates/*/tests/)
cargo test --workspace

# Verify licenses, advisories, and banned crates (including no tokio)
cargo deny check

# Build optimized release binaries
cargo build --release --workspace

# Smoke-check CLI flags without launching a window
cargo run --bin souris-terminal -- --version
cargo run --bin souris-terminal -- --check-config
cargo run --bin souris-terminal -- --dump-default-config
```

## Repository Rules

- **Lean `target/` footprint**: `[profile.dev]` and `[profile.bench]` use `debug = "line-tables-only"` for workspace crates and `debug = false` for external dependencies, reducing `target/` size by ~80% and speeding up linking while preserving file/line panic backtraces and profiling symbols. Run `cargo clean` periodically if switching Rust toolchains.

- **All code is in English**: identifiers, comments, doc comments, tests, scripts, JSON keys, internal errors, and git commit messages.
- **No inline tests in `src/`**: tests live exclusively under `crates/<crate>/tests/` and test through public crate APIs. Benchmarks live under `crates/<crate>/benches/`.
- **No hardcoded UI text**: every visible string is added to both `crates/i18n/locales/en.ftl` and `crates/i18n/locales/es.ftl` and registered in `MessageId`.
- **Mirrored bilingual docs**: update both `docs/en/` and `docs/es/` (and `README.md` / `README.es.md`) in the same phase commit.

## Prompt profile configuration

```toml
[prompt]
name = "Souris"
color = "#89b4fa"
symbol = "❯"
show_cwd = true
show_branch = true
```

These values are editable live from the Settings tab (gear button or `Ctrl+,`) and persisted to `config.toml`. Shell prompt profile customizations are ignored in the Warp-style blocks and bottom dock.


## Window configuration

```toml
[window]
columns = 116
rows = 24

[terminal]
start_directory = "current" # or "home"
show_previous_session = true # previous-session card in empty stream

# Optional shell overrides (top-level keys)
# shell = "/bin/zsh"
# shell = "wsl.exe"
# wsl_distro = "Ubuntu-22.04" # used when shell launches wsl.exe
```

Defaults open the app with a 116×24 terminal grid and start new tabs/splits in the active pane's current directory (`home` selects the user's home / Windows default folder). Both are editable live in Settings → Window and Settings → Terminal and are saved to `config.toml` on Linux (`~/.config/souris-terminal/config.toml`) and `%APPDATA%\SourisTerminal\config\config.toml` on Windows. WSL panes detect the distro from integration metadata (or the optional `wsl_distro` key, editable in Settings → Terminal), map Linux paths to UNC for Git/completion, scan the distro's Linux `PATH`, and inherit the Linux cwd in new tabs/splits. Right-clicking `+` opens explicit current-folder/home new-tab actions, and the tab-overflow pill opens a scrollable hidden-tab list that promotes the chosen tab to the first position. The OS window title follows the configured `[prompt] name` (`Souris` by default) and updates live from Settings → Prompt.

## Local sessions & workflows

- **Session journal**: finished block metadata (command, cwd, branch, duration, exit code, start timestamp — no output) is persisted to `~/.local/share/souris-terminal/sessions.json` on Linux and `%LOCALAPPDATA%\SourisTerminal\data\sessions.json` on Windows with `0700`/`0600` Unix permissions, retaining the last five sessions (up to 200 records each). Only recorded while `history_enabled = true`; Settings → History → Clear history also clears the journal. The previous-session card appears in an empty stream and can be dismissed or disabled via `[terminal] show_previous_session`.
- **Workflows**: place `workflows.json` at `~/.config/souris-terminal/workflows.json` (Linux) or `%APPDATA%\SourisTerminal\config\workflows.json` (Windows):

```json
{
  "workflows": [
    { "name": "Deploy", "description": "Restart deployment", "command": "kubectl rollout restart deploy/{{service}}" }
  ]
}
```

Workflows are validated/sanitized declarative templates (max 100, `{{parameter}}` placeholders); selecting one from the command palette (`Ctrl+Shift+P`) inserts its command directly or opens a focused parameter form, and **Reload workflows** reloads the file without restarting. Nothing is auto-executed.
