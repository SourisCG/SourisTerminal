use std::fs;

use souris_completion::sources::executables::ExecutableIndex;
use souris_completion::sources::paths::resolve_wsl_search_dir;
use souris_completion::{
    CandidateSource, CompletionContext, CompletionEngine, CompletionRequest,
    DEFAULT_COMPLETION_LIMIT, ShellContext, ShellFlavor, ShellPlatform, SpecRegistry,
    WslHostContext, quote_argument,
};

fn wsl_bash() -> ShellContext {
    ShellContext {
        shell: ShellFlavor::WslBash,
        platform: ShellPlatform::Wsl,
    }
}

#[test]
fn resolves_linux_search_dirs_for_wsl_tokens() {
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "", Some("/home/ana")),
        Some(("/home/ana/repo".to_owned(), String::new(), String::new()))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "src/ma", Some("/home/ana")),
        Some((
            "/home/ana/repo/src/".to_owned(),
            "src/".to_owned(),
            "ma".to_owned()
        ))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "/usr/li", Some("/home/ana")),
        Some(("/usr/".to_owned(), "/usr/".to_owned(), "li".to_owned()))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "/", Some("/home/ana")),
        Some(("/".to_owned(), "/".to_owned(), String::new()))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "~/Doc", Some("/home/ana")),
        Some(("/home/ana".to_owned(), "~/".to_owned(), "Doc".to_owned()))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "~/projects/ap", Some("/home/ana")),
        Some((
            "/home/ana/projects/".to_owned(),
            "~/projects/".to_owned(),
            "ap".to_owned()
        ))
    );
    assert_eq!(
        resolve_wsl_search_dir("/home/ana/repo", "~/Doc", None),
        None
    );
}

#[test]
fn wsl_context_maps_host_paths_and_quotes_as_posix() {
    let ctx = WslHostContext::new("Ubuntu", Some("/home/ana"), vec!["/usr/bin".to_owned()])
        .expect("valid WSL context");
    assert_eq!(
        ctx.host_path("/home/ana/repo"),
        std::path::PathBuf::from(r"\\wsl.localhost\Ubuntu\home\ana\repo")
    );
    assert!(WslHostContext::new("../bad", None, vec![]).is_none());
    assert_eq!(
        quote_argument("My Folder/file", wsl_bash()),
        "'My Folder/file'"
    );
    assert!(!wsl_bash().prefers_backslash_paths());
}

#[test]
fn wsl_executables_scan_only_linux_dirs_and_do_not_leak_windows_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("mytool"), "").unwrap();
    fs::write(dir.path().join("other.txt"), "").unwrap();
    fs::create_dir(dir.path().join("nested")).unwrap();
    let names = ExecutableIndex::scan_wsl_dirs(&[dir.path().to_path_buf()]);
    assert_eq!(names, vec!["mytool".to_owned(), "other.txt".to_owned()]);

    let mut index = ExecutableIndex::new();
    let ctx = CompletionContext::parse_for_shell("myt", 3, wsl_bash());
    let wsl = WslHostContext {
        distro: "Ubuntu".to_owned(),
        home: None,
        path_dirs: Vec::new(),
    };
    assert!(index.query_for_wsl(&ctx, 10, wsl_bash(), &wsl).is_empty());
}

#[test]
fn wsl_specs_include_linux_tools_and_use_linux_display_paths() {
    let engine = CompletionEngine::new(SpecRegistry::with_bundled(), vec![]);
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("My Folder")).unwrap();
    let line = "ls ./My";
    let resp = engine.query_sync(&CompletionRequest {
        generation: 1,
        line: line.to_owned(),
        cursor_byte: line.len(),
        cwd: dir.path().to_path_buf(),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: wsl_bash(),
        wsl: None,
    });
    // Non-WSL host cwd still completes with POSIX paths (WSL quoting/separator).
    let path = resp
        .candidates
        .iter()
        .find(|c| c.source == CandidateSource::Path && c.label == "My Folder/")
        .expect("expected WSL path candidate");
    assert_eq!(path.insert_text, "'./My Folder/'");

    let empty_wsl = WslHostContext::new("Ubuntu", Some("/home/ana"), Vec::new()).unwrap();
    let resp = engine.query_sync(&CompletionRequest {
        generation: 2,
        line: "dnf ".to_owned(),
        cursor_byte: 4,
        cwd: std::path::PathBuf::from("/home/ana/repo"),
        limit: DEFAULT_COMPLETION_LIMIT,
        shell: wsl_bash(),
        wsl: Some(empty_wsl),
    });
    assert!(resp.candidates.iter().any(|c| c.label == "install"));
    assert!(
        resp.candidates
            .iter()
            .all(|c| c.source != CandidateSource::Executable)
    );
}
