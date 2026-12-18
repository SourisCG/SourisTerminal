use std::path::{Path, PathBuf};

use souris_terminal_core::wsl::{
    host_git_cwd, host_path_for_cwd, sanitize_wsl_distro, sanitize_wsl_linux_path,
    sanitize_wsl_path_list, wsl_linux_from_unc, wsl_unc_from_linux,
};

#[test]
fn sanitizes_wsl_metadata_and_rejects_unsafe_values() {
    assert_eq!(
        sanitize_wsl_distro(" Ubuntu-22.04 "),
        Some("Ubuntu-22.04".to_owned())
    );
    assert_eq!(sanitize_wsl_distro(".."), None);
    assert_eq!(sanitize_wsl_distro("bad/name"), None);
    assert_eq!(sanitize_wsl_distro("bad\\name"), None);
    assert_eq!(sanitize_wsl_distro("bad:name"), None);
    assert_eq!(sanitize_wsl_distro("  "), None);

    assert_eq!(
        sanitize_wsl_linux_path("/home/ana/repo"),
        Some("/home/ana/repo".to_owned())
    );
    assert_eq!(sanitize_wsl_linux_path("relative/path"), None);
    assert_eq!(
        sanitize_wsl_path_list("/usr/bin:/home/ana/.local/bin:relative:/bin"),
        vec![
            "/usr/bin".to_owned(),
            "/home/ana/.local/bin".to_owned(),
            "/bin".to_owned()
        ]
    );
}

#[test]
fn maps_between_linux_paths_and_wsl_unc_host_paths() {
    let unc = wsl_unc_from_linux("Ubuntu-22.04", "/home/ana/My Repo");
    assert_eq!(
        unc,
        PathBuf::from(r"\\wsl.localhost\Ubuntu-22.04\home\ana\My Repo")
    );
    assert_eq!(
        wsl_linux_from_unc(&unc),
        Some(("Ubuntu-22.04".to_owned(), "/home/ana/My Repo".to_owned()))
    );
    assert_eq!(
        wsl_linux_from_unc(Path::new(r"\\wsl$\Debian\etc")),
        Some(("Debian".to_owned(), "/etc".to_owned()))
    );
    assert_eq!(
        wsl_linux_from_unc(&wsl_unc_from_linux("Ubuntu", "/")),
        Some(("Ubuntu".to_owned(), "/".to_owned()))
    );
    assert_eq!(wsl_linux_from_unc(Path::new("/home/ana")), None);
}

#[test]
fn selects_host_paths_only_for_absolute_linux_cwds_with_distro() {
    assert_eq!(
        host_path_for_cwd("/home/ana/repo", Some("Ubuntu")),
        PathBuf::from(r"\\wsl.localhost\Ubuntu\home\ana\repo")
    );
    assert_eq!(
        host_path_for_cwd("/home/ana", None),
        PathBuf::from("/home/ana")
    );
    assert_eq!(
        host_path_for_cwd(r"C:\Users\Ana", Some("Ubuntu")),
        PathBuf::from(r"C:\Users\Ana")
    );
    assert_eq!(
        host_git_cwd("/home/ana/repo", Some("Ubuntu")),
        r"\\wsl.localhost\Ubuntu\home\ana\repo"
    );
}
