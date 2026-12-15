use souris_terminal_core::policy::limits::{ImageLimits, LimitViolation, MAX_OSC_PAYLOAD_BYTES};
use souris_terminal_core::protocol::OscTap;

#[test]
fn image_limits_reject_decompression_bombs_before_allocation() {
    let limits = ImageLimits {
        max_payload_bytes: 1024,
        max_width: 2048,
        max_height: 2048,
        max_pixels: 1_000_000,
    };

    assert_eq!(limits.validate_payload_size(1024), Ok(()));
    assert_eq!(
        limits.validate_payload_size(1025),
        Err(LimitViolation::PayloadTooLarge {
            actual: 1025,
            max: 1024
        })
    );

    assert_eq!(limits.validate_dimensions(1000, 1000), Ok(()));
    assert_eq!(
        limits.validate_dimensions(0, 100),
        Err(LimitViolation::DimensionsExceeded {
            width: 0,
            height: 100
        })
    );
    assert_eq!(
        limits.validate_dimensions(4096, 100),
        Err(LimitViolation::DimensionsExceeded {
            width: 4096,
            height: 100
        })
    );
    assert_eq!(
        limits.validate_dimensions(2000, 2000),
        Err(LimitViolation::TooManyPixels {
            actual: 4_000_000,
            max: 1_000_000
        })
    );
}

#[test]
fn osc_tap_drops_oversized_payloads_and_recovers_cleanly() {
    let mut tap = OscTap::new();
    let mut stream = Vec::new();
    stream.extend_from_slice(b"\x1b]133;C;");
    stream.resize(stream.len() + MAX_OSC_PAYLOAD_BYTES + 128, b'A');
    stream.push(0x07);
    stream.extend_from_slice(b"\x1b]133;D;0\x07");

    let markers = tap.feed(&stream);
    assert_eq!(markers.len(), 1);
    assert_eq!(
        markers[0].1,
        souris_terminal_core::protocol::OscMarker::CommandFinished { exit_code: Some(0) }
    );
}
