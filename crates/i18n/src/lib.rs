//! Typed internationalization (i18n) crate for SourisTerminal.
//!
//! All user-visible UI strings must be resolved through [`I18n`] and [`MessageId`].
//! Built-in catalogs (`en`, `es`) are compiled into the binary and support
//! system-locale detection, explicit configuration overrides, fallback to English,
//! and hot locale switching at runtime.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod locale;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub use catalog::{Catalog, CatalogError, inspect_catalog_schema, raw_catalog};
pub use locale::{Locale, ParseLocaleError};

/// Typed identifier for every user-visible string in SourisTerminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageId {
    AppTitle,
    AppTagline,
    TabNew,
    TabClose,
    TabUntitled,
    TabOverflowTooltip,
    TabNewCurrentDirectory,
    TabNewHomeDirectory,
    PaneSplitRight,
    PaneSplitDown,
    PaneClose,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
    MenuSettings,
    SettingsTitle,
    SettingsClose,
    SettingsZoom,
    SettingsPrompt,
    SettingsTerminal,
    SettingsHistory,
    SettingsHistoryEnabled,
    SettingsHistoryMaxEntries,
    SettingsHistoryMaxInvalid,
    SettingsHistoryApply,
    SettingsHistoryClear,
    SettingsHistoryCleared,
    SettingsHistoryHint,
    SettingsHistoryAutosuggest,
    SettingsHistoryAutosuggestHint,
    SettingsTerminalStartDirectory,
    SettingsTerminalWslDistro,
    SettingsTerminalShowPreviousSession,
    SettingsStartCurrent,
    SettingsStartHome,
    SettingsWindow,
    SettingsWindowColumns,
    SettingsWindowRows,
    SettingsWindowApply,
    SettingsWindowReset,
    SettingsWindowInvalid,
    SettingsAppearance,
    SettingsKeybindings,
    SettingsAbout,
    SettingsPromptName,
    SettingsPromptColor,
    SettingsPromptColorSwatch,
    SettingsPromptSymbol,
    SettingsPromptShowCwd,
    SettingsPromptShowBranch,
    SettingsPromptPreview,
    SettingsPromptReset,
    SettingsColorInvalid,
    SettingsEnabled,
    SettingsDisabled,
    SettingsVersion,
    SettingsLicense,
    SettingsActionCompletion,
    SettingsActionCycleLocale,
    MenuLanguage,
    MenuTheme,
    MenuCut,
    MenuCopy,
    MenuPaste,
    MenuSelectAll,
    MenuClear,
    MenuZoomIn,
    MenuZoomOut,
    MenuZoomReset,
    LocaleEn,
    LocaleEs,
    ThemeDark,
    ThemeLight,
    StatusReady,
    StatusRunning,
    StatusRawMode,
    StatusShellNative,
    StatusShellExited,
    StatusGridSize,
    StatusZoom,
    EmptyTerminalTitle,
    EmptyTerminalSubtitle,
    EmptyBlockWelcome,
    EmptyBlockHint,
    BlockCopyCommand,
    BlockCopyOutput,
    BlockCopyBlock,
    BlockRerun,
    BlockBookmark,
    BlockUnbookmark,
    BlockHiddenLines,
    BlockCollapse,
    BlockExpand,
    BlockOutputTruncated,
    BlockExitOk,
    BlockExitError,
    BlockDurationMs,
    BlockDurationS,
    PromptPlaceholder,
    PromptRunCommands,
    PromptRunning,
    PromptContinuation,
    PromptHintKeys,
    PromptPassword,
    PromptPasswordPlaceholder,
    PromptPasswordHintKeys,
    CompletionEmpty,
    CompletionHintKeys,
    CompletionKindBranch,
    CompletionKindSpec,
    CompletionKindFlag,
    CompletionKindPath,
    CompletionKindExecutable,
    HistorySearchTitle,
    HistorySearchPlaceholder,
    HistorySearchEmpty,
    HistorySearchHintKeys,
    BlockSearchTitle,
    BlockSearchPlaceholder,
    BlockSearchEmpty,
    BlockSearchCount,
    BlockSearchHintKeys,
    PaletteTitle,
    PalettePlaceholder,
    PaletteEmpty,
    PaletteHintKeys,
    ActionFindBlocks,
    ActionHistorySearch,
    ActionCommandPalette,
    ActionPreviousBlock,
    ActionNextBlock,
    ActionClearBlocks,
    ActionRerunLastBlock,
    ActionToggleTheme,
    ActionReloadWorkflows,
    PreviousSessionTitle,
    PreviousSessionCount,
    PreviousSessionHint,
    PreviousSessionDontShow,
    PaletteWorkflowLabel,
    WorkflowPromptTitle,
    WorkflowPromptPlaceholder,
    WorkflowPromptHintKeys,
    GitBranchSwitchTitle,
    GitBranchSearchPlaceholder,
    GitBranchLoading,
    GitBranchEmpty,
    GitBranchNone,
    GitBranchError,
    GitBranchCurrent,
    GitBranchRemote,
    GitBranchHintKeys,
    ErrorPtySpawn,
    ErrorConfigLoad,
    ErrorSpecInvalid,
    SecurityOsc52Denied,
    SecurityOsc8Confirm,
    ActionRestartShell,
    ActionDismiss,
    ActionConfirm,
    ActionCancel,
    ActionClose,
    ActionPreviousMatch,
    ActionNextMatch,
}

