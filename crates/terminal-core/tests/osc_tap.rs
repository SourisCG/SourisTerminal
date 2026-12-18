use souris_terminal_core::protocol::{OscMarker, OscTap, PrivateOscEvent};

#[test]
fn parses_osc_133_markers_with_bel_and_st_terminators() {
    let mut tap = OscTap::new();
    let stream = concat!(
        "\x1b]133;A\x07user@host$ ",
        "\x1b]133;B\x1b\\",
        "echo hi\r\n",
        "\x1b]133;C;cmdline=echo hi\x07",
        "hi\r\n",
        "\x1b]133;D;0\x1b\\"
    );
    let markers: Vec<OscMarker> = tap
        .feed(stream.as_bytes())
        .into_iter()
        .map(|(_, m)| m)
        .collect();

    assert_eq!(
        markers,
        vec![
            OscMarker::PromptStart,
            OscMarker::PromptEnd,
            OscMarker::CommandStart {
                cmdline: Some("echo hi".to_owned()),
            },
            OscMarker::CommandFinished { exit_code: Some(0) },
        ]
    );
}

#[test]
fn parses_osc_7_and_private_osc_7337_across_split_chunks() {
    let mut tap = OscTap::new();
    let part1 = b"\x1b]7;file://localhost/home/souris/my%20";
    let part2 = b"project\x07\x1b]7337;shell=bash\x1b\\\x1b]7337;ps2=1\x07";

    let mut markers = Vec::new();
    markers.extend(tap.feed(part1).into_iter().map(|(_, m)| m));
    markers.extend(tap.feed(part2).into_iter().map(|(_, m)| m));

    assert_eq!(
        markers,
        vec![
            OscMarker::CurrentDirectory("/home/souris/my project".to_owned()),
            OscMarker::Private(PrivateOscEvent::ShellFlavor("bash".to_owned())),
            OscMarker::Private(PrivateOscEvent::Continuation(true)),
        ]
    );
}

#[test]
fn feed_stream_strips_markers_split_across_chunks_and_preserves_other_osc() {
    use souris_terminal_core::protocol::TapOutput;

    let mut tap = OscTap::new();
    let mut all_clean = Vec::new();
    let mut all_markers = Vec::new();
    // Marker split mid-payload, plus a title OSC that must pass through untouched.
    for chunk in [
        b"hello \x1b]13".as_slice(),
        b"3;A\x07world \x1b]0;my title\x07",
        b" \x1b]133;B\x1b\\ done",
    ] {
        let TapOutput { clean, markers } = tap.feed_stream(chunk);
        let base = all_clean.len();
        all_clean.extend_from_slice(&clean);
        all_markers.extend(markers.into_iter().map(|(off, m)| (base + off, m)));
    }

    let clean_text = String::from_utf8(all_clean).unwrap();
    assert!(!clean_text.contains("133;A"));
    assert!(!clean_text.contains("133;B"));
    assert!(clean_text.contains("hello world "));
    assert!(clean_text.contains("\x1b]0;my title\x07"));
    assert!(clean_text.ends_with(" done"));

    let markers: Vec<OscMarker> = all_markers.into_iter().map(|(_, m)| m).collect();
    assert_eq!(markers, vec![OscMarker::PromptStart, OscMarker::PromptEnd]);
}

#[test]
fn parses_wsl_private_metadata_markers_and_sanitizes() {
    let mut tap = OscTap::new();
    let stream = concat!(
        "\x1b]7337;wsl_distro=Ubuntu-22.04\x07",
        "\x1b]7337;wsl_home=/home/ana\x07",
        "\x1b]7337;wsl_path=/usr/bin:/home/ana/.local/bin\x07",
        "\x1b]7337;wsl_distro=../bad\x07",
        "\x1b]7337;wsl_home=relative\x07",
    );
    let markers: Vec<OscMarker> = tap
        .feed(stream.as_bytes())
        .into_iter()
        .map(|(_, m)| m)
        .collect();
    assert_eq!(
        markers,
        vec![
            OscMarker::Private(PrivateOscEvent::WslDistro("Ubuntu-22.04".to_owned())),
            OscMarker::Private(PrivateOscEvent::WslHome("/home/ana".to_owned())),
            OscMarker::Private(PrivateOscEvent::WslPath(vec![
                "/usr/bin".to_owned(),
                "/home/ana/.local/bin".to_owned(),
            ])),
        ]
    );
}
