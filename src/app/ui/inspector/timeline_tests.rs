// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn live() -> Inspector {
    Inspector::live(&json!({"session":"a"}))
}
fn row(seq: u64, time: u64) -> Value {
    json!({"session":"a","seq":seq,"ms":time,"event":"connected"})
}

#[test]
fn timeline_shows_only_the_history_counts_that_apply() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut view = live();
    view.append(&[row(34, 10)]).unwrap();
    view.filter();
    for (lost, missing, want) in [
        (0, 33, "33 events missing"),
        (0, 1, "1 event missing"),
        (2, 0, "2 older events dropped"),
        (1, 0, "1 older event dropped"),
        (2, 33, "2 dropped  ·  33 missing"),
    ] {
        view.lost = lost;
        view.transport.missing = missing;
        for compact in [true, false] {
            let frame = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.max_rect();
                    if compact {
                        view.compact(ui, r);
                    } else {
                        view.stream(ui, r, false);
                    }
                });
            });
            assert!(
                frame
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()==want)),
                "{want}"
            );
        }
    }
}

#[test]
fn navigation_menu_aligns_its_labels_below_the_toolbar() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut view = live();
    view.append(&[row(1, 10), row(2, 20)]).unwrap();
    view.filter();
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1024., 768.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    view.toolbar(
                        ui,
                        Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 44.)),
                    )
                });
            },
        )
    };
    let text = |f: &egui::FullOutput, name: &str| {
        f.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let trigger = text(&frame(vec![]), "Navigate");
    let pos = trigger.center();
    for pressed in [true, false] {
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            },
        ]);
    }
    frame(vec![]);
    let open = frame(vec![]);
    let source = text(&open, "Event source");
    let latest = text(&open, "Latest");
    assert!(
        (source.left() - latest.left()).abs() <= 1.,
        "{source:?} {latest:?}"
    );
}

#[test]
fn playback_uses_time_and_stable_order_and_stops_at_missing_evidence() {
    let mut view = live();
    view.append(&[
        row(1, 10),
        row(2, 10),
        row(3, 260),
        row(7, 365),
        row(8, 390),
    ])
    .unwrap();
    view.filter();
    view.play(1.);
    assert_eq!(view.selected, Some(0));
    view.advance(1.001);
    assert_eq!(view.selected, Some(1));
    view.advance(1.4);
    assert_eq!(view.selected, Some(2));
    assert!(view.transport.clock.is_none());
    assert_eq!(view.transport.missing, 3);
    view.select(3);
    view.transport.speed = 1;
    view.play(2.);
    view.advance(2.013);
    assert_eq!(view.selected, Some(4));
    assert!(!view.follow);
}

#[test]
fn unknown_time_never_becomes_zero_and_eviction_never_moves_the_cursor() {
    let mut view = live();
    let mut unknown = row(2, 0);
    unknown.as_object_mut().unwrap().remove("ms");
    view.append(&[row(1, 0), unknown, row(3, 2)]).unwrap();
    view.filter();
    view.play(0.);
    view.advance(90.);
    assert_eq!(view.selected, Some(0));
    assert_eq!(view.transport.marks[1].time, None);
    for seq in 4..=HISTORY as u64 + 1 {
        view.append(&[row(seq, seq)]).unwrap();
    }
    view.filter();
    assert!(view.selected.is_none() && view.transport.evicted);
    view.latest();
    assert!(!view.transport.evicted && view.follow);
}

#[test]
fn an_unidentified_usb_exchange_does_not_invent_a_protocol() {
    let mut view = live();
    view.append(&[json!({"session":"a","seq":1,"ms":0,"event":"usb-request"})])
        .unwrap();
    view.filter();
    assert_eq!(view.transport.lanes, [0]);
    assert!(!view.transport.categories.contains("CTAPHID"));
}

#[test]
fn intervals_require_the_same_protocol_attachment_and_segment() {
    for (seq, attachment, protocol, expected) in [
        (2, 1, "CCID", Some(6)),
        (3, 1, "CCID", None),
        (2, 2, "CCID", None),
        (2, 1, "CTAPHID", None),
    ] {
        let mut view = live();
        view.append(&[
            json!({"session":"a","seq":1,"ms":1,"event":"usb-request","attachment":1,"protocol":"CCID","applet":"PIV"}),
            json!({"session":"a","seq":seq,"ms":6,"event":"usb-response","request_seq":1,"attachment":attachment,"protocol":protocol,"applet":"PIV"}),
            json!({"session":"a","seq":4,"ms":8,"event":"usb-request","protocol":"OTP HID","applet":"OTP"})
        ]).unwrap();
        view.filter();
        assert_eq!(view.transport.marks[0].end, expected);
        view.applet = Some("OTP".into());
        view.dirty = true;
        view.filter();
        assert_eq!(view.indices, [2]);
        assert_eq!(view.transport.lanes, [3]);
    }
}