impl MessageId {
    /// Complete list of all message identifiers for exhaustive catalog testing.
    pub const ALL: &'static [Self] = &[
        Self::AppTitle,
        Self::AppTagline,
        Self::TabNew,
        Self::TabClose,
        Self::TabUntitled,
        Self::TabOverflowTooltip,
        Self::TabNewCurrentDirectory,
        Self::TabNewHomeDirectory,
        Self::PaneSplitRight,
        Self::PaneSplitDown,
        Self::PaneClose,
        Self::WindowMinimize,
        Self::WindowMaximize,
        Self::WindowRestore,
        Self::WindowClose,
        Self::MenuSettings,
        Self::SettingsTitle,
        Self::SettingsClose,
        Self::SettingsZoom,
        Self::SettingsPrompt,
        Self::SettingsTerminal,
        Self::SettingsHistory,
        Self::SettingsHistoryEnabled,
        Self::SettingsHistoryMaxEntries,
        Self::SettingsHistoryMaxInvalid,
        Self::SettingsHistoryApply,
        Self::SettingsHistoryClear,
        Self::SettingsHistoryCleared,
        Self::SettingsHistoryHint,
        Self::SettingsHistoryAutosuggest,
        Self::SettingsHistoryAutosuggestHint,
        Self::SettingsTerminalStartDirectory,
        Self::SettingsTerminalWslDistro,
        Self::SettingsTerminalShowPreviousSession,
        Self::SettingsStartCurrent,
        Self::SettingsStartHome,
        Self::SettingsWindow,
        Self::SettingsWindowColumns,
        Self::SettingsWindowRows,
        Self::SettingsWindowApply,
        Self::SettingsWindowReset,
        Self::SettingsWindowInvalid,
        Self::SettingsAppearance,
        Self::SettingsKeybindings,
        Self::SettingsAbout,
        Self::SettingsPromptName,
        Self::SettingsPromptColor,
        Self::SettingsPromptColorSwatch,
        Self::SettingsPromptSymbol,
        Self::SettingsPromptShowCwd,
        Self::SettingsPromptShowBranch,
        Self::SettingsPromptPreview,
        Self::SettingsPromptReset,
        Self::SettingsColorInvalid,
        Self::SettingsEnabled,
        Self::SettingsDisabled,
        Self::SettingsVersion,
        Self::SettingsLicense,
        Self::SettingsActionCompletion,
        Self::SettingsActionCycleLocale,
        Self::MenuLanguage,
        Self::MenuTheme,
        Self::MenuCut,
        Self::MenuCopy,
        Self::MenuPaste,
        Self::MenuSelectAll,
        Self::MenuClear,
        Self::MenuZoomIn,
        Self::MenuZoomOut,
        Self::MenuZoomReset,
        Self::LocaleEn,
        Self::LocaleEs,
        Self::ThemeDark,
        Self::ThemeLight,
        Self::StatusReady,
        Self::StatusRunning,
        Self::StatusRawMode,
        Self::StatusShellNative,
        Self::StatusShellExited,
        Self::StatusGridSize,
        Self::StatusZoom,
        Self::EmptyTerminalTitle,
        Self::EmptyTerminalSubtitle,
        Self::EmptyBlockWelcome,
        Self::EmptyBlockHint,
        Self::BlockCopyCommand,
        Self::BlockCopyOutput,
        Self::BlockCopyBlock,
        Self::BlockRerun,
        Self::BlockBookmark,
        Self::BlockUnbookmark,
        Self::BlockHiddenLines,
        Self::BlockCollapse,
        Self::BlockExpand,
        Self::BlockOutputTruncated,
        Self::BlockExitOk,
        Self::BlockExitError,
        Self::BlockDurationMs,
        Self::BlockDurationS,
        Self::PromptPlaceholder,
        Self::PromptRunCommands,
        Self::PromptRunning,
        Self::PromptContinuation,
        Self::PromptPassword,
        Self::PromptPasswordPlaceholder,
        Self::PromptPasswordHintKeys,
        Self::PromptHintKeys,
        Self::CompletionEmpty,
        Self::CompletionHintKeys,
        Self::CompletionKindBranch,
        Self::CompletionKindSpec,
        Self::CompletionKindFlag,
        Self::CompletionKindPath,
        Self::CompletionKindExecutable,
        Self::HistorySearchTitle,
        Self::HistorySearchPlaceholder,
        Self::HistorySearchEmpty,
        Self::HistorySearchHintKeys,
        Self::BlockSearchTitle,
        Self::BlockSearchPlaceholder,
        Self::BlockSearchEmpty,
        Self::BlockSearchCount,
        Self::BlockSearchHintKeys,
        Self::PaletteTitle,
        Self::PalettePlaceholder,
        Self::PaletteEmpty,
        Self::PaletteHintKeys,
        Self::ActionFindBlocks,
        Self::ActionHistorySearch,
        Self::ActionCommandPalette,
        Self::ActionPreviousBlock,
        Self::ActionNextBlock,
        Self::ActionClearBlocks,
        Self::ActionRerunLastBlock,
        Self::ActionToggleTheme,
        Self::ActionReloadWorkflows,
        Self::PreviousSessionTitle,
        Self::PreviousSessionCount,
        Self::PreviousSessionHint,
        Self::PreviousSessionDontShow,
        Self::PaletteWorkflowLabel,
        Self::WorkflowPromptTitle,
        Self::WorkflowPromptPlaceholder,
        Self::WorkflowPromptHintKeys,
        Self::GitBranchSwitchTitle,
        Self::GitBranchSearchPlaceholder,
        Self::GitBranchLoading,
        Self::GitBranchEmpty,
        Self::GitBranchNone,
        Self::GitBranchError,
        Self::GitBranchCurrent,
        Self::GitBranchRemote,
        Self::GitBranchHintKeys,
        Self::ErrorPtySpawn,
        Self::ErrorConfigLoad,
        Self::ErrorSpecInvalid,
        Self::SecurityOsc52Denied,
        Self::SecurityOsc8Confirm,
        Self::ActionRestartShell,
        Self::ActionDismiss,
        Self::ActionConfirm,
        Self::ActionCancel,
        Self::ActionClose,
        Self::ActionPreviousMatch,
        Self::ActionNextMatch,
    ];

    /// Fluent message key corresponding to this identifier.
    pub const fn key(self) -> &'static str {
        match self {
            Self::AppTitle => "app-title",
            Self::AppTagline => "app-tagline",
            Self::TabNew => "tab-new",
            Self::TabClose => "tab-close",
            Self::TabUntitled => "tab-untitled",
            Self::TabOverflowTooltip => "tab-overflow-tooltip",
            Self::TabNewCurrentDirectory => "tab-new-current-directory",
            Self::TabNewHomeDirectory => "tab-new-home-directory",
            Self::PaneSplitRight => "pane-split-right",
            Self::PaneSplitDown => "pane-split-down",
            Self::PaneClose => "pane-close",
            Self::WindowMinimize => "window-minimize",
            Self::WindowMaximize => "window-maximize",
            Self::WindowRestore => "window-restore",
            Self::WindowClose => "window-close",
            Self::MenuSettings => "menu-settings",
            Self::SettingsTitle => "settings-title",
            Self::SettingsClose => "settings-close",
            Self::SettingsZoom => "settings-zoom",
            Self::SettingsPrompt => "settings-prompt",
            Self::SettingsTerminal => "settings-terminal",
            Self::SettingsHistory => "settings-history",
            Self::SettingsHistoryEnabled => "settings-history-enabled",
            Self::SettingsHistoryMaxEntries => "settings-history-max-entries",
            Self::SettingsHistoryMaxInvalid => "settings-history-max-invalid",
            Self::SettingsHistoryApply => "settings-history-apply",
            Self::SettingsHistoryClear => "settings-history-clear",
            Self::SettingsHistoryCleared => "settings-history-cleared",
            Self::SettingsHistoryHint => "settings-history-hint",
            Self::SettingsHistoryAutosuggest => "settings-history-autosuggest",
            Self::SettingsHistoryAutosuggestHint => "settings-history-autosuggest-hint",
            Self::SettingsTerminalStartDirectory => "settings-terminal-start-directory",
            Self::SettingsTerminalWslDistro => "settings-terminal-wsl-distro",
            Self::SettingsTerminalShowPreviousSession => "settings-terminal-show-previous-session",
            Self::SettingsStartCurrent => "settings-start-current",
            Self::SettingsStartHome => "settings-start-home",
            Self::SettingsWindow => "settings-window",
            Self::SettingsWindowColumns => "settings-window-columns",
            Self::SettingsWindowRows => "settings-window-rows",
            Self::SettingsWindowApply => "settings-window-apply",
            Self::SettingsWindowReset => "settings-window-reset",
            Self::SettingsWindowInvalid => "settings-window-invalid",
            Self::SettingsAppearance => "settings-appearance",
            Self::SettingsKeybindings => "settings-keybindings",
            Self::SettingsAbout => "settings-about",
            Self::SettingsPromptName => "settings-prompt-name",
            Self::SettingsPromptColor => "settings-prompt-color",
            Self::SettingsPromptColorSwatch => "settings-prompt-color-swatch",
            Self::SettingsPromptSymbol => "settings-prompt-symbol",
            Self::SettingsPromptShowCwd => "settings-prompt-show-cwd",
            Self::SettingsPromptShowBranch => "settings-prompt-show-branch",
            Self::SettingsPromptPreview => "settings-prompt-preview",
            Self::SettingsPromptReset => "settings-prompt-reset",
            Self::SettingsColorInvalid => "settings-color-invalid",
            Self::SettingsEnabled => "settings-enabled",
            Self::SettingsDisabled => "settings-disabled",
            Self::SettingsVersion => "settings-version",
            Self::SettingsLicense => "settings-license",
            Self::SettingsActionCompletion => "settings-action-completion",
            Self::SettingsActionCycleLocale => "settings-action-cycle-locale",
            Self::MenuLanguage => "menu-language",
            Self::MenuTheme => "menu-theme",
            Self::MenuCut => "menu-cut",
            Self::MenuCopy => "menu-copy",
            Self::MenuPaste => "menu-paste",
            Self::MenuSelectAll => "menu-select-all",
            Self::MenuClear => "menu-clear",
            Self::MenuZoomIn => "menu-zoom-in",
            Self::MenuZoomOut => "menu-zoom-out",
            Self::MenuZoomReset => "menu-zoom-reset",
            Self::LocaleEn => "locale-en",
            Self::LocaleEs => "locale-es",
            Self::ThemeDark => "theme-dark",
            Self::ThemeLight => "theme-light",
            Self::StatusReady => "status-ready",
            Self::StatusRunning => "status-running",
            Self::StatusRawMode => "status-raw-mode",
            Self::StatusShellNative => "status-shell-native",
            Self::StatusShellExited => "status-shell-exited",
            Self::StatusGridSize => "status-grid-size",
            Self::StatusZoom => "status-zoom",
            Self::EmptyTerminalTitle => "empty-terminal-title",
            Self::EmptyTerminalSubtitle => "empty-terminal-subtitle",
            Self::EmptyBlockWelcome => "empty-block-welcome",
            Self::EmptyBlockHint => "empty-block-hint",
            Self::BlockCopyCommand => "block-copy-command",
            Self::BlockCopyOutput => "block-copy-output",
            Self::BlockCopyBlock => "block-copy-block",
            Self::BlockRerun => "block-rerun",
            Self::BlockBookmark => "block-bookmark",
            Self::BlockUnbookmark => "block-unbookmark",
            Self::BlockHiddenLines => "block-hidden-lines",
            Self::BlockCollapse => "block-collapse",
            Self::BlockExpand => "block-expand",
            Self::BlockOutputTruncated => "block-output-truncated",
            Self::BlockExitOk => "block-exit-ok",
            Self::BlockExitError => "block-exit-error",
            Self::BlockDurationMs => "block-duration-ms",
            Self::BlockDurationS => "block-duration-s",
            Self::PromptPlaceholder => "prompt-placeholder",
            Self::PromptRunCommands => "prompt-run-commands",
            Self::PromptRunning => "prompt-running",
            Self::PromptContinuation => "prompt-continuation",
            Self::PromptHintKeys => "prompt-hint-keys",
            Self::PromptPassword => "prompt-password",
            Self::PromptPasswordPlaceholder => "prompt-password-placeholder",
            Self::PromptPasswordHintKeys => "prompt-password-hint-keys",
            Self::CompletionEmpty => "completion-empty",
            Self::CompletionHintKeys => "completion-hint-keys",
            Self::CompletionKindBranch => "completion-kind-branch",
            Self::CompletionKindSpec => "completion-kind-spec",
            Self::CompletionKindFlag => "completion-kind-flag",
            Self::CompletionKindPath => "completion-kind-path",
            Self::CompletionKindExecutable => "completion-kind-executable",
            Self::HistorySearchTitle => "history-search-title",
            Self::HistorySearchPlaceholder => "history-search-placeholder",
            Self::HistorySearchEmpty => "history-search-empty",
            Self::HistorySearchHintKeys => "history-search-hint-keys",
            Self::BlockSearchTitle => "block-search-title",
            Self::BlockSearchPlaceholder => "block-search-placeholder",
            Self::BlockSearchEmpty => "block-search-empty",
            Self::BlockSearchCount => "block-search-count",
            Self::BlockSearchHintKeys => "block-search-hint-keys",
            Self::PaletteTitle => "palette-title",
            Self::PalettePlaceholder => "palette-placeholder",
            Self::PaletteEmpty => "palette-empty",
            Self::PaletteHintKeys => "palette-hint-keys",
            Self::ActionFindBlocks => "action-find-blocks",
            Self::ActionHistorySearch => "action-history-search",
            Self::ActionCommandPalette => "action-command-palette",
            Self::ActionPreviousBlock => "action-previous-block",
            Self::ActionNextBlock => "action-next-block",
            Self::ActionClearBlocks => "action-clear-blocks",
            Self::ActionRerunLastBlock => "action-rerun-last-block",
            Self::ActionToggleTheme => "action-toggle-theme",
            Self::ActionReloadWorkflows => "action-reload-workflows",
            Self::PreviousSessionTitle => "previous-session-title",
            Self::PreviousSessionCount => "previous-session-count",
            Self::PreviousSessionHint => "previous-session-hint",
            Self::PreviousSessionDontShow => "previous-session-dont-show",
            Self::PaletteWorkflowLabel => "palette-workflow-label",
            Self::WorkflowPromptTitle => "workflow-prompt-title",
            Self::WorkflowPromptPlaceholder => "workflow-prompt-placeholder",
            Self::WorkflowPromptHintKeys => "workflow-prompt-hint-keys",
            Self::GitBranchSwitchTitle => "git-branch-switch-title",
            Self::GitBranchSearchPlaceholder => "git-branch-search-placeholder",
            Self::GitBranchLoading => "git-branch-loading",
            Self::GitBranchEmpty => "git-branch-empty",
            Self::GitBranchNone => "git-branch-none",
            Self::GitBranchError => "git-branch-error",
            Self::GitBranchCurrent => "git-branch-current",
            Self::GitBranchRemote => "git-branch-remote",
            Self::GitBranchHintKeys => "git-branch-hint-keys",
            Self::ErrorPtySpawn => "error-pty-spawn",
            Self::ErrorConfigLoad => "error-config-load",
            Self::ErrorSpecInvalid => "error-spec-invalid",
            Self::SecurityOsc52Denied => "security-osc52-denied",
            Self::SecurityOsc8Confirm => "security-osc8-confirm",
            Self::ActionRestartShell => "action-restart-shell",
            Self::ActionDismiss => "action-dismiss",
            Self::ActionConfirm => "action-confirm",
            Self::ActionCancel => "action-cancel",
            Self::ActionClose => "action-close",
            Self::ActionPreviousMatch => "action-previous-match",
            Self::ActionNextMatch => "action-next-match",
        }
    }

    /// Required placeholder names for this message identifier.
    pub const fn placeholders(self) -> &'static [&'static str] {
        match self {
            Self::TabOverflowTooltip | Self::BlockOutputTruncated | Self::BlockHiddenLines => {
                &["count"]
            }
            Self::StatusShellExited | Self::BlockExitError => &["code"],
            Self::StatusGridSize => &["cols", "rows"],
            Self::StatusZoom => &["percent"],
            Self::BlockSearchCount => &["current", "total"],
            Self::PreviousSessionTitle => &["time"],
            Self::PreviousSessionCount => &["count"],
            Self::PaletteWorkflowLabel | Self::WorkflowPromptTitle => &["name"],
            Self::BlockDurationMs => &["ms"],
            Self::BlockDurationS => &["seconds"],
            Self::SettingsVersion => &["version"],
            Self::SettingsPromptColorSwatch => &["color"],
            Self::ErrorPtySpawn | Self::ErrorConfigLoad => &["reason"],
            Self::ErrorSpecInvalid => &["file", "reason"],
            Self::SecurityOsc8Confirm => &["url"],
            _ => &[],
        }
    }
}

