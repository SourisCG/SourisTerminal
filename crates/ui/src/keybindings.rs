//! Application-level keybindings designed never to hijack TUI raw keys.
//!
//! Shared between `app` configuration deserialization and `ui` input routing.

use serde::{Deserialize, Serialize};

/// Reserved application actions bound to configurable shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppAction {
    Copy,
    Paste,
    NewTab,
    ClosePane,
    SplitRight,
    SplitDown,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    TriggerCompletion,
    OpenSettings,
    CycleLocale,
    FindBlocks,
    HistorySearch,
    CommandPalette,
    PreviousBlock,
    NextBlock,
    ClearBlocks,
}

/// Normalized shortcut representation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyStrokeSpec {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl KeyStrokeSpec {
    /// Creates a `Ctrl+Shift+<key>` specification.
    pub fn ctrl_shift(key: impl Into<String>) -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            key: key.into().to_ascii_lowercase(),
        }
    }

    /// Creates a `Ctrl+<key>` specification.
    pub fn ctrl(key: impl Into<String>) -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            key: key.into().to_ascii_lowercase(),
        }
    }

    /// Normalizes a platform key name to the canonical lowercase keybinding name.
    pub fn normalize_key(key: &str) -> String {
        if key == " " {
            return "space".to_owned();
        }
        let lower = key.trim().to_ascii_lowercase();
        match lower.as_str() {
            "return" => "enter".to_owned(),
            "esc" => "escape".to_owned(),
            "del" => "delete".to_owned(),
            _ => lower,
        }
    }

    /// Builds a normalized shortcut specification from raw modifier flags and key name.
    pub fn from_parts(ctrl: bool, shift: bool, alt: bool, key: &str) -> Self {
        Self {
            ctrl,
            shift,
            alt,
            key: Self::normalize_key(key),
        }
    }

    /// Returns `true` if this shortcut would conflict with standard single-modifier
    /// raw TUI keys (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, `Ctrl+W`, `Ctrl+R`, `Ctrl+B`, etc.).
    pub fn conflicts_with_raw_tui(&self) -> bool {
        if self.ctrl && !self.shift && !self.alt {
            return matches!(
                self.key.as_str(),
                "a" | "b"
                    | "c"
                    | "d"
                    | "e"
                    | "f"
                    | "g"
                    | "h"
                    | "i"
                    | "j"
                    | "k"
                    | "l"
                    | "m"
                    | "n"
                    | "o"
                    | "p"
                    | "q"
                    | "r"
                    | "s"
                    | "t"
                    | "u"
                    | "v"
                    | "w"
                    | "x"
                    | "y"
                    | "z"
                    | "["
                    | "\\"
                    | "]"
            );
        }
        false
    }
}

/// Single keybinding mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keybinding {
    pub action: AppAction,
    pub stroke: KeyStrokeSpec,
    /// When `false`, the binding is disabled in raw TUI mode so the PTY receives the key.
    pub active_in_raw_mode: bool,
}

/// Complete application keymap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    pub bindings: Vec<Keybinding>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            bindings: vec![
                Keybinding {
                    action: AppAction::Copy,
                    stroke: KeyStrokeSpec::ctrl_shift("c"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::Paste,
                    stroke: KeyStrokeSpec::ctrl_shift("v"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::NewTab,
                    stroke: KeyStrokeSpec::ctrl_shift("t"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::ClosePane,
                    stroke: KeyStrokeSpec::ctrl_shift("w"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::SplitRight,
                    stroke: KeyStrokeSpec::ctrl_shift("d"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::SplitDown,
                    stroke: KeyStrokeSpec::ctrl_shift("e"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::ZoomIn,
                    stroke: KeyStrokeSpec::ctrl("="),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::ZoomOut,
                    stroke: KeyStrokeSpec::ctrl("-"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::ZoomReset,
                    stroke: KeyStrokeSpec::ctrl("0"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::TriggerCompletion,
                    stroke: KeyStrokeSpec::ctrl("space"),
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::OpenSettings,
                    stroke: KeyStrokeSpec::ctrl(","),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::CycleLocale,
                    stroke: KeyStrokeSpec::ctrl_shift("l"),
                    active_in_raw_mode: true,
                },
                Keybinding {
                    action: AppAction::FindBlocks,
                    stroke: KeyStrokeSpec::ctrl("f"),
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::HistorySearch,
                    stroke: KeyStrokeSpec::ctrl("r"),
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::CommandPalette,
                    stroke: KeyStrokeSpec::ctrl_shift("p"),
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::PreviousBlock,
                    stroke: KeyStrokeSpec {
                        ctrl: false,
                        shift: false,
                        alt: true,
                        key: "up".to_owned(),
                    },
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::NextBlock,
                    stroke: KeyStrokeSpec {
                        ctrl: false,
                        shift: false,
                        alt: true,
                        key: "down".to_owned(),
                    },
                    active_in_raw_mode: false,
                },
                Keybinding {
                    action: AppAction::ClearBlocks,
                    stroke: KeyStrokeSpec::ctrl_shift("k"),
                    active_in_raw_mode: false,
                },
            ],
        }
    }
}

impl Keymap {
    /// Looks up the action bound to `stroke`, respecting whether the pane is in raw TUI mode.
    pub fn resolve(&self, stroke: &KeyStrokeSpec, in_raw_mode: bool) -> Option<AppAction> {
        self.bindings
            .iter()
            .find(|b| b.stroke == *stroke && (!in_raw_mode || b.active_in_raw_mode))
            .map(|b| b.action)
    }
}
