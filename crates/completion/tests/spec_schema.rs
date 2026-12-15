use souris_completion::sources::specs::query_specs;
use souris_completion::{ArgType, CompletionContext, SpecRegistry};

#[test]
fn bundled_specs_cover_subcommands_flags_choices_and_typed_args() {
    let reg = SpecRegistry::with_bundled();
    assert!(reg.get("git").is_some());
    assert!(reg.get("cargo").is_some());
    assert!(reg.get("docker").is_some());
    assert!(reg.get("kubectl").is_some());

    // `git -C ` hints directory completion.
    let ctx_dir = CompletionContext::parse("git -C ", 7);
    let (_, hint) = query_specs(&reg, &ctx_dir);
    assert!(hint.files && hint.directories_only);

    // `git commit --am` suggests `--amend`.
    let ctx_flag = CompletionContext::parse("git commit --am", 15);
    let (flags, _) = query_specs(&reg, &ctx_flag);
    assert!(flags.iter().any(|c| c.label == "--amend"));

    // Nested subcommands: `docker compose u` -> `up`.
    let ctx_nested = CompletionContext::parse("docker compose u", 16);
    let (subs, _) = query_specs(&reg, &ctx_nested);
    assert!(subs.iter().any(|c| c.label == "up"));

    // Choice argument values: `kubectl get -o y` -> `yaml`.
    let ctx_choice = CompletionContext::parse("kubectl get -o y", 16);
    let (choices, _) = query_specs(&reg, &ctx_choice);
    assert!(choices.iter().any(|c| c.label == "yaml"));

    // Positional choice values: `kubectl get po` -> `pods`.
    let ctx_pos = CompletionContext::parse("kubectl get po", 14);
    let (pos_choices, _) = query_specs(&reg, &ctx_pos);
    assert!(pos_choices.iter().any(|c| c.label == "pods"));

    assert_eq!(reg.get("git").unwrap().flags[0].arg, ArgType::Directory);
}
