use souris_command_history::PrefixIndex;

#[test]
fn literal_prefix_ranks_by_usage_count_desc_with_recency_tie_break_and_no_fuzzy() {
    let mut idx = PrefixIndex::new(10_000);

    // Record several `p*` and `git *` commands with varying counts and timestamps.
    idx.record("pwd", 100);
    idx.record("python3 app.py", 200);
    idx.record("python3 app.py", 300);
    idx.record("python3 app.py", 400);
    idx.record("ps aux", 500);
    idx.record("ps aux", 600);
    idx.record("ping localhost", 900);
    idx.record("ping localhost", 950);

    // Prefix `p`: `python3 app.py` (3x) first, then tie between `ping localhost` (2x, t=950)
    // and `ps aux` (2x, t=600), then `pwd` (1x).
    let p_matches = idx.search_prefix("p", 10);
    let cmds: Vec<&str> = p_matches.iter().map(|e| e.command.as_str()).collect();
    assert_eq!(
        cmds,
        vec!["python3 app.py", "ping localhost", "ps aux", "pwd"]
    );

    // Adding more characters narrows strictly by literal prefix.
    let py_matches = idx.search_prefix("py", 10);
    assert_eq!(py_matches.len(), 1);
    assert_eq!(py_matches[0].command, "python3 app.py");

    // Multi-word prefix (`git c` -> `git commit ...`), strictly no fuzzy matches (`gcm` -> none).
    idx.record("git checkout main", 1_000);
    idx.record("git commit -m 'fix'", 1_100);
    idx.record("git commit -m 'fix'", 1_200);
    idx.record("git status", 1_300);

    let git_c = idx.search_prefix("git c", 10);
    assert_eq!(
        git_c.iter().map(|e| e.command.as_str()).collect::<Vec<_>>(),
        vec!["git commit -m 'fix'", "git checkout main"]
    );
    assert!(
        idx.search_prefix("gcm", 10).is_empty(),
        "history prefix search must be strictly literal (no fuzzy matching in v1)"
    );
    assert!(
        idx.search_prefix("", 10).is_empty(),
        "empty prefix must not emit completion matches"
    );
}
