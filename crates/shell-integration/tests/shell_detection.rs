use std::path::Path;

use souris_shell_integration::ShellKind;
use souris_shell_integration::shell::wsl_unc_to_linux_path;
use souris_terminal_core::input::paste::ShellPasteStrategy;

#[test]
fn detects_supported_shells_across_linux_and_windows_paths() {
    assert_eq!(ShellKind::from_executable("/bin/bash"), ShellKind::Bash);
    assert_eq!(ShellKind::from_executable("/usr/bin/zsh"), ShellKind::Zsh);
    assert_eq!(
        ShellKind::from_executable(r"C:\Program Files\PowerShell\7\pwsh.exe"),
        ShellKind::Pwsh
    );
    assert_eq!(
        ShellKind::from_executable(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
        ShellKind::WindowsPowerShell
    );
    assert_eq!(
        ShellKind::from_executable(r"C:\Windows\System32\cmd.exe"),
        ShellKind::Cmd
    );
    assert_eq!(ShellKind::from_executable("wsl.exe"), ShellKind::Wsl);
    assert_eq!(
        ShellKind::from_executable("/usr/bin/fish"),
        ShellKind::Unknown
    );

    assert_eq!(
        ShellKind::Bash.paste_strategy(),
        ShellPasteStrategy::BracketedPaste
    );
    assert_eq!(
        ShellKind::WindowsPowerShell.paste_strategy(),
        ShellPasteStrategy::PowerShell5Fallback
    );
    assert_eq!(
        ShellKind::Cmd.paste_strategy(),
        ShellPasteStrategy::CmdFallback
    );
}

#[test]
fn parses_wsl_unc_paths_into_distro_and_linux_path() {
    let parsed = wsl_unc_to_linux_path(Path::new(r"\\wsl.localhost\Ubuntu\home\souris\repo"));
    assert_eq!(
        parsed,
        Some(("Ubuntu".to_owned(), "/home/souris/repo".to_owned()))
    );

    let legacy = wsl_unc_to_linux_path(Path::new(r"\\wsl$\Debian\etc"));
    assert_eq!(legacy, Some(("Debian".to_owned(), "/etc".to_owned())));
    assert_eq!(wsl_unc_to_linux_path(Path::new("/home/souris")), None);
}
