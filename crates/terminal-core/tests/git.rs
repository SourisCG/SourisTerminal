use std::fs;
use std::path::Path;

use souris_terminal_core::blocks::{
    GitBranch, GitCommandError, GitShellKind, git_branch_for_cwd, git_switch_command,
    list_git_branches, parse_git_head, quote_shell_arg, resolve_git_repo,
};

fn init_fake_repo(root: &Path) {
    let git = root.join(".git");
    fs::create_dir_all(git.join("refs/heads/feature")).unwrap();
    fs::create_dir_all(git.join("refs/remotes/origin/feature")).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(git.join("refs/heads/main"), "0123456789abcdef\n").unwrap();
    fs::write(git.join("refs/heads/feature/login"), "abcdef0123\n").unwrap();
    fs::write(git.join("refs/remotes/origin/main"), "0123456789abcdef\n").unwrap();
    fs::write(
        git.join("refs/remotes/origin/feature/remote-only"),
        "fedcba9876\n",
    )
    .unwrap();
    fs::write(
        git.join("refs/remotes/origin/HEAD"),
        "ref: refs/remotes/origin/main\n",
    )
    .unwrap();
    fs::write(
        git.join("packed-refs"),
        "# pack-refs with: peeled fully-peeled\n\
         aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa refs/heads/packed-old\n\
         bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb refs/remotes/origin/topic\n",
    )
    .unwrap();
}

#[test]
fn resolves_head_and_branches_from_loose_refs_packed_refs_and_remotes() {
    let dir = tempfile::tempdir().unwrap();
    init_fake_repo(dir.path());
    let nested = dir.path().join("src/deep");
    fs::create_dir_all(&nested).unwrap();

    let cwd = nested.to_string_lossy();
    assert_eq!(git_branch_for_cwd(&cwd).as_deref(), Some("main"));
    let repo = resolve_git_repo(&nested).expect("repo must resolve");
    assert_eq!(repo.worktree_root, dir.path());
    assert_eq!(repo.git_dir, dir.path().join(".git"));

    let branches = list_git_branches(&nested);
    let locals: Vec<&str> = branches
        .iter()
        .filter(|branch| !branch.is_remote())
        .map(|branch| branch.name.as_str())
        .collect();
    assert_eq!(locals, vec!["feature/login", "main", "packed-old"]);
    assert!(
        branches
            .iter()
            .find(|b| b.name == "main")
            .unwrap()
            .is_current
    );
    assert!(
        !branches
            .iter()
            .find(|b| b.name == "feature/login")
            .unwrap()
            .is_current
    );

    let remotes: Vec<&str> = branches
        .iter()
        .filter(|branch| branch.is_remote())
        .map(|branch| branch.name.as_str())
        .collect();
    assert_eq!(
        remotes,
        vec!["origin/feature/remote-only", "origin/main", "origin/topic"]
    );
    assert!(
        branches
            .iter()
            .all(|branch| !branch.name.ends_with("/HEAD"))
    );
    let remote_topic = branches
        .iter()
        .find(|branch| branch.name == "origin/feature/remote-only")
        .unwrap();
    assert_eq!(remote_topic.remote.as_deref(), Some("origin"));
    assert_eq!(remote_topic.local_name, "feature/remote-only");

    // Ordering is locals first then remotes.
    let first_remote = branches.iter().position(|b| b.is_remote()).unwrap();
    assert!(first_remote > 0);
    assert!(branches[..first_remote].iter().all(|b| !b.is_remote()));
    assert!(branches[first_remote..].iter().all(|b| b.is_remote()));
}

