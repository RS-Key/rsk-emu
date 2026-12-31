// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rsk_sdk::Confirm;

use super::{EmuPresence, PresenceMode, Verdict};
use crate::signals::{SCOPE_FIDO, Signals};

#[test]
fn instant_presence_confirms_without_pending_signal() {
    let signals = Arc::new(Signals::default());
    signals.set_wait_scope(SCOPE_FIDO);
    let mut presence = EmuPresence::new(PresenceMode::Instant, None, signals.clone());

    assert_eq!(presence.ask(Confirm::titled("Test?")), Verdict::Confirmed);
    assert!(!signals.up_pending_for(SCOPE_FIDO));
    assert!(!rsk_sdk::UserPresence::shows_confirm(&presence));
}

#[test]
fn terminal_presence_accepts_and_declines_lines() {
    for (line, want) in [("", Verdict::Confirmed), ("d", Verdict::Declined)] {
        let (tx, rx) = mpsc::channel();
        tx.send(line.to_owned()).unwrap();
        let mut presence = EmuPresence::new(
            PresenceMode::Terminal,
            Some(rx),
            Arc::new(Signals::default()),
        );

        assert_eq!(presence.ask(Confirm::titled("Test?")), want);
        assert!(rsk_sdk::UserPresence::shows_confirm(&presence));
    }
}

#[test]
fn owner_auto_consumes_the_owner_reply_without_claiming_a_display() {
    let (tx, rx) = mpsc::channel();
    tx.send("touch 1".to_owned()).unwrap();
    let mut presence = EmuPresence::new(
        PresenceMode::OwnerAuto,
        Some(rx),
        Arc::new(Signals::default()),
    );
    assert!(!rsk_sdk::UserPresence::shows_confirm(&presence));
    assert_eq!(presence.ask(Confirm::titled("Test?")), Verdict::Confirmed);
}

#[test]
fn delayed_presence_marks_pending_and_auto_confirms() {
    let signals = Arc::new(Signals::default());
    signals.set_wait_scope(SCOPE_FIDO);
    signals.begin(0x0102_0304);
    signals.request_cancel(0x0506_0708); // A different channel cannot cancel this prompt.
    let delay = Duration::from_millis(25);
    let mut presence = EmuPresence::new(PresenceMode::Delayed(delay), None, signals.clone());

    let started = Instant::now();
    assert_eq!(presence.ask(Confirm::titled("Test?")), Verdict::Confirmed);
    assert!(started.elapsed() >= delay);
    assert!(!signals.up_pending_for(SCOPE_FIDO));
    // A timer answered the prompt, so no one confirmed anything: this stays the
    // auto-confirming kind of authenticator, which CTAP 2.1 §6.6 does NOT exempt
    // from the reset window. Claiming otherwise let a reset through 13 s after
    // power-on — see `EmuPresence::shows_confirm`.
    assert!(!rsk_sdk::UserPresence::shows_confirm(&presence));
}

#[test]
fn delayed_presence_honours_scoped_cancel_before_confirmation() {
    let signals = Arc::new(Signals::default());
    signals.set_wait_scope(SCOPE_FIDO);
    signals.begin(0x0102_0304);
    let mut presence = EmuPresence::new(
        PresenceMode::Delayed(Duration::from_millis(500)),
        None,
        signals.clone(),
    );
    let prompt = std::thread::spawn(move || presence.ask(Confirm::titled("Test?")));

    while !signals.up_pending_for(SCOPE_FIDO) {
        assert!(!prompt.is_finished(), "prompt ended before cancellation");
        std::thread::sleep(Duration::from_millis(1));
    }

    signals.request_cancel(0x0102_0304);
    // Judge the prompt's decision even if the scheduler delays its delivery.
    assert_eq!(prompt.join().unwrap(), Verdict::Cancelled);
    assert!(!signals.up_pending_for(SCOPE_FIDO));
}
