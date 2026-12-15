use souris_i18n::{Locale, inspect_catalog_schema, raw_catalog};

#[test]
fn all_locales_share_exact_keys_and_placeholders() {
    let reference = inspect_catalog_schema(Locale::FALLBACK, raw_catalog(Locale::FALLBACK))
        .expect("reference English catalog must parse cleanly");

    assert!(
        !reference.is_empty(),
        "reference catalog must contain messages"
    );

    for &locale in Locale::ALL {
        let schema = inspect_catalog_schema(locale, raw_catalog(locale))
            .unwrap_or_else(|e| panic!("catalog for {locale} failed to parse: {e}"));

        assert_eq!(
            schema.keys().collect::<Vec<_>>(),
            reference.keys().collect::<Vec<_>>(),
            "locale `{locale}` keys drifted from reference locale `{}`",
            Locale::FALLBACK
        );

        for (key, expected_vars) in &reference {
            let actual_vars = schema
                .get(key)
                .expect("verified key parity above ensures key presence");
            assert_eq!(
                actual_vars, expected_vars,
                "placeholder mismatch for key `{key}` in locale `{locale}`"
            );
        }
    }
}
