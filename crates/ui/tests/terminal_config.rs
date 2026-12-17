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
