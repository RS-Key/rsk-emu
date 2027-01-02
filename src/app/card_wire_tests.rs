// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;
#[test]
fn card_identity_and_time_extension_are_checked_before_returning_bytes() {
    let mut card = Card::default();
    let select = [0, 0xa4, 4, 0];
    assert_eq!(card.start(&select).unwrap()[0], CCID_POWER_ON);
    let frame = |seq, status| {
        [
            CCID_DATA_BLOCK_RET,
            2,
            0,
            0,
            0,
            0,
            seq,
            status,
            0,
            0,
            0x90,
            0,
        ]
    };
    assert!(card.receive(&frame(0, 0)).is_err());
    let Step::Send(sent) = card.receive(&frame(1, 0)).unwrap() else {
        panic!()
    };
    assert_eq!(&sent[HEADER..], &select);
    assert_eq!(card.receive(&frame(2, STATUS_TIMEEXT)), Ok(Step::Wait));
    assert!(card.receive(&frame(2, 0)[..11]).is_err());
    assert_eq!(card.receive(&frame(2, 0)), Ok(Step::Done(vec![0x90, 0])));
    assert_eq!(card.start(&select).unwrap()[0], CCID_XFR_BLOCK);
    assert!(card.receive(&frame(3, 0x40)).is_err());
    assert!(card.start(&[0; 3]).is_err());
    assert!(card.start(&vec![0; MAX_CCID_MSG]).is_err());
}
