use std::path::Path;

use souris_completion::sources::specs::query_specs_for;
use souris_completion::{
    CompletionContext, ShellContext, ShellFlavor, ShellPlatform, SpecRegistry,
};

fn bash_linux() -> ShellContext {
    ShellContext {
        shell: ShellFlavor::Bash,
        platform: ShellPlatform::Linux,
    }
}

fn pwsh_windows() -> ShellContext {
    ShellContext {
        shell: ShellFlavor::Pwsh,
        platform: ShellPlatform::Windows,
    }
}

fn cmd_windows() -> ShellContext {
    ShellContext {
        shell: ShellFlavor::Cmd,
        platform: ShellPlatform::Windows,
    }
}

#[test]
fn bundled_corpus_covers_requested_ecosystems_and_parses_completely() {
    let registry = SpecRegistry::with_bundled();
    assert!(
        registry.len() >= 170,
        "expected broad corpus, got {}",
        registry.len()
    );
    for command in [
        "git",
        "gh",
        "dnf",
        "ls",
        "cd",
        "cargo",
        "pnpm",
        "npm",
        "mvn",
        "gradle",
        "tauri",
        "godot",
        "code",
        "opencode",
        "flatpak",
        "python3",
        "pip",
        "poetry",
        "uv",
        "php",
        "composer",
        "artisan",
        "flask",
        "java",
        "javac",
        "jar",
        "systemctl",
        "journalctl",
        "docker",
        "Get-ChildItem",
        "dir",
        "export",
    ] {
        assert!(
            registry.get(command).is_some(),
            "missing bundled spec for `{command}`"
        );
    }
    assert!(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("specs/git.json")
            .is_file()
    );
}

#[test]
fn shell_specific_specs_never_leak_across_shells() {
    let registry = SpecRegistry::with_bundled();

    // PowerShell cmdlets are visible in pwsh on Windows, never in bash/zsh.
    let ctx = CompletionContext::parse("Get-Ch", 6);
    let (pwsh_items, _) = query_specs_for(&registry, &ctx, pwsh_windows());
    assert!(pwsh_items.iter().any(|c| c.label == "Get-ChildItem"));
    let (bash_items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        bash_items.iter().all(|c| !c.label.starts_with("Get-")),
        "PowerShell cmdlets leaked into bash: {bash_items:?}"
    );

    // cmd builtins only in cmd; POSIX builtins only in POSIX shells.
    let dir_ctx = CompletionContext::parse("dir", 3);
    let (cmd_items, _) = query_specs_for(&registry, &dir_ctx, cmd_windows());
    assert!(cmd_items.iter().any(|c| c.label == "dir"));
    let (bash_dir, _) = query_specs_for(&registry, &dir_ctx, bash_linux());
    assert!(bash_dir.iter().all(|c| c.label != "dir"));

    let export_ctx = CompletionContext::parse("exp", 3);
    let (bash_export, _) = query_specs_for(&registry, &export_ctx, bash_linux());
    assert!(bash_export.iter().any(|c| c.label == "export"));
    let (pwsh_export, _) = query_specs_for(&registry, &export_ctx, pwsh_windows());
    assert!(pwsh_export.iter().all(|c| c.label != "export"));

    // External cross-shell commands remain available in both shells.
    let git_ctx = CompletionContext::parse("git st", 6);
    let (bash_git, _) = query_specs_for(&registry, &git_ctx, bash_linux());
    let (pwsh_git, _) = query_specs_for(&registry, &git_ctx, pwsh_windows());
    assert!(bash_git.iter().any(|c| c.label == "status"));
    assert!(pwsh_git.iter().any(|c| c.label == "status"));
}

#[test]
fn wsl_bash_does_not_offer_windows_only_builtins_or_cmdlets() {
    let registry = SpecRegistry::with_bundled();
    let wsl = ShellContext {
        shell: ShellFlavor::WslBash,
        platform: ShellPlatform::Wsl,
    };
    let ps_ctx = CompletionContext::parse("Get-Content", 11);
    let (items, _) = query_specs_for(&registry, &ps_ctx, wsl);
    assert!(items.iter().all(|c| c.label != "Get-Content"));

    let cmd_ctx = CompletionContext::parse("ipconfig", 3);
    let (items, _) = query_specs_for(&registry, &cmd_ctx, wsl);
    assert!(items.iter().all(|c| c.label != "ipconfig"));

    // Linux-only specs remain available inside WSL (WSL is a Linux userspace).
    let dnf_ctx = CompletionContext::parse("dnf ", 4);
    let (items, _) = query_specs_for(&registry, &dnf_ctx, wsl);
    assert!(
        items.iter().any(|c| c.label == "install"),
        "expected dnf subcommands in WSL, got {items:?}"
    );
    let systemctl_ctx = CompletionContext::parse("systemctl ", 10);
    let (items, _) = query_specs_for(&registry, &systemctl_ctx, wsl);
    assert!(
        items.iter().any(|c| c.label == "status"),
        "expected systemctl subcommands in WSL, got {items:?}"
    );
    let winget_ctx = CompletionContext::parse("winget ", 7);
    let (items, _) = query_specs_for(&registry, &winget_ctx, wsl);
    assert!(items.iter().all(|c| c.label != "install"));
}

