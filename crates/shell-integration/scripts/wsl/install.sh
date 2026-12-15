#!/usr/bin/env sh
# SourisTerminal WSL integration installer.
# Installs integration scripts inside the WSL distro with restrictive permissions
# (0700 directory, 0600 files) without modifying any user dotfiles.

set -eu
umask 077

TARGET_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/souris-terminal/shell-integration"
mkdir -p "$TARGET_DIR/bash" "$TARGET_DIR/zsh"
chmod 700 "$TARGET_DIR" "$TARGET_DIR/bash" "$TARGET_DIR/zsh"

if [ -n "${SOURIS_BASH_SCRIPT_B64:-}" ]; then
    printf '%s' "$SOURIS_BASH_SCRIPT_B64" | base64 -d > "$TARGET_DIR/bash/integration.sh"
    chmod 600 "$TARGET_DIR/bash/integration.sh"
fi

if [ -n "${SOURIS_ZSH_SCRIPT_B64:-}" ]; then
    printf '%s' "$SOURIS_ZSH_SCRIPT_B64" | base64 -d > "$TARGET_DIR/zsh/integration.zsh"
    chmod 600 "$TARGET_DIR/zsh/integration.zsh"
fi

printf '%s\n' "$TARGET_DIR"
