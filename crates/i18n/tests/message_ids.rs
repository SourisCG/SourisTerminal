use std::collections::BTreeSet;

use souris_i18n::{I18n, Locale, MessageId, inspect_catalog_schema, raw_catalog};

#[test]
fn every_message_id_resolves_in_every_locale() {
    let schema = inspect_catalog_schema(Locale::FALLBACK, raw_catalog(Locale::FALLBACK)).unwrap();

    // Ensure every catalog key is covered by a MessageId and vice versa.
    let declared_keys: BTreeSet<String> = MessageId::ALL
        .iter()
        .map(|id| id.key().to_owned())
        .collect();
    let catalog_keys: BTreeSet<String> = schema.keys().cloned().collect();
    assert_eq!(
        declared_keys, catalog_keys,
        "MessageId::ALL and en.ftl keys must match 1-to-1"
    );

    for &locale in Locale::ALL {
        let i18n = I18n::with_locale(locale).unwrap();
        for &id in MessageId::ALL {
            let expected_vars: BTreeSet<String> =
                id.placeholders().iter().map(|p| (*p).to_owned()).collect();
            assert_eq!(
                schema.get(id.key()).unwrap(),
                &expected_vars,
                "MessageId::{id:?} placeholder metadata must match catalog"
            );

            let args: Vec<(&'static str, String)> = id
                .placeholders()
                .iter()
                .map(|name| (*name, "42".to_owned()))
                .collect();
            let rendered = i18n.t_args(id, &args);
            assert!(
                !rendered.trim().is_empty(),
                "message {id:?} rendered empty in locale {locale}"
            );
            assert_ne!(
                rendered,
                id.key(),
                "message {id:?} fell back to raw key in locale {locale}"
            );
        }
    }
}
