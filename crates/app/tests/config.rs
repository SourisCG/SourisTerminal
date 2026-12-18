use souris_app::config::AppConfig;
use souris_terminal_core::policy::clipboard::ClipboardDecision;

#[test]
fn defaults_enforce_secure_osc52_policy_and_sensible_bounds() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.locale, "auto");
    assert_eq!(cfg.theme, "souris-dark");
    assert!(cfg.history_enabled);
    assert!(cfg.osc52_allow_write);
    assert!(!cfg.osc52_allow_read);
    assert!(cfg.osc8_confirm_file_links);

    let policy = cfg.clipboard_policy();
    assert_eq!(policy.check_write(), ClipboardDecision::Allow);
    assert_eq!(policy.check_read(), ClipboardDecision::Deny);
}

#[test]
fn clamps_out_of_range_toml_values() {
    let parsed = AppConfig::from_toml_str(
        r#"
locale = "es"
theme = "souris-light"
font_size = 999.0
scrollback_lines = 1
osc52_allow_read = false
"#,
    )
    .expect("valid TOML should parse");

    assert_eq!(parsed.locale, "es");
    assert_eq!(parsed.theme, "souris-light");
    assert_eq!(parsed.font_size, 48.0);
    assert_eq!(parsed.scrollback_lines, 100);
}

#[test]
fn missing_config_file_returns_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("does-not-exist.toml");
    let cfg = AppConfig::load_or_default(&missing).unwrap();
    assert_eq!(cfg, AppConfig::default());
}

#[test]
fn save_and_reload_roundtrips_config_with_restrictive_unix_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let cfg_dir = dir.path().join("cfg");
    let path = cfg_dir.join("config.toml");

    let cfg = AppConfig {
        locale: "es".to_owned(),
        theme: "souris-light".to_owned(),
        font_size: 16.0,
        history_enabled: false,
        ..AppConfig::default()
    };
    cfg.save_to_path(&path).unwrap();

    let reloaded = AppConfig::load_or_default(&path).unwrap();
    assert_eq!(reloaded, cfg);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir_mode = std::fs::metadata(&cfg_dir).unwrap().permissions().mode() & 0o777;
        let file_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
    }
}

#[test]
fn prompt_profile_is_configurable_persisted_and_sanitized() {
    let parsed = AppConfig::from_toml_str(
        r##"
[prompt]
name = "MyShell"
color = "#AABBCC"
symbol = "$"
show_cwd = false
show_branch = false
"##,
    )
    .expect("prompt config parses");
    assert_eq!(parsed.prompt.name, "MyShell");
    assert_eq!(parsed.prompt.color, "#aabbcc");
    assert_eq!(parsed.prompt.symbol, "$");
    assert!(!parsed.prompt.show_cwd);
    assert!(!parsed.prompt.show_branch);

    let sanitized = AppConfig::from_toml_str(
        r#"
[prompt]
color = "not-a-color"
"#,
    )
    .expect("fallback config parses");
    assert_eq!(sanitized.prompt.color, "#89b4fa");
}

#[test]
fn window_size_defaults_to_116x24_and_is_configurable() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.window.columns, 116);
    assert_eq!(cfg.window.rows, 24);

    let parsed = AppConfig::from_toml_str(
        r#"
[window]
columns = 120
rows = 40
"#,
    )
    .expect("window config parses");
    assert_eq!((parsed.window.columns, parsed.window.rows), (120, 40));

    let clamped = AppConfig::from_toml_str(
        r#"
[window]
columns = 1
rows = 999
"#,
    )
    .unwrap();
    assert_eq!((clamped.window.columns, clamped.window.rows), (20, 200));
}

#[cfg(target_os = "windows")]
#[test]
fn windows_config_path_uses_souris_terminal_directory() {
    let path = AppConfig::default_path().expect("config path on Windows");
    let rendered = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    assert!(rendered.contains("souristerminal"));
    assert!(
        rendered.ends_with(r"souristerminal\config\config.toml"),
        "unexpected config path: {rendered}"
    );
}

