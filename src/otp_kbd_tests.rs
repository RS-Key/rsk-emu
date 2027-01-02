// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn version_tracks_warm_reboots_even_before_the_next_otp_command() {
    let otp = OtpKbd::new();
    let signals = Arc::new(Signals::default());
    let mut handler = otp.handler(signals.clone());
    let mut report = [0; REPORT_SIZE];
    let mut read = || {
        assert_eq!(
            handler.get_report(ReportId::Feature(0), &mut report),
            Some(REPORT_SIZE)
        );
        report
    };
    signals.set_firmware_version([4, 3, 2]);
    assert_eq!(read(), [0, 4, 3, 2, 0, 0, 0, 0]);
    otp.0
        .lock()
        .unwrap()
        .hid
        .set_status(status_frame([4, 3, 2, 7, 3, 0, 0]));
    signals.set_firmware_version([0, 0, 0]);
    assert_eq!(read(), [0, 0, 0, 0, 7, 3, 0, 0]);
}

#[test]
fn keyboard_stops_at_ticket_length() {
    let mut queue = Some(Pending {
        bytes: rsk_secret::Secret::new([b'a'; rsk_otp::ticket::MAX_TICKET]),
        length: 1,
        encode: true,
        position: 0,
    });
    assert_eq!(next_key(&mut queue), rsk_usb::kbd::keystroke(b'a', true));
    assert!(queue.is_none());
    assert_eq!(next_key(&mut queue), None);
}
