# SourisTerminal — English UI catalog

app-title = SourisTerminal
app-tagline = GPU-accelerated terminal with command blocks and smart completion

# Chrome & window controls
tab-new = New tab
tab-close = Close tab
tab-untitled = Terminal
tab-overflow-tooltip = Show hidden tabs ({ $count })
pane-split-right = Split right
pane-split-down = Split down
pane-close = Close pane
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close

# Menus & settings
menu-settings = Settings
settings-title = Preferences
settings-close = Close settings
settings-zoom = Zoom level
menu-language = Language
menu-theme = Theme
menu-copy = Copy
menu-paste = Paste
menu-clear = Clear scrollback
menu-zoom-in = Zoom in
menu-zoom-out = Zoom out
menu-zoom-reset = Reset zoom
locale-en = English
locale-es = Spanish
theme-dark = Dark
theme-light = Light

# Status & empty states
status-ready = Ready
status-running = Running
status-raw-mode = Raw TUI mode
status-shell-native = Native shell (raw input)
status-shell-exited = Shell exited (code { $code })
status-grid-size = { $cols }×{ $rows }
status-zoom = { $percent }%
empty-terminal-title = Starting shell session
empty-terminal-subtitle = Waiting for shell prompt or raw output
empty-block-welcome = Ready for commands
empty-block-hint = Run a command below to create your first block, or press ↑ for history.

# Prompt & blocks
block-copy-command = Copy command
block-copy-output = Copy output
block-collapse = Collapse
block-expand = Expand
block-output-truncated = { $count } earlier lines omitted
block-exit-ok = Exit 0
block-exit-error = Exit { $code }
block-duration-ms = { $ms } ms
block-duration-s = { $seconds } s
prompt-placeholder = Type a command…
prompt-continuation = Continuation (PS2)
prompt-hint-keys = Shift+Enter newline · Ctrl+Space complete
prompt-run-commands = Run commands
prompt-running = Running…
prompt-password = Password
prompt-password-placeholder = Enter password…
prompt-password-hint-keys = Enter submit · Ctrl+C cancel

# Completion
completion-empty = No suggestions
completion-hint-keys = Tab accept · ↑↓ navigate · Esc close
completion-kind-history = History
completion-kind-spec = Command
completion-kind-flag = Flag
completion-kind-path = Path
completion-kind-executable = Executable
completion-usage-count = { $count }×

# Errors & security dialogs
error-pty-spawn = Failed to start shell: { $reason }
error-config-load = Could not load configuration: { $reason }
error-spec-invalid = Invalid completion spec ({ $file }): { $reason }
security-osc52-denied = Clipboard read request blocked by security policy
security-osc8-confirm = Open external link { $url }?
action-restart-shell = Restart shell
action-dismiss = Dismiss
action-confirm = Confirm
action-cancel = Cancel
