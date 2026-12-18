use souris_command_history::{HistoryConfig, HistoryStore};
use souris_completion::{CandidateKind, CompletionEngine, DEFAULT_COMPLETION_LIMIT, SpecRegistry};
use souris_i18n::{I18n, Locale, MessageId};
use souris_line_editor::{LineEditor, VerticalDirection, VerticalKeyOutcome};
use souris_ui::blocks::header::{shorten_home_path, shorten_home_path_for};
use souris_ui::completion::ghost_text::compute_ghost_text;
use souris_ui::completion::popup::{CompletionPopupState, localized_kind_label, should_auto_open};
use souris_ui::editor::view::{PromptTokenKind, tokenize_prompt_line};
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
    assert_eq!(localized_kind_label(CandidateKind::Branch, &i18n), "Branch");
    assert_eq!(localized_kind_label(CandidateKind::Flag, &i18n), "Flag");

    // Verify hot locale switching across tabs, splits, settings, completion kinds, and status messages.
    i18n.set_locale(Locale::Es);
    assert_eq!(i18n.t(MessageId::SettingsTitle), "Preferencias");
    assert_eq!(i18n.t(MessageId::PaneSplitRight), "Dividir a la derecha");
    assert_eq!(i18n.t(MessageId::ThemeDark), "Oscuro");
    assert_eq!(i18n.t(MessageId::ThemeLight), "Claro");
    assert_eq!(localized_kind_label(CandidateKind::Branch, &i18n), "Rama");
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

    // Completion popup & ghost text integration (structured specs only).
    store.record_at("zzz-mistyped-command", 900);
    let engine = CompletionEngine::new(SpecRegistry::with_bundled(), vec![]);
    let typo = engine.query_in_memory("zzz", 3, DEFAULT_COMPLETION_LIMIT);
    assert!(
        typo.candidates.is_empty(),
        "history must not feed autocomplete"
    );
    let resp = engine.query_in_memory("cargo b", 7, DEFAULT_COMPLETION_LIMIT);
    let mut popup = CompletionPopupState::default();
    popup.apply_response(resp, true);
    assert!(popup.is_open());
    assert_eq!(
        compute_ghost_text("cargo b", 7, popup.selected_candidate()).as_deref(),
        Some("ench")
    );

    // While popup is open, Up/Down navigate popup rather than history.
    editor.clear();
    assert_eq!(
        editor.handle_vertical_key(VerticalDirection::Down, popup.is_open(), Some(&adapter)),
        VerticalKeyOutcome::PopupNavigated(VerticalDirection::Down)
    );
}

#[test]
fn popup_auto_open_and_user_navigated_enter_safety_and_prompt_highlighting() {
    use souris_completion::{CandidateKind, CandidateSource, CompletionCandidate};

    let exec_only = vec![CompletionCandidate {
        label: "ls".to_owned(),
        insert_text: "ls".to_owned(),
        description: None,
        kind: CandidateKind::Executable,
        source: CandidateSource::Executable,
        score: 100,
        replace_start: 0,
        replace_end: 1,
    }];
    // Single-letter executables do not spam the popup; exact already-complete tokens also stay closed.
    assert!(!should_auto_open("l", &exec_only));
    assert!(!should_auto_open("ls", &exec_only));
    let mut partial = exec_only;
    partial[0].insert_text = "lsof".to_owned();
    assert!(should_auto_open("ls", &partial));

    let mut popup = CompletionPopupState::default();
    assert!(!popup.user_navigated);
    popup.candidates = partial;
    popup.open = true;
    popup.select_next();
    assert!(popup.user_navigated);
    popup.dismiss();
    assert!(!popup.user_navigated);

    let tokens = tokenize_prompt_line("git commit -m \"hello world\" | wc -l");
    assert_eq!(tokens[0].0, PromptTokenKind::Command);
    assert!(tokens.iter().any(|t| t.0 == PromptTokenKind::Flag));
    assert!(tokens.iter().any(|t| t.0 == PromptTokenKind::StringLit));
    assert!(tokens.iter().any(|t| t.0 == PromptTokenKind::Operator));

    if let Some(home) = std::env::var_os("HOME") {
        let home_str = home.to_string_lossy();
        let sub = format!("{home_str}/projects");
        assert_eq!(shorten_home_path(&sub), "~/projects");
    }
}

#[test]
fn new_status_strings_resolve_in_all_locales() {
    let en = I18n::with_locale(Locale::En).unwrap();
    let es = I18n::with_locale(Locale::Es).unwrap();
    assert!(!en.t(MessageId::StatusShellNative).is_empty());
    assert!(!es.t(MessageId::StatusShellNative).is_empty());
    assert_ne!(
        en.t(MessageId::StatusShellNative),
        es.t(MessageId::StatusShellNative)
    );
}

#[test]
fn closing_a_tab_returns_every_owned_pane() {
    use souris_ui::panes::splits::SplitAxis;
    use souris_ui::panes::tabs::TabManager;

    let (mut mgr, _tab, _pane) = TabManager::new();
    let (_t2, p2) = mgr.add_tab();
    assert_eq!(
        mgr.split_active(SplitAxis::Horizontal),
        Some(souris_ui::panes::splits::PaneId(3))
    );
    let removed = mgr.close_tab(1).expect("second tab closes");
    assert!(removed.contains(&p2));
    assert_eq!(removed.len(), 2);
    assert_eq!(mgr.tabs().len(), 1);
    assert!(mgr.close_tab(0).is_none(), "last tab cannot be closed");
}

#[test]
fn shortens_home_path_across_unix_and_windows_semantics() {
    assert_eq!(
        shorten_home_path_for("/home/ana/projects", "/home/ana", false),
        "~/projects"
    );
    assert_eq!(shorten_home_path_for("/home/ana", "/home/ana/", false), "~");
    assert_eq!(
        shorten_home_path_for("/home/ana2/projects", "/home/ana", false),
        "/home/ana2/projects"
    );
    assert_eq!(
        shorten_home_path_for(r"C:\Users\Ana\projects", r"C:\Users\Ana", true),
        r"~\projects"
    );
    assert_eq!(
        shorten_home_path_for("C:/Users/Ana/projects", r"C:\Users\Ana", true),
        "~/projects"
    );
    assert_eq!(
        shorten_home_path_for(r"c:\users\ana", r"C:\Users\Ana", true),
        "~"
    );
    assert_eq!(
        shorten_home_path_for(r"C:\Users\Ana2\projects", r"C:\Users\Ana", true),
        r"C:\Users\Ana2\projects"
    );
    assert_eq!(
        shorten_home_path_for(r"C:\Users\Ana", r"C:\", true),
        r"C:\Users\Ana"
    );
}
