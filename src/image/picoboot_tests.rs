// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn command(length: u32) -> Urb {
    let mut out = vec![0; 32];
    out[..4].copy_from_slice(&0x431fd10bu32.to_le_bytes());
    out[8..10].copy_from_slice(&[0x84, 8]);
    out[12..16].copy_from_slice(&length.to_le_bytes());
    out[20..24].copy_from_slice(&length.to_le_bytes());
    Urb {
        seqnum: 1,
        ep: 3,
        dir_in: false,
        setup: [0; 8],
        out,
        want: 32,
    }
}

fn input(want: usize) -> Urb {
    Urb {
        seqnum: 2,
        ep: 4,
        dir_in: true,
        setup: [0; 8],
        out: vec![],
        want,
    }
}

#[test]
fn only_the_last_full_packet_of_a_rounded_read_needs_a_bound() {
    for (length, request, expected) in [
        (0, 512, 512),
        (63, 512, 512),
        (64, 512, 64),
        (256, 256, 256),
        (256, 1024, 1024),
        (256, 511, 511),
        (512, 512, 512),
        (768, 1024, 768),
        (u32::MAX, 512, 512),
    ] {
        let mut read = Read::default();
        assert_eq!(read.submit(&command(length)), 32);
        assert_eq!(read.submit(&input(request)), expected);
    }
    let mut read = Read::default();
    read.submit(&command(768));
    assert_eq!(read.submit(&input(512)), 512);
    assert_eq!(read.submit(&input(512)), 256);
    assert_eq!(read.submit(&input(512)), 512);
}

#[test]
fn msc_does_not_consume_a_get_info_reply() {
    let mut read = Read::default();
    let mut info = command(128);
    info.out[8..10].copy_from_slice(&[0x8b, 16]);
    info.out[20..24].fill(0);
    read.submit(&info);
    read.abort(1);
    assert_eq!(
        read.submit(&Urb {
            ep: 2,
            ..input(512)
        }),
        512
    );
    assert_eq!(read.submit(&input(512)), 128);
}

#[test]
fn abort_reset_or_a_new_command_ends_the_previous_read() {
    let mut read = Read::default();
    for ep in [3, 4] {
        read.submit(&command(256));
        read.abort(ep);
        assert_eq!(read.submit(&input(512)), 512);
    }
    read.submit(&command(256));
    read.submit(&Urb {
        ep: 0,
        setup: [0x41, 0x41, 0, 0, 1, 0, 0, 0],
        ..input(0)
    });
    assert_eq!(read.submit(&input(512)), 512);
    for (offset, value) in [(0, 0), (8, 5), (9, 0), (20, 1)] {
        let mut next = command(128);
        next.out[offset] = value;
        read.submit(&command(256));
        read.submit(&next);
        assert_eq!(read.submit(&input(512)), 512);
    }
    let cmd = command(256);
    for n in 0..cmd.out.len() {
        assert_eq!(read_len(&cmd.out[..n]), None);
    }
    let mut long = cmd.out;
    long.push(0);
    assert_eq!(read_len(&long), None);
}
