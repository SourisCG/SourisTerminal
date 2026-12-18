use souris_completion::{ShellContext, ShellFlavor, ShellPlatform, quote_argument};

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
fn quotes_completion_insertions_per_shell_family() {
    assert_eq!(quote_argument("src/main.rs", bash_linux()), "src/main.rs");
    assert_eq!(
        quote_argument("My Folder/file.txt", bash_linux()),
        "'My Folder/file.txt'"
    );
    assert_eq!(quote_argument("it's", bash_linux()), r"'it'\''s'");
    assert_eq!(quote_argument("~/My Folder", bash_linux()), "~/'My Folder'");

    assert_eq!(
        quote_argument(r"C:\Users\Ana\tool.exe", pwsh_windows()),
        r"C:\Users\Ana\tool.exe"
    );
    assert_eq!(
        quote_argument(r"C:\Program Files\tool.exe", pwsh_windows()),
        r"'C:\Program Files\tool.exe'"
    );
    assert_eq!(quote_argument("o'neil", pwsh_windows()), "'o''neil'");

    assert_eq!(
        quote_argument(r"C:\Users\Ana\tool.exe", cmd_windows()),
        r"C:\Users\Ana\tool.exe"
    );
    assert_eq!(
        quote_argument(r"C:\Program Files\tool.exe", cmd_windows()),
        "\"C:\\Program Files\\tool.exe\""
    );
    assert_eq!(quote_argument("a&b", cmd_windows()), "\"a&b\"");
}
