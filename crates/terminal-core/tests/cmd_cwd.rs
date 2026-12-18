use std::fs;

use souris_terminal_core::cmd_path::resolve_cmd_cd_target;

#[test]
fn resolves_simple_cmd_cd_and_chdir_commands() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().into_owned();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::create_dir(dir.path().join("My Folder")).unwrap();

    assert_eq!(
        resolve_cmd_cd_target(&cwd, "cd sub"),
        Some(dir.path().join("sub"))
    );
    assert_eq!(
        resolve_cmd_cd_target(&cwd, "CHDIR \"My Folder\""),
        Some(dir.path().join("My Folder"))
    );
    assert_eq!(
        resolve_cmd_cd_target(&cwd, "cd /d \"sub\""),
        Some(dir.path().join("sub"))
    );
    let sub_cwd = dir.path().join("sub");
    let sub_cwd_str = sub_cwd.to_string_lossy().into_owned();
    assert_eq!(
        resolve_cmd_cd_target(&sub_cwd_str, "cd .."),
        Some(dir.path().to_path_buf())
    );
    let nested = sub_cwd.join("nested");
    fs::create_dir(&nested).unwrap();
    let nested_str = nested.to_string_lossy().into_owned();
    assert_eq!(
        resolve_cmd_cd_target(&nested_str, "cd ../.."),
        Some(dir.path().to_path_buf())
    );
}

#[test]
fn rejects_compound_switches_variables_and_non_cd_commands() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().into_owned();
    for command in [
        "",
        "cd",
        "chdir",
        "dir",
        "echo cd sub",
        "cd sub && dir",
        "cd sub & echo hi",
        "cd sub | more",
        "cd sub > out.txt",
        "cd /?",
        "cd %USERPROFILE%",
        "cd !USERPROFILE!",
        "cd bad^name",
        "cd \"unterminated",
        "cd \"bad\"name\"",
        "cd sub\nnext",
    ] {
        assert_eq!(
            resolve_cmd_cd_target(&cwd, command),
            None,
            "must not track `{command}`"
        );
    }
}
