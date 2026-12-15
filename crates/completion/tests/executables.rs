use std::fs;

use souris_completion::CompletionContext;
use souris_completion::sources::executables::ExecutableIndex;

#[test]
fn scans_windows_pathext_and_unix_executable_bits() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("mytool.exe"), b"").unwrap();
    fs::write(dir.path().join("helper.cmd"), b"").unwrap();
    fs::write(dir.path().join("notes.txt"), b"").unwrap();

    // Cross-platform PATHEXT scan works on both Linux and Windows hosts.
    let win_execs =
        ExecutableIndex::scan_dirs(&[dir.path().to_path_buf()], Some(".EXE;.CMD;.BAT;.PS1"));
    assert_eq!(win_execs, vec!["helper".to_owned(), "mytool".to_owned()]);

    let idx = ExecutableIndex::new();
    let ctx = CompletionContext::parse("myt", 3);
    let matches = idx.query_from_names(&win_execs, &ctx, 10);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].label, "mytool");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let unix_bin = dir.path().join("souris-run");
        fs::write(&unix_bin, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&unix_bin, fs::Permissions::from_mode(0o755)).unwrap();

        let unix_execs = ExecutableIndex::scan_dirs(&[dir.path().to_path_buf()], None);
        assert!(unix_execs.contains(&"souris-run".to_owned()));
        assert!(!unix_execs.contains(&"notes.txt".to_owned()));
    }
}
