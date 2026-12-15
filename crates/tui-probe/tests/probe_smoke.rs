use std::process::Command;

#[test]
fn tui_probe_self_test_exits_cleanly() {
    let bin = env!("CARGO_BIN_EXE_souris-tui-probe");
    let output = Command::new(bin)
        .arg("--self-test")
        .output()
        .expect("tui-probe binary should execute");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "TUI_PROBE_OK"
    );
}
