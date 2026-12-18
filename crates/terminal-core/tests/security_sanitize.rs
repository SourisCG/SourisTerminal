use souris_terminal_core::policy::sanitize::{
    HyperlinkDecision, MAX_TITLE_CHARS, check_osc8_url, sanitize_cmdline, sanitize_cwd,
    sanitize_title,
};

#[test]
fn strips_control_and_bidi_override_characters_and_truncates() {
    let hostile = format!("safe\u{202E}evil\x1b[31m\x07{}", "x".repeat(500));
    let clean = sanitize_title(&hostile);
    assert!(!clean.contains('\u{202E}'));
    assert!(!clean.contains('\x1b'));
    assert!(!clean.contains('\x07'));
    assert_eq!(clean.chars().count(), MAX_TITLE_CHARS);

    let cmd = sanitize_cmdline("echo \u{2066}hi\u{2069}\x00");
    assert_eq!(cmd, "echo hi");
}

#[test]
fn osc7_cwd_percent_decodes_safely_and_rejects_empty() {
    assert_eq!(
        sanitize_cwd("file://myhost/home/user/dir%20name/%E2%9C%93"),
        Some("/home/user/dir name/✓".to_owned())
    );
    assert_eq!(
        sanitize_cwd("file://host/tmp/\x1b[31m\u{202E}bad"),
        Some("/tmp/[31mbad".to_owned())
    );
    // Windows PowerShell OSC 7 forms must not keep a leading slash before the drive.
    assert_eq!(
        sanitize_cwd("file://localhost/C:/Users/Ana%20G%C3%B3mez"),
        Some("C:/Users/Ana Gómez".to_owned())
    );
    assert_eq!(
        sanitize_cwd("file:///C:/Windows/System32"),
        Some("C:/Windows/System32".to_owned())
    );
    assert_eq!(
        sanitize_cwd(r"C:\Users\Ana"),
        Some(r"C:\Users\Ana".to_owned())
    );
    assert_eq!(sanitize_cwd("   "), None);
}

#[test]
fn osc8_hyperlink_enforces_strict_scheme_allowlist() {
    assert_eq!(
        check_osc8_url("https://example.com/docs"),
        HyperlinkDecision::AllowOnClick
    );
    assert_eq!(
        check_osc8_url("http://localhost:8080"),
        HyperlinkDecision::AllowOnClick
    );
    assert_eq!(
        check_osc8_url("file:///home/souris/README.md"),
        HyperlinkDecision::RequireConfirmation
    );

    for dangerous in [
        "javascript:alert(1)",
        "cmd://calc.exe",
        "ssh://attacker@host",
        "data:text/html,<script>",
        "https://evil.com/\x1b[31m",
        "https://evil.com/\u{202E}exe",
        "",
    ] {
        assert_eq!(
            check_osc8_url(dangerous),
            HyperlinkDecision::Deny,
            "URL `{dangerous}` must be denied"
        );
    }
}
