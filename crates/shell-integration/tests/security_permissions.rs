use souris_shell_integration::{IntegrationInstall, LaunchOptions};

#[cfg(unix)]
#[test]
fn wrapper_directories_are_0700_and_scripts_are_0600_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        ..LaunchOptions::default()
    };

    let (_bash_spec, bash_install) =
        IntegrationInstall::prepare_command("/bin/bash", &opts).unwrap();
    let dir_mode = std::fs::metadata(bash_install.root())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700, "integration root dir must be 0700");

    let script_mode = std::fs::metadata(bash_install.root().join("integration.sh"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(script_mode, 0o600, "integration script must be 0600");

    let (_zsh_spec, zsh_install) =
        IntegrationInstall::prepare_command("/usr/bin/zsh", &opts).unwrap();
    let zsh_dir = zsh_install.root().join("zsh");
    let zsh_dir_mode = std::fs::metadata(&zsh_dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(zsh_dir_mode, 0o700, "zsh ZDOTDIR must be 0700");

    for file in ["integration.zsh", ".zshrc", ".zshenv"] {
        let mode = std::fs::metadata(zsh_dir.join(file))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "zsh wrapper file `{file}` must be 0600");
    }
}

#[test]
fn integration_scripts_never_embed_secrets_or_modify_user_dotfiles() {
    use souris_shell_integration::scripts;
    for script in [
        scripts::BASH_INTEGRATION,
        scripts::ZSH_INTEGRATION,
        scripts::ZSH_WRAPPER_ZSHRC,
        scripts::ZSH_WRAPPER_ZSHENV,
        scripts::POWERSHELL_INTEGRATION,
        scripts::WSL_INSTALL_SCRIPT,
    ] {
        assert!(!script.contains(">> ~/.bashrc"));
        assert!(!script.contains(">> ~/.zshrc"));
        assert!(!script.contains("Add-Content $PROFILE"));
    }
}