/// Thread-safe localization manager with hot locale switching and English fallback.
#[derive(Debug, Clone)]
pub struct I18n {
    inner: Arc<I18nInner>,
}

#[derive(Debug)]
struct I18nInner {
    active: RwLock<Locale>,
    catalogs: HashMap<Locale, Catalog>,
}

impl I18n {
    /// Initializes localization with an optional explicit locale tag override.
    ///
    /// When `override_tag` is `None` or unrecognized, falls back to system
    /// locale detection and then to [`Locale::FALLBACK`].
    pub fn new(override_tag: Option<&str>) -> Result<Self, CatalogError> {
        let mut catalogs = HashMap::with_capacity(Locale::ALL.len());
        for &locale in Locale::ALL {
            catalogs.insert(locale, Catalog::load_embedded(locale)?);
        }

        let active = match override_tag {
            Some(tag) if !tag.trim().is_empty() && !tag.eq_ignore_ascii_case("auto") => {
                Locale::resolve_or_fallback(tag)
            }
            _ => Locale::detect_system(),
        };

        Ok(Self {
            inner: Arc::new(I18nInner {
                active: RwLock::new(active),
                catalogs,
            }),
        })
    }

    /// Creates an instance pinned to a specific [`Locale`].
    pub fn with_locale(locale: Locale) -> Result<Self, CatalogError> {
        Self::new(Some(locale.tag()))
    }

