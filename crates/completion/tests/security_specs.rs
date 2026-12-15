use souris_completion::spec::loader::{MAX_JSON_DEPTH, MAX_SPEC_ENTRIES, MAX_SPEC_FILE_BYTES};
use souris_completion::{SpecLoadError, parse_spec_str};

#[test]
fn rejects_oversized_deeply_nested_excess_entries_unknown_fields_and_sanitizes_bidi() {
    // 1. Oversized file rejected before JSON parse.
    let huge = " ".repeat(MAX_SPEC_FILE_BYTES + 10);
    assert!(matches!(
        parse_spec_str("huge.json", &huge),
        Err(SpecLoadError::TooLarge { .. })
    ));

    // 2. Excessive JSON nesting depth rejected before serde recursion.
    let deep = format!(
        "{}{}",
        "{".repeat(MAX_JSON_DEPTH + 4),
        "}".repeat(MAX_JSON_DEPTH + 4)
    );
    assert!(matches!(
        parse_spec_str("deep.json", &deep),
        Err(SpecLoadError::NestingTooDeep { .. })
    ));

    // 3. Unknown executable-script field rejected (`deny_unknown_fields`).
    let with_script = r#"{"version":1,"command":"foo","exec":"whoami"}"#;
    assert!(matches!(
        parse_spec_str("exec.json", with_script),
        Err(SpecLoadError::InvalidJson { .. })
    ));

    // 4. Excessive entry count rejected.
    let mut flags = Vec::new();
    for i in 0..=MAX_SPEC_ENTRIES {
        flags.push(format!(r#"{{"names":["--f{i}"],"arg":"none"}}"#));
    }
    let bomb = format!(
        r#"{{"version":1,"command":"bomb","flags":[{}]}}"#,
        flags.join(",")
    );
    assert!(matches!(
        parse_spec_str("bomb.json", &bomb),
        Err(SpecLoadError::Validation { .. })
    ));

    // 5. Control and bidi override characters are stripped from descriptions.
    let bidi = r#"{"version":1,"command":"clean","description":"safe\u202Eevil\u001b[31m"}"#;
    let parsed = parse_spec_str("bidi.json", bidi).expect("valid spec sanitizes description");
    assert_eq!(parsed.description.as_deref(), Some("safeevil[31m"));
}
