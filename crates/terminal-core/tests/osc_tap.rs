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
