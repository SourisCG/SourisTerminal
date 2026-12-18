use std::fs;

use souris_completion::sources::paths::PathCompleter;
use souris_completion::{
    CandidateSource, CompletionContext, CompletionEngine, CompletionRequest,
    DEFAULT_COMPLETION_LIMIT, ShellContext, ShellFlavor, ShellPlatform, SpecRegistry,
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
fn powershell_and_cmd_keep_windows_backslash_paths_and_quotes() {
    let line = r"cd C:\Users\Ana\pro";
    let ctx = CompletionContext::parse_for_shell(line, line.len(), pwsh_windows());
    assert_eq!(ctx.command.as_deref(), Some("cd"));
    assert_eq!(ctx.current_word, r"C:\Users\Ana\pro");
    assert_eq!(ctx.replace_start, 3);
    assert_eq!(ctx.replace_end, line.len());
    assert!(!ctx.is_command_position);

    let quoted = r#"type "C:\Program Files\foo""#;
    let ctx = CompletionContext::parse_for_shell(quoted, quoted.len(), cmd_windows());
    assert_eq!(ctx.command.as_deref(), Some("type"));
    assert_eq!(ctx.current_word, r"C:\Program Files\foo");
    assert_eq!(ctx.replace_start, 5);
    assert_eq!(ctx.replace_end, quoted.len());

    // PowerShell single-quoted strings escape apostrophes by doubling them.
    let ps_quoted = r"Get-Item 'C:\It''s here'";
    let ctx = CompletionContext::parse_for_shell(ps_quoted, ps_quoted.len(), pwsh_windows());
    assert_eq!(ctx.current_word, r"C:\It's here");
}

#[test]
fn cmd_splits_on_single_ampersand_but_powershell_preserves_it() {
    let line = r"echo hi & dir C:\Win";
    let ctx = CompletionContext::parse_for_shell(line, line.len(), cmd_windows());
    assert_eq!(ctx.command.as_deref(), Some("dir"));
    assert_eq!(ctx.current_word, r"C:\Win");

    // `2>&1` redirection is not a command separator in cmd.
    let redir = "echo hi 2>&1";
    let ctx = CompletionContext::parse_for_shell(redir, redir.len(), cmd_windows());
    assert_eq!(ctx.command.as_deref(), Some("echo"));
    assert_eq!(ctx.preceding_args, vec!["hi".to_owned()]);
    assert_eq!(ctx.current_word, "2>&1");

    // PowerShell uses `&` as call operator, not a separator, and backtick escapes.
    let ps = "echo `; still & same";
    let ctx = CompletionContext::parse_for_shell(ps, ps.len(), pwsh_windows());
    assert_eq!(ctx.command.as_deref(), Some("echo"));
    assert_eq!(ctx.current_word, "same");
}

#[test]
fn path_completion_uses_shell_separator_and_quoting() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("My Folder")).unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::create_dir(dir.path().join("sub/Inner")).unwrap();
    fs::write(dir.path().join("plain.txt"), "").unwrap();

    let mut completer = PathCompleter::new();

    // PowerShell: directories end with `\` and spaced names are single-quoted.
    let ctx = CompletionContext::parse("dir ", 4);
    let items = completer.query_for_shell(dir.path(), &ctx, false, pwsh_windows());
    let folder = items
        .iter()
        .find(|c| c.label == "My Folder\\")
        .expect("PowerShell directory label uses backslash");
    assert_eq!(folder.insert_text, r"'My Folder\'");
    let file = items
        .iter()
        .find(|c| c.label == "plain.txt")
        .expect("plain file suggestion");
    assert_eq!(file.insert_text, "plain.txt");

    // cmd: directories end with `\` and spaced names are double-quoted.
    let items = completer.query_for_shell(dir.path(), &ctx, false, cmd_windows());
    let folder = items
        .iter()
        .find(|c| c.label == "My Folder\\")
        .expect("cmd directory label uses backslash");
    assert_eq!(folder.insert_text, "\"My Folder\\\"");

    // POSIX bash: `/` separator and single-quoted spaced names.
    let items = completer.query_for_shell(dir.path(), &ctx, false, bash_linux());
    let folder = items
        .iter()
        .find(|c| c.label == "My Folder/")
        .expect("bash directory label uses slash");
    assert_eq!(folder.insert_text, "'My Folder/'");

    // Typed separator style is preserved inside nested paths.
    let nested = "dir sub/";
    let ctx = CompletionContext::parse_for_shell(nested, nested.len(), pwsh_windows());
    let items = completer.query_for_shell(dir.path(), &ctx, false, pwsh_windows());
    let inner = items
        .iter()
        .find(|c| c.label == "Inner/")
        .expect("nested directory suggestion");
    assert_eq!(inner.insert_text, "sub/Inner/");
}

#[test]
fn engine_uses_shell_aware_path_insertion_for_powershell() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("My Folder")).unwrap();
    let engine = CompletionEngine::new(SpecRegistry::with_bundled(), vec![]);
    let line = "ls ./My";
    let resp = engine.query_sync(&CompletionRequest {
        generation: 1,
        line: line.to_owned(),
        cursor_byte: line.len(),
        cwd: dir.path().to_path_buf(),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: pwsh_windows(),
        wsl: None,
    });
    let path = resp
        .candidates
        .iter()
        .find(|c| c.source == CandidateSource::Path && c.label == "My Folder/")
        .expect("expected PowerShell path candidate");
    assert_eq!(path.insert_text, "'./My Folder/'");
}