#[test]
fn all_recording_sources_yield_identical_passive_playback() {
    let dir = tempfile::tempdir().unwrap();
    let mut rec =
        report::Recording::new(dir.path(), "a", &json!({"backend":"native"}), "usbip").unwrap();
    let path = rec.directory.clone();
    rec.add(&json!({"event":"waiting","request":"p"}));
    rec.add(&json!({"event":"denied","request":"p"}));
    rec.finish(true).unwrap();
    let mut first = None;
    for file in [
        path.clone(),
        path.join("report.json"),
        path.join("trace.zip"),
    ] {
        let mut view = Inspector::from_report(&file).unwrap();
        view.filter();
        view.play(1.);
        view.advance(100.);
        assert!(view.saved() && !view.follow);
        assert!(view.transport.clock.is_none());
        let event = view.rows[view.selected.unwrap()].clone();
        assert_eq!(&event, first.get_or_insert(event.clone()));
    }
}

#[test]
fn old_recordings_never_import_live_packet_details() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    for version in [1, 2] {
        let data = json!({"version":version,"complete":false,"truncated":true,"omitted":3,
            "events":[{"event":"usb-request","ms":17,"protocol":"CTAPHID","seq":10,
                "raw":"90 04","decoded":{"versions":["private"]},"rp_id":"private","masked":false}]});
        std::fs::write(&file, data.to_string()).unwrap();
        let mut view = Inspector::from_report(&file).unwrap();
        view.filter();
        assert_eq!(view.transport.range, Some((17, 17)));
        assert_eq!(view.rows[0]["protocol"], "CTAPHID");
        assert!(
            requests::LIVE_FIELDS
                .iter()
                .all(|k| view.rows[0].get(k).is_none())
        );
        assert!(!view.saved.as_ref().unwrap().to_string().contains("private"));
    }
    for events in [
        json!([]),
        json!([{"event":"input"}]),
        json!([{"event":"input","ms":2},{"event":"input","ms":1}]),
    ] {
        std::fs::write(&file, json!({"version":2,"events":events}).to_string()).unwrap();
        assert!(Inspector::from_report(&file).is_err());
    }
}

#[test]
fn connection_bar_covers_only_continuous_observations_of_one_attachment() {
    for (seq, attachment, end) in [(3, 1, Some(20)), (4, 1, Some(10)), (3, 2, Some(10))] {
        let mut view = live();
        view.append(&[
            json!({"session":"a","event":"connected","seq":1,"ms":0,"attachment":1,"usb":true}),
            json!({"session":"a","event":"waiting","seq":2,"ms":10,"attachment":1,"usb":true}),
            json!({"session":"a","event":"disconnected","seq":seq,"ms":20,"attachment":attachment,"usb":false})
        ]).unwrap();
        view.filter();
        assert_eq!(view.transport.marks[0].end, end);
    }
}

#[test]
fn packet_steps_keep_other_lanes_in_context_without_playing_their_rows() {
    let mut view = live();
    view.append(&[
        row(1,0),
        json!({"session":"a","seq":2,"ms":2,"event":"usb-request","protocol":"CTAPHID"}),
        json!({"session":"a","seq":3,"ms":3,"event":"usb-request","protocol":"CCID"}),
        json!({"session":"a","seq":4,"ms":102,"event":"usb-response","request_seq":2,"protocol":"CTAPHID"}),
    ]).unwrap();
    view.category = Some("CTAPHID");
    view.filter();
    assert_eq!(view.transport.lanes, [0, 1, 2]);
    assert_eq!(view.transport.range, Some((0, 102)));
    assert_eq!(view.indices, [1, 3]);
    view.play(1.);
    view.advance(1.05);
    assert_eq!(view.selected, Some(1));
    view.advance(1.11);
    assert_eq!(view.selected, Some(3));
    assert!(view.transport.clock.is_none());
}
