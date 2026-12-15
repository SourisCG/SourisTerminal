use std::fs;
use std::path::PathBuf;

use souris_completion::CompletionContext;
use souris_completion::sources::paths::PathCompleter;

#[test]
fn completes_files_directories_hidden_filter_and_wsl_unc_mapping() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "").unwrap();
    fs::write(dir.path().join("README.md"), "").unwrap();

    let mut completer = PathCompleter::new();
    let ctx = CompletionContext::parse("ls ", 3);
    let all = completer.query(dir.path(), &ctx, false);
    let labels: Vec<&str> = all.iter().map(|c| c.label.as_str()).collect();
    assert!(labels.contains(&"src/"));
    assert!(labels.contains(&"Cargo.toml"));
    assert!(
        !labels.contains(&".git/"),
        "hidden entries require leading `.`"
    );

    // Directories-only filtering (e.g. `git -C `).
    let dirs_only = completer.query(dir.path(), &ctx, true);
    assert_eq!(dirs_only.len(), 1);
    assert_eq!(dirs_only[0].label, "src/");

    // Leading dot reveals hidden directories.
    let dot_ctx = CompletionContext::parse("ls .g", 5);
    let hidden = completer.query(dir.path(), &dot_ctx, false);
    assert!(hidden.iter().any(|c| c.label == ".git/"));

    // Windows WSL UNC path mapping.
    assert_eq!(
        PathCompleter::map_wsl_cwd("Ubuntu", "/home/souris/repo"),
        PathBuf::from(r"\\wsl.localhost\Ubuntu\home\souris\repo")
    );
}
