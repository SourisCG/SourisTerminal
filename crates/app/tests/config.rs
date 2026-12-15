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
