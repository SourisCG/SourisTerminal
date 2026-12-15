use souris_completion::CompletionContext;

#[test]
fn parses_command_subcommand_flags_quotes_and_pipeline_segments() {
    let ctx1 = CompletionContext::parse("git", 3);
    assert!(ctx1.is_command_position);
    assert_eq!(ctx1.command.as_deref(), Some("git"));
    assert_eq!(ctx1.current_word, "git");
    assert_eq!((ctx1.replace_start, ctx1.replace_end), (0, 3));

    let ctx2 = CompletionContext::parse("git commit --am", 15);
    assert!(!ctx2.is_command_position);
    assert!(ctx2.is_flag_position);
    assert_eq!(ctx2.command.as_deref(), Some("git"));
    assert_eq!(ctx2.preceding_args, vec!["commit"]);
    assert_eq!(ctx2.current_word, "--am");
    assert_eq!((ctx2.replace_start, ctx2.replace_end), (11, 15));

    // Trailing space starts a new empty token and tracks previous flag.
    let ctx3 = CompletionContext::parse("git -C ", 7);
    assert!(!ctx3.is_command_position);
    assert_eq!(ctx3.current_word, "");
    assert_eq!(ctx3.previous_flag.as_deref(), Some("-C"));
    assert_eq!((ctx3.replace_start, ctx3.replace_end), (7, 7));

    // Pipeline / logical operator splits to the current segment while keeping raw_prefix intact.
    let ctx4 = CompletionContext::parse("echo 'hi | there' && cargo cl", 29);
    assert_eq!(ctx4.raw_prefix, "echo 'hi | there' && cargo cl");
    assert_eq!(ctx4.command.as_deref(), Some("cargo"));
    assert_eq!(ctx4.current_word, "cl");
    assert!(!ctx4.is_command_position);
}

#[test]
fn resolves_effective_command_after_sudo_env_and_other_wrappers() {
    let ctx = CompletionContext::parse("sudo dnf ", 9);
    assert!(!ctx.is_command_position);
    assert_eq!(ctx.command.as_deref(), Some("dnf"));
    assert_eq!(ctx.preceding_args, Vec::<String>::new());
    assert_eq!(ctx.current_word, "");
    assert_eq!((ctx.replace_start, ctx.replace_end), (9, 9));

    let ctx = CompletionContext::parse("sudo dnf inst", 13);
    assert_eq!(ctx.command.as_deref(), Some("dnf"));
    assert_eq!(ctx.current_word, "inst");
    assert_eq!((ctx.replace_start, ctx.replace_end), (9, 13));

    let ctx = CompletionContext::parse("sudo -u root dnf i", 18);
    assert_eq!(ctx.command.as_deref(), Some("dnf"));
    assert_eq!(ctx.current_word, "i");
    assert_eq!((ctx.replace_start, ctx.replace_end), (17, 18));

    let ctx = CompletionContext::parse("sudo dn", 7);
    assert!(ctx.is_command_position);
    assert_eq!(ctx.current_word, "dn");
    assert_eq!((ctx.replace_start, ctx.replace_end), (5, 7));

    let ctx = CompletionContext::parse("sudo ", 5);
    assert!(ctx.is_command_position);
    assert_eq!(ctx.command, None);
    assert_eq!(ctx.current_word, "");

    let ctx = CompletionContext::parse("env FOO=bar git co", 18);
    assert_eq!(ctx.command.as_deref(), Some("git"));
    assert_eq!(ctx.current_word, "co");

    let ctx = CompletionContext::parse("FOO=1 BAR=2 cargo build", 23);
    assert_eq!(ctx.command.as_deref(), Some("cargo"));
    assert_eq!(ctx.current_word, "build");

    let ctx = CompletionContext::parse("timeout 5s gh pr ", 17);
    assert_eq!(ctx.command.as_deref(), Some("gh"));
    assert_eq!(ctx.preceding_args, vec!["pr"]);
}