#[test]
fn terminal_start_directory_defaults_to_current_and_is_configurable() {
    use souris_ui::terminal_config::StartDirectory;

    let cfg = AppConfig::default();
    assert_eq!(cfg.terminal.start_directory, StartDirectory::Current);

    let parsed = AppConfig::from_toml_str(
        r#"
[terminal]
start_directory = "home"
"#,
    )
    .expect("terminal config parses");
    assert_eq!(parsed.terminal.start_directory, StartDirectory::Home);

    let fallback = AppConfig::from_toml_str(
        r#"
[terminal]
"#,
    )
    .expect("missing start_directory falls back to default");
    assert_eq!(fallback.terminal.start_directory, StartDirectory::Current);

    let roundtrip = parsed.to_toml_string().unwrap();
    let reparsed = AppConfig::from_toml_str(&roundtrip).unwrap();
    assert_eq!(reparsed.terminal, parsed.terminal);
}

#[test]
fn window_title_follows_prompt_profile_name() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.window_title(), "Souris");

    let custom = AppConfig::from_toml_str(
        r#"
[prompt]
name = "  Mi Terminal  "
"#,
    )
    .unwrap();
    assert_eq!(custom.window_title(), "Mi Terminal");

    let empty = AppConfig::from_toml_str(
        r#"
[prompt]
name = "   "
"#,
    )
    .unwrap();
    assert_eq!(empty.window_title(), "Souris");
}

#[test]
fn history_settings_default_to_ten_thousand_and_persist() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.history_max_entries, 10_000);
    let settings = cfg.history_settings();
    assert!(settings.enabled);
    assert_eq!(settings.max_entries, 10_000);

    let parsed = AppConfig::from_toml_str(
        r#"
history_enabled = false
history_max_entries = 500
"#,
    )
    .unwrap();
    assert!(!parsed.history_enabled);
    assert_eq!(parsed.history_max_entries, 500);
    assert_eq!(
        parsed.history_settings(),
        souris_ui::history_config::HistorySettings {
            enabled: false,
            max_entries: 500,
            autosuggest: false,
        }
    );

    let clamped = AppConfig::from_toml_str(
        r#"
history_max_entries = 1
"#,
    )
    .unwrap();
    assert_eq!(clamped.history_max_entries, 100);
}

#[test]
fn wsl_distro_is_optional_and_sanitized() {
    assert_eq!(AppConfig::default().wsl_distro, None);
    let parsed = AppConfig::from_toml_str(
        r#"
wsl_distro = "Ubuntu-22.04"
"#,
    )
    .unwrap();
    assert_eq!(parsed.wsl_distro.as_deref(), Some("Ubuntu-22.04"));
    for invalid in [
        "wsl_distro = \"..\"",
        "wsl_distro = \"bad/distro\"",
        "wsl_distro = \"bad:name\"",
        "wsl_distro = \"   \"",
    ] {
        let cfg = AppConfig::from_toml_str(invalid).unwrap();
        assert_eq!(cfg.wsl_distro, None, "invalid distro: {invalid}");
    }
}

#[test]
fn history_autosuggest_is_opt_in_and_persists() {
    let cfg = AppConfig::default();
    assert!(!cfg.history_autosuggest);
    assert!(!cfg.history_settings().autosuggest);

    let parsed = AppConfig::from_toml_str(
        r#"
history_enabled = false
history_autosuggest = true
"#,
    )
    .unwrap();
    assert!(parsed.history_autosuggest);
    assert!(!parsed.history_enabled);
    assert!(parsed.history_settings().autosuggest);
    let roundtrip = parsed.to_toml_string().unwrap();
    let reparsed = AppConfig::from_toml_str(&roundtrip).unwrap();
    assert!(reparsed.history_autosuggest);
}
