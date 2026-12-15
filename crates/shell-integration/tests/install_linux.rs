use souris_shell_integration::{IntegrationInstall, LaunchOptions, ShellKind};

#[test]
fn prepares_non_invasive_bash_and_zsh_wrappers_and_cleans_up_on_drop() {
    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };

    // Bash uses --rcfile pointing inside session temp dir.
    let bash_root;
    {
        let (spec, install) = IntegrationInstall::prepare_command("/bin/bash", &opts).unwrap();
        assert_eq!(install.shell(), ShellKind::Bash);
        assert_eq!(spec.args[0], "--rcfile");
        assert!(install.root().join("integration.sh").is_file());
        bash_root = install.root().to_path_buf();
    }
    assert!(
        !bash_root.exists(),
        "bash integration directory must be cleaned up on drop"
    );

    // Zsh uses temporary ZDOTDIR containing .zshrc, .zshenv, and integration.zsh.
    let zsh_root;
    {
        let (spec, install) = IntegrationInstall::prepare_command("/usr/bin/zsh", &opts).unwrap();
        assert_eq!(install.shell(), ShellKind::Zsh);
        let zdotdir = spec.env.get("ZDOTDIR").expect("ZDOTDIR must be set");
        assert!(std::path::Path::new(zdotdir).join(".zshrc").is_file());
        assert!(std::path::Path::new(zdotdir).join(".zshenv").is_file());
        assert!(
            std::path::Path::new(zdotdir)
                .join("integration.zsh")
                .is_file()
        );
        zsh_root = install.root().to_path_buf();
    }
    assert!(
        !zsh_root.exists(),
        "zsh integration directory must be cleaned up on drop"
    );
}
