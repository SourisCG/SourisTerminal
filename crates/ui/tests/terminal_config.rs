use souris_ui::terminal_config::{StartDirectory, TerminalConfig, resolve_start_directory};

#[test]
fn terminal_config_defaults_to_current_folder() {
    assert_eq!(
        TerminalConfig::default().start_directory,
        StartDirectory::Current
    );
}

#[test]
fn resolves_start_directory_with_current_and_home_fallbacks() {
    let current = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let missing = current.path().join("does-not-exist");

    assert_eq!(
        resolve_start_directory(
            StartDirectory::Current,
            Some(current.path()),
            Some(home.path())
        ),
        Some(current.path().to_path_buf())
    );
    assert_eq!(
        resolve_start_directory(StartDirectory::Current, Some(&missing), Some(home.path())),
        Some(home.path().to_path_buf())
    );
    assert_eq!(
        resolve_start_directory(StartDirectory::Current, None, None),
        None
    );
    assert_eq!(
        resolve_start_directory(
            StartDirectory::Home,
            Some(current.path()),
            Some(home.path())
        ),
        Some(home.path().to_path_buf())
    );
    assert_eq!(
        resolve_start_directory(StartDirectory::Home, Some(current.path()), Some(&missing)),
        Some(current.path().to_path_buf())
    );
}

#[test]
fn parses_and_filters_wsl_distro_settings_drafts() {
    use souris_ui::terminal_config::{is_wsl_distro_char, parse_wsl_distro_draft};
    assert_eq!(
        parse_wsl_distro_draft("Ubuntu-22.04"),
        Some("Ubuntu-22.04".to_owned())
    );
    assert_eq!(parse_wsl_distro_draft("   "), None);
    assert_eq!(parse_wsl_distro_draft("bad/name"), None);
    assert!(is_wsl_distro_char('A'));
    assert!(is_wsl_distro_char('9'));
    assert!(is_wsl_distro_char('.'));
    assert!(is_wsl_distro_char('_'));
    assert!(is_wsl_distro_char('-'));
    assert!(!is_wsl_distro_char('/'));
    assert!(!is_wsl_distro_char(':'));
    assert!(!is_wsl_distro_char(' '));
}

#[test]
fn show_previous_session_defaults_on_and_roundtrips() {
    assert!(TerminalConfig::default().show_previous_session);
    let parsed: TerminalConfig =
        serde_json::from_str(r#"{"start_directory":"home","show_previous_session":false}"#)
            .unwrap();
    assert_eq!(parsed.start_directory, StartDirectory::Home);
    assert!(!parsed.show_previous_session);
    let legacy: TerminalConfig = serde_json::from_str(r#"{"start_directory":"current"}"#).unwrap();
    assert!(legacy.show_previous_session);
}
