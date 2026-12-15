use std::path::Path;

use souris_completion::SpecRegistry;

#[test]
fn merges_user_specs_on_top_of_bundled_and_collects_errors_without_crashing() {
    let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/specs");
    let (reg, errors) = SpecRegistry::load_with_user_dir(Some(&fixtures_dir));

    // Bundled `git` subcommands remain intact AND user `my-alias` was merged in!
    let git = reg.get("git").expect("git spec must exist");
    assert!(git.subcommands.contains_key("commit"));
    assert!(git.subcommands.contains_key("my-alias"));
    assert_eq!(git.description.as_deref(), Some("Custom git override"));

    // Invalid fixture files (`bad_version.json`, `unknown_field.json`) reported cleanly.
    assert_eq!(
        errors.len(),
        2,
        "expected 2 validation errors, got {errors:?}"
    );
    let err_files: Vec<&str> = errors.iter().map(|e| e.file_name()).collect();
    assert!(err_files.contains(&"bad_version.json"));
    assert!(err_files.contains(&"unknown_field.json"));
}