#[test]
fn supports_gitdir_pointer_files_and_linked_worktree_common_dir() {
    let root = tempfile::tempdir().unwrap();
    let main_git = root.path().join("main/.git");
    fs::create_dir_all(main_git.join("refs/heads")).unwrap();
    fs::write(main_git.join("refs/heads/worktree-branch"), "abcdef\n").unwrap();
    let worktree_git = main_git.join("worktrees/linked");
    fs::create_dir_all(&worktree_git).unwrap();
    fs::write(
        worktree_git.join("HEAD"),
        "ref: refs/heads/worktree-branch\n",
    )
    .unwrap();
    fs::write(worktree_git.join("commondir"), "../..\n").unwrap();

    let linked = root.path().join("linked");
    fs::create_dir_all(&linked).unwrap();
    fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", worktree_git.display()),
    )
    .unwrap();

    assert_eq!(
        git_branch_for_cwd(&linked.to_string_lossy()).as_deref(),
        Some("worktree-branch")
    );
    let repo = resolve_git_repo(&linked).unwrap();
    assert_eq!(repo.git_dir, worktree_git);
    assert_eq!(
        fs::canonicalize(&repo.common_dir).unwrap(),
        fs::canonicalize(&main_git).unwrap()
    );
    let branches = list_git_branches(&linked);
    assert!(branches.iter().any(|branch| {
        branch.name == "worktree-branch" && branch.is_current && !branch.is_remote()
    }));
}

#[test]
fn detached_head_and_invalid_refs_are_handled_safely() {
    let root = tempfile::tempdir().unwrap();
    let git = root.path().join(".git");
    fs::create_dir_all(git.join("refs/heads")).unwrap();
    fs::write(
        git.join("HEAD"),
        "0123456789abcdef0123456789abcdef01234567\n",
    )
    .unwrap();
    fs::write(git.join("refs/heads/-leading-dash"), "abc\n").unwrap();
    fs::write(git.join("refs/heads/bad..name"), "abc\n").unwrap();
    assert_eq!(
        parse_git_head("0123456789abcdef0123456789abcdef01234567"),
        Some("0123456".to_owned())
    );
    assert_eq!(parse_git_head("not-a-ref"), None);
    let branches = list_git_branches(root.path());
    assert!(
        branches.is_empty(),
        "invalid/current-less refs should be ignored: {branches:?}"
    );
}

#[test]
fn builds_safe_local_and_remote_switch_commands_with_shell_quoting() {
    let local = GitBranch {
        name: "feature/login".to_owned(),
        local_name: "feature/login".to_owned(),
        remote: None,
        is_current: false,
    };
    assert_eq!(
        git_switch_command(&local, &[], GitShellKind::Posix).unwrap(),
        "git switch 'feature/login'"
    );

    let remote = GitBranch {
        name: "origin/topic".to_owned(),
        local_name: "topic".to_owned(),
        remote: Some("origin".to_owned()),
        is_current: false,
    };
    assert_eq!(
        git_switch_command(&remote, &[], GitShellKind::Posix).unwrap(),
        "git switch -c 'topic' --track 'origin/topic'"
    );
    assert_eq!(
        git_switch_command(&remote, &["topic".to_owned()], GitShellKind::Posix).unwrap(),
        "git switch 'topic'"
    );
    assert_eq!(
        git_switch_command(&local, &[], GitShellKind::PowerShell).unwrap(),
        "git switch 'feature/login'"
    );
    assert_eq!(
        git_switch_command(&local, &[], GitShellKind::Cmd).unwrap(),
        "git switch feature/login"
    );

    assert_eq!(
        quote_shell_arg("o'neil", GitShellKind::Posix).unwrap(),
        "'o'\\''neil'"
    );
    assert_eq!(
        quote_shell_arg("o'neil", GitShellKind::PowerShell).unwrap(),
        "'o''neil'"
    );
    assert_eq!(
        quote_shell_arg("bad name", GitShellKind::Cmd),
        Err(GitCommandError::UnsupportedShellCharacters)
    );

    let invalid = GitBranch {
        name: "-x".to_owned(),
        local_name: "-x".to_owned(),
        remote: None,
        is_current: false,
    };
    assert_eq!(
        git_switch_command(&invalid, &[], GitShellKind::Posix),
        Err(GitCommandError::InvalidBranchName)
    );
}
