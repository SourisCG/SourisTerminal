use std::collections::HashMap;

use souris_i18n::{Catalog, I18n, Locale, MessageId};

#[test]
fn unknown_locale_tag_falls_back_to_english() {
    assert_eq!(Locale::from_tag("fr-FR"), None);
    assert_eq!(Locale::resolve_or_fallback("fr-FR"), Locale::En);
    assert_eq!(Locale::resolve_or_fallback("es_MX.UTF-8"), Locale::Es);
    assert_eq!(Locale::resolve_or_fallback("ES-es"), Locale::Es);
    assert_eq!(Locale::resolve_or_fallback("en_US@euro"), Locale::En);
}

#[test]
fn missing_key_in_active_locale_falls_back_to_english() {
    let mut catalogs = HashMap::new();
    catalogs.insert(
        Locale::En,
        Catalog::from_ftl(
            Locale::En,
            "greeting = Hello { $name }\nonly-english = Fallback text\n",
        )
        .unwrap(),
    );
    catalogs.insert(
        Locale::Es,
        Catalog::from_ftl(Locale::Es, "greeting = Hola { $name }\n").unwrap(),
    );

    let i18n = I18n::from_catalogs(Locale::Es, catalogs);
    assert_eq!(
        i18n.translate_key("greeting", &[("name", "Ana".to_owned())]),
        "Hola Ana"
    );
    assert_eq!(i18n.translate_key("only-english", &[]), "Fallback text");
}

#[test]
fn hot_locale_switching_updates_translations_immediately() {
    let i18n = I18n::with_locale(Locale::En).unwrap();
    assert_eq!(i18n.locale(), Locale::En);
    assert_eq!(i18n.t(MessageId::TabNew), "New tab");

    i18n.set_locale(Locale::Es);
    assert_eq!(i18n.locale(), Locale::Es);
    assert_eq!(i18n.t(MessageId::TabNew), "Nueva pestaña");

    i18n.set_locale(Locale::En);
    assert_eq!(i18n.t(MessageId::TabNew), "New tab");
}
