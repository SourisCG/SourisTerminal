use souris_shell_integration::{IntegrationInstall, LaunchOptions, ShellKind};

#[test]
fn prepares_powershell_cmd_and_wsl_launch_specs() {
    let tmp = tempfile::tempdir().unwrap();
    let opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        wsl_distro: Some("Ubuntu".to_owned()),
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };

    let (pwsh_spec, pwsh_install) = IntegrationInstall::prepare_command("pwsh.exe", &opts).unwrap();
    assert_eq!(pwsh_install.shell(), ShellKind::Pwsh);
    assert!(pwsh_spec.args.contains(&"-NoExit".to_owned()));
    assert!(pwsh_spec.args.contains(&"-NoProfile".to_owned()));
    assert!(pwsh_spec.args.contains(&"-Command".to_owned()));
    assert!(!pwsh_spec.args.contains(&"-File".to_owned()));
    let command_arg = pwsh_spec.args.last().expect("dot-source command");
    assert!(command_arg.starts_with(". '"), "got {command_arg:?}");
    assert!(
        command_arg.ends_with("integration.ps1'"),
        "got {command_arg:?}"
    );
    assert!(pwsh_install.root().join("integration.ps1").is_file());

    let (ps5_spec, ps5_install) =
        IntegrationInstall::prepare_command("powershell.exe", &opts).unwrap();
    assert_eq!(ps5_install.shell(), ShellKind::WindowsPowerShell);
    assert!(ps5_spec.args.contains(&"-NoProfile".to_owned()));
    assert!(ps5_spec.args.contains(&"-Command".to_owned()));
    assert!(!ps5_spec.args.contains(&"-File".to_owned()));

    let (cmd_spec, cmd_install) = IntegrationInstall::prepare_command("cmd.exe", &opts).unwrap();
    assert_eq!(cmd_install.shell(), ShellKind::Cmd);
    let prompt = cmd_spec.env.get("PROMPT").expect("cmd PROMPT must be set");
    assert!(prompt.contains("$E]133;A$E\\"));
    assert!(prompt.contains("$E]133;B$E\\"));

    let (wsl_spec, wsl_install) = IntegrationInstall::prepare_command("wsl.exe", &opts).unwrap();
    assert_eq!(wsl_install.shell(), ShellKind::Wsl);
    assert!(wsl_spec.args.contains(&"-d".to_owned()));
    assert!(wsl_spec.args.contains(&"Ubuntu".to_owned()));
    assert!(wsl_spec.args.contains(&"sh".to_owned()));
    assert!(wsl_spec.args.contains(&"-c".to_owned()));
    assert_eq!(
        wsl_spec.env.get("SOURIS_WSL_DISTRO").map(String::as_str),
        Some("Ubuntu")
    );
    let bootstrap = wsl_spec.args.last().expect("WSL bootstrap command");
    assert!(bootstrap.contains("SOURIS_WSL_DISTRO"));
    assert!(wsl_install.root().join("install.sh").is_file());
}

#[test]
fn wsl_bootstrap_cds_to_requested_linux_or_home_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_opts = LaunchOptions {
        base_dir: Some(tmp.path().to_path_buf()),
        skip_user_rc: true,
        wsl_distro: Some("Ubuntu".to_owned()),
        wsl_cwd: Some("/home/ana/My Repo".to_owned()),
        cols: 100,
        rows: 30,
        ..LaunchOptions::default()
    };
    let (spec, _guard) = IntegrationInstall::prepare_command("wsl.exe", &repo_opts).unwrap();
    let bootstrap = spec.args.last().expect("bootstrap");
    assert!(
        bootstrap.contains("cd -- '/home/ana/My Repo' 2>/dev/null || true;"),
        "got {bootstrap}"
    );

    let home_opts = LaunchOptions {
        wsl_cwd: Some("~".to_owned()),
        ..repo_opts
    };
    let (spec, _guard) = IntegrationInstall::prepare_command("wsl.exe", &home_opts).unwrap();
    let bootstrap = spec.args.last().expect("bootstrap");
    assert!(
        bootstrap.contains("cd -- \"$HOME\" 2>/dev/null || true;"),
        "got {bootstrap}"
    );
}