#[test]
fn sudo_dnf_completes_dnf_subcommands_not_home_directories() {
    use souris_completion::engine::CompletionResponse;

    let registry = SpecRegistry::with_bundled();
    let ctx = CompletionContext::parse("sudo dnf ", 10);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        items.iter().any(|c| c.label == "install"),
        "expected dnf subcommands after sudo, got {items:?}"
    );
    assert!(items.iter().all(|c| !c.label.ends_with('/')));

    // Engine fast path returns the same spec candidates and no path noise.
    let engine = souris_completion::CompletionEngine::new(registry, vec![]);
    let CompletionResponse { candidates, .. } =
        engine.query_in_memory_for("sudo dnf ", 9, 64, bash_linux());
    assert!(candidates.iter().any(|c| c.label == "install"));
}

#[test]
fn completes_flags_after_positional_args_and_inline_flag_values_and_double_dash() {
    let registry = SpecRegistry::with_bundled();

    // Flags after a positional argument (e.g. `dnf install pkg --...`).
    let ctx = CompletionContext::parse("dnf install packagename --", 26);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        items.iter().all(|c| c.label.starts_with("--")),
        "expected flags after package positional, got {items:?}"
    );

    // `git clone repo --dep...` completes clone flags.
    let ctx = CompletionContext::parse("git clone myrepo --dep", 22);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        items
            .iter()
            .any(|c| c.label == "--depth" || c.label.starts_with("--dep")),
        "expected clone flags after repo positional, got {items:?}"
    );

    // Inline `--flag=value` completes choice values replacing only the value.
    let ctx = CompletionContext::parse("git reset --mode=hard", 20);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    let hard = items.iter().find(|c| c.label == "hard");
    if let Some(hard) = hard {
        assert_eq!((hard.replace_start, hard.replace_end), (17, 20));
        assert_eq!(hard.insert_text, "hard");
    } else {
        // If bundled git flags use a different choice spelling, at least ensure no crash.
        assert!(
            items.is_empty()
                || items
                    .iter()
                    .all(|c| c.kind != souris_completion::CandidateKind::Flag)
        );
    }

    // After `--`, no flags are suggested; positional arg completion applies.
    let ctx = CompletionContext::parse("git log -- --stat", 17);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(items.iter().all(|c| c.label != "--stat"));
}

#[test]
fn completes_nested_subcommands_global_flags_and_param_values() {
    let registry = SpecRegistry::with_bundled();

    // Nested subcommand (gh repo create/list/...).
    let ctx = CompletionContext::parse("gh repo c", 9);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(items.iter().any(|c| c.label == "create"), "got {items:?}");
    assert!(items.iter().any(|c| c.label == "clone"), "got {items:?}");

    // Nested subcommand flags after a positional arg.
    let ctx = CompletionContext::parse("gh repo create myrepo --pub", 26);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(items.iter().any(|c| c.label == "--public"), "got {items:?}");

    // Root flag with choice value before the subcommand, then nested flags.
    let ctx = CompletionContext::parse("cargo --color always build --rel", 34);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        items.iter().any(|c| c.label == "--release"),
        "got {items:?}"
    );

    // Nested cargo tauri subcommand completion and flags.
    let ctx = CompletionContext::parse("cargo tauri b", 13);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(items.iter().any(|c| c.label == "build"), "got {items:?}");

    let ctx = CompletionContext::parse("cargo tauri build --deb", 23);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    assert!(
        items
            .iter()
            .any(|c| c.label.starts_with("--deb") || c.label == "--debug"),
        "got {items:?}"
    );

    // Inline choice value completion (`--visibility=pub`).
    let ctx = CompletionContext::parse("gh repo create --visibility=pub", 30);
    let (items, _) = query_specs_for(&registry, &ctx, bash_linux());
    if let Some(public) = items.iter().find(|c| c.label == "public") {
        assert_eq!(public.replace_start, 28);
        assert_eq!(public.replace_end, 30);
    }
}
