use souris_i18n::{I18n, Locale, MessageId};
use souris_ui::theme::{Theme, ThemeAppearance, ThemePreset};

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

    // Verify hot locale switching across tabs, splits, settings, and status messages.
    i18n.set_locale(Locale::Es);
    assert_eq!(i18n.t(MessageId::SettingsTitle), "Preferencias");
    assert_eq!(i18n.t(MessageId::PaneSplitRight), "Dividir a la derecha");
    assert_eq!(i18n.t(MessageId::ThemeDark), "Oscuro");
    assert_eq!(i18n.t(MessageId::ThemeLight), "Claro");
    assert_eq!(
        i18n.t_args(MessageId::TabOverflowTooltip, &[("count", "3".to_owned())]),
        "Mostrar pestañas ocultas (3)"
    );
}
