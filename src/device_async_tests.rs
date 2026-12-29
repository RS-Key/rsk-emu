// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use rsk_fido::consts::FIDO_AID;

fn control(op: u8, data: &[u8]) -> Job {
    let mut apdu = vec![0xa0, 0x7b, 1, op, u8::try_from(data.len()).unwrap()];
    apdu.extend(data);
    apdu.push(0);
    Job::Apdu(apdu)
}

fn begin(jobs: &Jobs) -> Vec<u8> {
    assert_eq!(sw(&ask(jobs, select(FIDO_AID))), SW_OK);
    let command = u2f_register();
    let (prefix, rest) = command.split_at(32);
    let length = u16::try_from(command.len()).unwrap().to_be_bytes();
    let mut id = ask(jobs, control(1, &[&length[..], prefix].concat()));
    assert_eq!(sw(&id), SW_OK);
    assert_eq!(id.len(), 18);
    id.truncate(16);
    let execute = [&id[..], rest].concat();
    assert_eq!(ask(jobs, control(2, &execute)), [1, 0, 0x90, 0]);
    // A replay carrying the rest of the command exceeds the poll buffer.
    assert_eq!(ask(jobs, control(2, &execute)), SW_CONDITIONS_NOT_SATISFIED);
    assert_eq!(ask(jobs, control(2, &id)), [0x6a, 0x88]);

    id.extend([0, 0]);
    let deadline = Instant::now() + cancel_bound();
    loop {
        match ask(jobs, control(3, &id)).as_slice() {
            [2, 1, 0x90, 0] => return id,
            [1, 0, 0x90, 0] => assert!(Instant::now() < deadline, "no prompt"),
            _ => panic!("missing CCID wait"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn only_the_current_ccid_owner_can_cancel_a_registration() {
    let (path, jobs, signals, device) =
        bench_with("async-owner", PresenceMode::Delayed(touch_hold()));
    let id = begin(&jobs);
    assert!(signals.up_pending_for(signals::SCOPE_CCID));
    assert!(!signals.up_pending_for(signals::SCOPE_FIDO));
    signals.request_cancel(CID);
    let mut stale = id.clone();
    stale[0] ^= 1;
    assert_eq!(ask(&jobs, control(4, &stale)), [0x6a, 0x88]);
    assert_eq!(ask(&jobs, control(3, &id)), [2, 1, 0x90, 0]);
    assert_eq!(ask(&jobs, control(4, &id)), [1, 2, 0x90, 0]);
    let deadline = Instant::now() + cancel_bound();
    loop {
        let reply = ask(&jobs, control(3, &id));
        if reply != [1, 2, 0x90, 0] {
            assert_eq!(reply, [0x13, 0, 0, 2, 0x69, 0x85, 0x90, 0]);
            break;
        }
        assert!(Instant::now() < deadline, "the worker ignored cancellation");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(ask(&jobs, control(3, &id)), [0x6a, 0x88]);
    shut_down(path, jobs, device);
}

#[test]
fn the_pinpad_cannot_take_a_reserved_or_running_slot() {
    let (path, jobs, _, device) = bench_with("async-pinpad", PresenceMode::Delayed(touch_hold()));
    let response = queue(&jobs, Job::Secure(vec![]));
    assert_eq!(
        response.recv_timeout(cancel_bound()).unwrap(),
        Some(vec![0x40, 0])
    );
    let id = begin(&jobs);
    let response = queue(&jobs, Job::Secure(vec![]));
    assert_eq!(
        response.recv_timeout(cancel_bound()).unwrap(),
        Some(vec![0x40, 0xe0])
    );
    assert_eq!(ask(&jobs, control(3, &id)), [2, 1, 0x90, 0]);
    ask(&jobs, Job::ResetCard);
    assert_eq!(sw(&ask(&jobs, select(FIDO_AID))), SW_OK);
    let reserved = ask(&jobs, control(1, &[0, 4, 0, 3, 0, 0]));
    assert_eq!(sw(&reserved), SW_OK);
    assert_eq!(ask(&jobs, Job::Secure(vec![])), [0x40, 0xe0]);
    shut_down(path, jobs, device);
}

#[test]
fn a_reset_revokes_the_wait_and_discards_the_response() {
    let (path, jobs, _, device) = bench_with("async-reset", PresenceMode::Delayed(touch_hold()));
    for reset in [Job::ResetCard, Job::BusReset, Job::Replug(Unplug::Host)] {
        let id = begin(&jobs);
        let reset = queue(&jobs, reset);
        assert!(reset.recv_timeout(cancel_bound()).unwrap().is_some());
        assert_eq!(ask(&jobs, control(3, &id)), [0x6a, 0x88]);
    }
    shut_down(path, jobs, device);
}
