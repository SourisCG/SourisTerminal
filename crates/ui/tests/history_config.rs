use souris_ui::history_config::{
    DEFAULT_HISTORY_MAX_ENTRIES, HistorySettings, MAX_HISTORY_MAX_ENTRIES, MIN_HISTORY_MAX_ENTRIES,
};

#[test]
fn history_settings_default_bounds_and_parse_input() {
    let defaults = HistorySettings::default();
    assert!(defaults.enabled);
    assert!(!defaults.autosuggest);
    assert_eq!(defaults.max_entries, DEFAULT_HISTORY_MAX_ENTRIES);
    assert_eq!(DEFAULT_HISTORY_MAX_ENTRIES, 10_000);

    assert_eq!(HistorySettings::parse_max_entries("100"), Some(100));
    assert_eq!(HistorySettings::parse_max_entries(" 2500 "), Some(2500));
    assert_eq!(
        HistorySettings::parse_max_entries("1000000"),
        Some(MAX_HISTORY_MAX_ENTRIES)
    );
    assert_eq!(HistorySettings::parse_max_entries("99"), None);
    assert_eq!(HistorySettings::parse_max_entries("1000001"), None);
    assert_eq!(HistorySettings::parse_max_entries("abc"), None);

    let clamped_low = HistorySettings {
        enabled: false,
        max_entries: 1,
        autosuggest: false,
    }
    .sanitized();
    assert_eq!(clamped_low.max_entries, MIN_HISTORY_MAX_ENTRIES);
    assert!(!clamped_low.enabled);
    let clamped_high = HistorySettings {
        enabled: true,
        max_entries: usize::MAX,
        autosuggest: true,
    }
    .sanitized();
    assert_eq!(clamped_high.max_entries, MAX_HISTORY_MAX_ENTRIES);
    assert!(clamped_high.autosuggest);
}
