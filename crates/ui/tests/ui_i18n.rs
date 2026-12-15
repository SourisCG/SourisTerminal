use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::{CandidateKind, CompletionEngine, DEFAULT_COMPLETION_LIMIT, SpecRegistry};
use souris_i18n::{I18n, Locale, MessageId};
use souris_line_editor::{LineEditor, VerticalDirection, VerticalKeyOutcome};
use souris_ui::completion::ghost_text::compute_ghost_text;
use souris_ui::completion::popup::{CompletionPopupState, localized_kind_label};
use souris_ui::terminal::view::PersistentRecencyAdapter;
use souris_ui::theme::{Theme, ThemeAppearance, ThemePreset};
use std::sync::Arc;

#[test]
fn bundled_themes_parse_and_ui_locale_switches_cleanly() {
    let dark = Theme::load_preset(ThemePreset::Dark).expect("dark theme must load");
    assert_eq!(dark.definition.appearance, ThemeAppearance::Dark);
    assert_eq!(dark.definition.ansi.len(), 16);

    let light = Theme::load_preset(ThemePreset::Light).expect("light theme must load");
    assert_eq!(light.definition.appearance, ThemeAppearance::Light);
    assert_eq!(light.definition.ansi.len(), 16);

    let i18n = I18n::with_locale(Locale::En).unwrap();
    assert_eq!(i18n.t(MessageId::AppTitle), "SourisTerminal");
    assert_eq!(i18n.t(MessageId::SettingsTitle), "Preferences");
    assert_eq!(i18n.t(MessageId::PaneSplitRight), "Split right");
    assert_eq!(i18n.t(MessageId::ThemeDark), "Dark");
    assert_eq!(
        localized_kind_label(CandidateKind::History, &i18n),
        "History"
    );
    assert_eq!(localized_kind_label(CandidateKind::Flag, &i18n), "Flag");

    // Verify hot locale switching across tabs, splits, settings, completion kinds, and status messages.
    i18n.set_locale(Locale::Es);
    assert_eq!(i18n.t(MessageId::SettingsTitle), "Preferencias");
    assert_eq!(i18n.t(MessageId::PaneSplitRight), "Dividir a la derecha");
    assert_eq!(i18n.t(MessageId::ThemeDark), "Oscuro");
    assert_eq!(i18n.t(MessageId::ThemeLight), "Claro");
    assert_eq!(
        localized_kind_label(CandidateKind::History, &i18n),
        "Historial"
    );
    assert_eq!(localized_kind_label(CandidateKind::Flag, &i18n), "Opción");
    assert_eq!(
        i18n.t_args(MessageId::TabOverflowTooltip, &[("count", "3".to_owned())]),
        "Mostrar pestañas ocultas (3)"
    );
}

#[test]
fn connects_line_editor_up_down_to_persistent_history_and_popup_priority() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        HistoryStore::open(HistoryConfig {
            enabled: true,
            db_path: Some(dir.path().join("hist.sqlite")),
            max_entries: 1_000,
        })
        .unwrap(),
    );
    store.record_at("cargo build", 100);
    store.record_at("cargo build", 200);
    store.record_at("git status", 500);

    let mut editor = LineEditor::new();
    let adapter = PersistentRecencyAdapter(&store);

    // Up from empty buffer loads most recent persistent command (`git status`), NOT most frequent (`cargo build`).
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Up, false, Some(&adapter)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(editor.text(), "git status");

    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Up, false, Some(&adapter)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(editor.text(), "cargo build");

    // Down back to `git status`, then empty buffer.
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Down, false, Some(&adapter)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(editor.text(), "git status");
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Down, false, Some(&adapter)),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert!(editor.is_empty());

    // When persistent history is disabled, editor seamlessly falls back to session history.
    let disabled = HistoryStore::disabled();
    assert!(!disabled.is_enabled());
    editor.record_session_command("echo session-fallback");
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Up, false, None),
        VerticalKeyOutcome::HistoryNavigated
    );
    assert_eq!(editor.text(), "echo session-fallback");

    // Completion popup & ghost text integration.
    let engine = CompletionEngine::new(Arc::clone(&store), SpecRegistry::with_bundled(), vec![]);
    let resp = engine.query_in_memory("cargo b", 7, DEFAULT_COMPLETION_LIMIT);
    let mut popup = CompletionPopupState::default();
    popup.apply_response(resp, true);
    assert!(popup.is_open());
    assert_eq!(
        compute_ghost_text("cargo b", 7, popup.selected_candidate()).as_deref(),
        Some("uild")
    );

    // While popup is open, Up/Down navigate popup rather than history.
    editor.clear();
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Down, popup.is_open(), Some(&adapter)),
        VerticalKeyOutcome::PopupNavigated(VerticalDirection::Down)
    );
}
