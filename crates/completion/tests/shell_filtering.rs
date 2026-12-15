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
}
