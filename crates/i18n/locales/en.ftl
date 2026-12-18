# SourisTerminal — English UI catalog

app-title = SourisTerminal
app-tagline = GPU-accelerated terminal with command blocks and smart completion

# Chrome & window controls
tab-new = New tab
tab-close = Close tab
tab-untitled = Terminal
tab-overflow-tooltip = Show hidden tabs ({ $count })
tab-new-current-directory = New tab in current folder
tab-new-home-directory = New tab in home folder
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
settings-prompt = Prompt
settings-terminal = Terminal
settings-history = History
settings-history-enabled = Save command history
settings-history-max-entries = Maximum entries
settings-history-max-invalid = Maximum entries must be 100–1,000,000
settings-history-apply = Apply limit
settings-history-clear = Clear history
settings-history-cleared = History cleared
settings-history-autosuggest = Suggest history while typing
settings-history-autosuggest-hint = Off by default; adds saved commands as lowest-priority inline suggestions.
settings-history-hint = History is used only for ↑/↓ navigation (newest first); autocomplete does not use it.
settings-terminal-show-previous-session = Show previous session hints
settings-terminal-wsl-distro = WSL distribution (wsl.exe)
settings-terminal-start-directory = New terminal opens in
settings-start-current = Current folder
settings-start-home = Home folder
settings-window = Window
settings-window-columns = Columns
settings-window-rows = Rows
settings-window-apply = Apply size
settings-window-reset = Reset to 116×24
settings-window-invalid = Columns must be 20–500 and rows 5–200
settings-appearance = Appearance
settings-keybindings = Keybindings
settings-about = About
settings-prompt-name = Prompt name
settings-prompt-color = Prompt color
settings-prompt-color-swatch = Set prompt color to { $color }
settings-prompt-symbol = Prompt symbol
settings-prompt-show-cwd = Show working directory
settings-prompt-show-branch = Show Git branch
settings-prompt-preview = Preview
settings-prompt-reset = Reset to defaults
settings-color-invalid = Invalid color; use #RRGGBB or #RRGGBBAA
settings-enabled = On
settings-disabled = Off
settings-version = Version { $version }
settings-license = License
settings-action-completion = Trigger completion
settings-action-cycle-locale = Cycle language
menu-language = Language
menu-theme = Theme
menu-cut = Cut
menu-copy = Copy
menu-paste = Paste
menu-select-all = Select all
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

# Previous session
previous-session-title = Previous session from { $time }
previous-session-count = { $count } commands saved
previous-session-hint = Click a command to put it in the prompt.
previous-session-dont-show = Don't show again

# Prompt & blocks
block-copy-command = Copy command
block-copy-output = Copy output
block-copy-block = Copy block
block-rerun = Rerun
block-bookmark = Bookmark
block-unbookmark = Remove bookmark
block-hidden-lines = { $count } lines hidden
block-collapse = Collapse
block-expand = Expand
block-output-truncated = { $count } earlier lines omitted
block-exit-ok = Exit 0
block-exit-error = Exit { $code }
block-duration-ms = { $ms } ms
block-duration-s = { $seconds } s
prompt-placeholder = Type a command…
prompt-continuation = Continuation (PS2)
prompt-hint-keys = Enter run · Shift+Enter newline · Ctrl+Space complete · Ctrl+R history
prompt-run-commands = Run commands
prompt-running = Running…
prompt-password = Password
prompt-password-placeholder = Enter password…
prompt-password-hint-keys = Enter submit · Ctrl+C cancel

# Completion
completion-empty = No suggestions
completion-hint-keys = Tab accept · ↑↓ navigate · Esc close
completion-kind-branch = Branch
completion-kind-spec = Command
completion-kind-flag = Flag
completion-kind-path = Path
completion-kind-executable = Executable

# History search
history-search-title = Search command history
history-search-placeholder = Type to filter history…
history-search-empty = No matching commands
history-search-hint-keys = ↑↓ navigate · Enter insert · Esc close

# Block search
block-search-title = Find in blocks
block-search-placeholder = Find…
block-search-empty = No matches
block-search-count = { $current } of { $total }
block-search-hint-keys = Enter next · Shift+Enter previous · Esc close

# Command palette
palette-title = Command palette
palette-placeholder = Type a command…
palette-empty = No actions match
palette-hint-keys = ↑↓ navigate · Enter run · Esc close

# Git branch switcher
git-branch-switch-title = Switch branch
git-branch-search-placeholder = Filter branches…
git-branch-loading = Loading branches…
git-branch-empty = No branches found
git-branch-none = No Git repository in this folder
git-branch-error = Could not read Git branches
git-branch-current = Current
git-branch-remote = Remote
git-branch-hint-keys = ↑↓ navigate · Enter switch · Esc close

# Errors & security dialogs
error-pty-spawn = Failed to start shell: { $reason }
error-config-load = Could not load configuration: { $reason }
error-spec-invalid = Invalid completion spec ({ $file }): { $reason }
security-osc52-denied = Clipboard read request blocked by security policy
security-osc8-confirm = Open external link { $url }?
action-find-blocks = Find in blocks
action-history-search = Search history
action-command-palette = Command palette
action-previous-block = Previous block
action-next-block = Next block
action-clear-blocks = Clear blocks
action-rerun-last-block = Rerun last block
action-reload-workflows = Reload workflows
palette-workflow-label = Workflow · { $name }
workflow-prompt-title = Workflow parameters · { $name }
workflow-prompt-placeholder = Value…
workflow-prompt-hint-keys = Tab/↑↓ switch field · Enter run · Esc cancel
action-toggle-theme = Toggle theme
action-restart-shell = Restart shell
action-dismiss = Dismiss
action-confirm = Confirm
action-cancel = Cancel
action-close = Close
action-previous-match = Previous match
action-next-match = Next match