    /// Creates an instance from custom catalogs (useful for testing fallback behavior).
    pub fn from_catalogs(active: Locale, catalogs: HashMap<Locale, Catalog>) -> Self {
        Self {
            inner: Arc::new(I18nInner {
                active: RwLock::new(active),
                catalogs,
            }),
        }
    }

    /// Returns the currently active locale.
    pub fn locale(&self) -> Locale {
        *self
            .inner
            .active
            .read()
            .expect("i18n locale lock should not be poisoned")
    }

    /// Switches the active locale at runtime without restarting the application.
    pub fn set_locale(&self, locale: Locale) {
        let mut active = self
            .inner
            .active
            .write()
            .expect("i18n locale lock should not be poisoned");
        *active = locale;
    }

    /// Translates a [`MessageId`] with no arguments using the active locale,
    /// falling back to [`Locale::FALLBACK`] if the key is missing.
    pub fn t(&self, id: MessageId) -> String {
        self.translate_key(id.key(), &[])
    }

    /// Translates a [`MessageId`] with named string arguments.
    pub fn t_args(&self, id: MessageId, args: &[(&'static str, String)]) -> String {
        self.translate_key(id.key(), args)
    }

    /// Translates an arbitrary Fluent key with English fallback.
    pub fn translate_key(&self, key: &str, args: &[(&'static str, String)]) -> String {
        let active = self.locale();
        let fluent_args = if args.is_empty() {
            None
        } else {
            Some(catalog::build_fluent_args(args))
        };

        if let Some(cat) = self.inner.catalogs.get(&active)
            && let Some(text) = cat.format(key, fluent_args.as_ref())
        {
            return text;
        }

        if active != Locale::FALLBACK
            && let Some(fallback) = self.inner.catalogs.get(&Locale::FALLBACK)
            && let Some(text) = fallback.format(key, fluent_args.as_ref())
        {
            return text;
        }

        key.to_owned()
    }
}
