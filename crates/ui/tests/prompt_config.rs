use souris_ui::prompt::{
    DEFAULT_PROMPT_COLOR, DEFAULT_PROMPT_NAME, DEFAULT_PROMPT_SYMBOL, PromptConfig,
    normalize_hex_color,
};
use souris_ui::theme::{Theme, ThemePreset};

#[test]
fn prompt_config_defaults_match_warp_style_defaults() {
    let cfg = PromptConfig::default();
    assert_eq!(cfg.name, DEFAULT_PROMPT_NAME);
    assert_eq!(cfg.color, DEFAULT_PROMPT_COLOR);
    assert_eq!(cfg.symbol, DEFAULT_PROMPT_SYMBOL);
    assert!(cfg.show_cwd);
    assert!(cfg.show_branch);
}

#[test]
fn prompt_config_validates_and_sanitizes_user_values() {
    assert_eq!(normalize_hex_color("#89B4FA").as_deref(), Some("#89b4fa"));
    assert_eq!(
        normalize_hex_color("aabbccdd").as_deref(),
        Some("#aabbccdd")
    );
    assert_eq!(normalize_hex_color("red"), None);
    assert_eq!(normalize_hex_color("#12345"), None);
    assert_eq!(normalize_hex_color("#gggggg"), None);

    let dirty = PromptConfig {
        name: "Bad\u{202E}Name\u{001b}".to_owned(),
        color: "not-a-color".to_owned(),
        symbol: "\u{202E}>\u{0007}".to_owned(),
        show_cwd: false,
        show_branch: true,
    }
    .sanitized();
    assert_eq!(dirty.name, "BadName");
    assert_eq!(dirty.color, DEFAULT_PROMPT_COLOR);
    assert_eq!(dirty.symbol, ">");
    assert!(!dirty.show_cwd);

    let empty = PromptConfig {
        name: "   ".to_owned(),
        symbol: String::new(),
        ..PromptConfig::default()
    }
    .sanitized();
    assert_eq!(empty.name, DEFAULT_PROMPT_NAME);
    assert_eq!(empty.symbol, DEFAULT_PROMPT_SYMBOL);
}

#[test]
fn prompt_color_resolves_to_configured_hex_or_theme_accent() {
    let theme = Theme::load_preset(ThemePreset::Dark).unwrap();
    let red = PromptConfig {
        color: "#ff0000".to_owned(),
        ..PromptConfig::default()
    };
    let color = red.resolved_color(&theme).to_rgb();
    assert!(color.r > 0.9 && color.g < 0.1 && color.b < 0.1);
    let fallback = PromptConfig {
        color: "invalid".to_owned(),
        ..PromptConfig::default()
    };
    assert_eq!(fallback.resolved_color(&theme), theme.accent);
}

#[test]
fn masked_password_parts_place_caret_at_unicode_cursor_position() {
    use souris_ui::prompt::masked_password_parts;
    assert_eq!(masked_password_parts("", 0), (0, 0));
    assert_eq!(masked_password_parts("secret", 6), (6, 0));
    assert_eq!(masked_password_parts("secret", 2), (2, 4));
    let unicode = "aé🔐";
    let cursor = "aé".len();
    assert_eq!(masked_password_parts(unicode, cursor), (2, 1));
}

#[test]
fn prompt_display_name_drives_window_title_profile() {
    assert_eq!(PromptConfig::default().sanitized().display_name(), "Souris");
    let custom = PromptConfig {
        name: "  Mi Terminal  ".to_owned(),
        ..PromptConfig::default()
    }
    .sanitized();
    assert_eq!(custom.display_name(), "Mi Terminal");
    let empty = PromptConfig {
        name: "   ".to_owned(),
        ..PromptConfig::default()
    }
    .sanitized();
    assert_eq!(empty.display_name(), DEFAULT_PROMPT_NAME);
}
