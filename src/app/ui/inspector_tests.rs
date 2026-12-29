// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn cursor_tracks_the_last_event_even_if_status_was_older() {
    let mut inspector = Inspector {
        session: "a".into(),
        ..Default::default()
    };
    let event = |seq| json!({"session":"a","seq":seq,"event":"connected","usb":true,"ms":seq});
    inspector.append(&[event(1), event(2)]).unwrap();
    inspector.append(&[event(2), event(5)]).unwrap();
    assert_eq!(inspector.rows.len(), 3);
    assert_eq!(inspector.rows[2]["gap"], 2);
    assert!(inspector.rows[2]["before"].is_null());
    assert_eq!(inspector.cursor, 5);
    assert!(inspector.append(&[json!({"session":"b","seq":6})]).is_err());
    for seq in 6..=600 {
        inspector.append(&[event(seq)]).unwrap();
    }
    assert_eq!(inspector.rows.len(), HISTORY);
    assert_eq!(inspector.rows.back().unwrap()["ms"], 600);
}

#[test]
fn inspect_a_saved_session_without_an_owner() {
    let tmp = tempfile::tempdir().unwrap();
    let mut record =
        report::Recording::new(tmp.path(), "a", &json!({"backend":"native"}), "usbip").unwrap();
    let zip = record.directory.join("trace.zip");
    record.add(&json!({"event":"waiting","request":"p","usb":true}));
    record.finish(false).unwrap();
    let mut inspector = Inspector::from_report(&zip).unwrap();
    assert!(inspector.saved());
    assert_eq!(inspector.rows.back().unwrap()["before"]["request"], "p");
    let ctx = egui::Context::default();
    configure(&ctx);
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| inspector.show(ui));
    });
}

#[test]
fn filters_keep_visible_selection_and_latest_restores_follow() {
    let mut view = Inspector::live(&json!({"session":"a"}));
    let event = |i| json!({"session":"a","seq":i,"event":"cycle-ready","iteration":i,"request":format!("token-{i}")});
    view.append(&[event(1), event(2)]).unwrap();
    view.filter();
    assert_eq!(view.selected, Some(1));
    view.select(0);
    view.append(&[event(3)]).unwrap();
    view.filter();
    assert_eq!(view.selected, Some(0));
    for (needle, i) in [("TOKEN-2", 1), ("3", 2), ("cycle", 2)] {
        view.filter = needle.into();
        view.dirty = true;
        view.filter();
        assert_eq!(view.selected, Some(i));
    }
    view.category = Some("USB");
    view.dirty = true;
    view.filter();
    assert!(view.selected.is_none());
    view.category = None;
    view.dirty = true;
    view.filter();
    view.latest();
    assert!(view.follow);
    assert_eq!(view.selected, Some(2));
}

#[test]
fn live_request_keeps_the_decoded_fields_beside_masked_bytes_at_both_sizes() {
    let mut view = Inspector::live(&json!({"session":"a"}));
    view.append(&[
        json!({"session":"a","seq":1,"ms":3,"event":"usb-request",
        "protocol":"CTAPHID","operation":"MakeCredential","rp_id":"virtual.example","endpoint":1,"length":83,
        "raw":"90 01 ** ","masked":true,"algorithms":[-7],"extensions":["credProtect"]}),
        json!({"session":"a","seq":2,"ms":4,"event":"waiting"}),
    ])
    .unwrap();
    view.filter = "VIRTUAL.EXAMPLE".into();
    view.category = Some("CTAPHID");
    for (width, height) in [(1024., 768.), (1440., 900.)] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let frame = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width - 218., height - 160.),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| view.show(ui));
            },
        );
        assert_eq!(view.indices, [0]);
        let text = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        for field in [
            "MakeCredential",
            "CTAPHID   ·   USB OUT 1   ·   83 bytes",
            "virtual.example",
            "ES256",
            "credProtect",
            "Raw · hex",
        ] {
            assert!(text.contains(field), "{field} at {width}: {text}");
        }
        assert_eq!(
            text.matches("MakeCredential").count(),
            2,
            "one row and one heading: {text}"
        );
        assert!(!text.contains("90 01"), "hex starts collapsed");
    }
}

#[test]
fn find_matching_applets_across_card_and_otp_interfaces() {
    let mut view = Inspector::live(&json!({"session":"a"}));
    view.append(&[
        json!({"session":"a","seq":1,"event":"usb-request","protocol":"CCID","applet":"PIV",
            "operation":"GET DATA","object":"5FC105","raw":"6F 00","ms":1}),
        json!({"session":"a","seq":2,"event":"usb-request","protocol":"OTP HID","applet":"OTP",
            "operation":"HMAC challenge · slot 1","slot":"30","ms":2}),
    ])
    .unwrap();
    for (needle, group, seq) in [
        ("piv", "CCID", 0),
        ("5fc105", "CCID", 0),
        ("otp", "OTP HID", 1),
    ] {
        view.filter = needle.into();
        view.category = Some(group);
        view.dirty = true;
        view.filter();
        assert_eq!(view.indices, [seq]);
    }
    assert_eq!(
        request_title(&view.rows[0]).as_deref(),
        Some("PIV · GET DATA")
    );
    assert_eq!(view.rows[0]["raw"], "6F 00");
}

#[test]
fn the_filtered_response_shows_both_sides_and_the_assembled_info() {
    let mut view = Inspector::live(&json!({"session":"a"}));
    view.append(&[
        json!({"session":"a","seq":10,"ms":0,"event":"usb-request","applet":"FIDO","operation":"GetInfo","protocol":"CCID","endpoint":2,"length":6,"raw":"80 10 "}),
        json!({"session":"a","seq":11,"ms":1,"event":"usb-response","request_seq":10,"applet":"FIDO","operation":"GetInfo","protocol":"CCID","status_code":"6100","result":"More data available","length":258,"raw":"80 ** 61 00 "}),
        json!({"session":"a","seq":12,"ms":2,"event":"usb-request","applet":"FIDO","operation":"GET RESPONSE","protocol":"CCID","raw":"00 C0 "}),
        json!({"session":"a","seq":13,"ms":3,"event":"usb-response","request_seq":12,"origin_seq":10,"applet":"FIDO","operation":"GET RESPONSE","protocol":"CCID","endpoint":3,"status_code":"9000","result":"Success","length":36,"raw":"80 90 00 ","assembled":"00 A1 ** ","decoded":{"versions":["FIDO_2_3"],"options":{"clientPin":true}}}),
    ]).unwrap();
    view.filter = "clientPin".into();
    view.filter();
    assert_eq!(view.indices, [3]);
    let ctx = egui::Context::default();
    configure(&ctx);
    let frame = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| view.show(ui));
    });
    let text = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    for label in [
        "FIDO · GetInfo",
        "Request #10",
        "Response #11",
        "Response #13",
        "FIDO_2_3",
        "Enabled options",
        "Assembled CTAP · hex",
    ] {
        assert!(text.contains(label), "{label}: {text}");
    }
    assert!(!text.contains("00 A1"));
    view.filter = "#10".into();
    view.dirty = true;
    view.filter();
    assert_eq!(view.indices, [0, 1, 3]);
}

#[test]
fn shrinking_the_event_list_keeps_the_selected_row_visible() {
    let mut view = Inspector::live(&json!({"session":"a"}));
    for n in 1..=16 {
        view.append(&[json!({"session":"a","seq":n,"ms":n,"event":"connected"})])
            .unwrap();
    }
    view.filter();
    let ctx = egui::Context::default();
    configure(&ctx);
    for height in [340., 195.] {
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                view.table(
                    ui,
                    Rect::from_min_size(egui::Pos2::ZERO, vec2(520., height)),
                    true,
                );
            });
        });
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="00:00.016" && t.pos.y < height && s.clip_rect.contains(t.pos))),"latest row clipped at height {height}");
    }
}

#[test]
fn offline_timeline_plays_a_dropped_report_and_keeps_its_position() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.json");
    let report = json!({
        "version":2, "complete":true, "session":"offline", "duration_ms":3000,
        "backend":"native", "transport":"usbip",
        "events":[
            {"event":"start","ms":0},
            {"event":"waiting","ms":1000,"request":"q"},
            {"event":"denied","ms":2000,"request":"q"},
            {"event":"stopped","ms":3000}
        ]
    });
    std::fs::write(&path, report.to_string()).unwrap();
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop {
        doctor: json!({}),
        next: Some(Instant::now() + Duration::from_secs(60)),
        ..Default::default()
    };
    desk.switch_view(View::Timeline);
    let render = |desk: &mut Desktop, time, files, click| {
        let mut events = Vec::new();
        if let Some(pos) = click {
            events.push(egui::Event::PointerMoved(pos));
            events.extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            }));
        }
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(940., 660.))),
            time: Some(time),
            events,
            dropped_files: files,
            ..Default::default()
        };
        let mut area = egui::Id::NULL;
        let output = ctx.run(raw, |ctx| {
            desk.refresh(ctx);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    area = ui.id().with(egui::Id::new("recording"));
                    desk.show(ui);
                });
        });
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if t.galley.text().contains("use of widget ID") || t.galley.text() == "Return to live")));
        assert!(desk.devices.is_empty() && desk.last.is_none());
        area
    };
    let file = egui::DroppedFile {
        path: Some(path),
        ..Default::default()
    };
    let area = render(&mut desk, 0., vec![file], None);
    assert!(desk.opening.is_some());
    let start = Instant::now();
    while desk.opening.is_some() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
        render(&mut desk, 0.1, vec![], None);
    }
    assert!(desk.report.as_ref().is_some_and(Inspector::saved));
    render(&mut desk, 0.2, vec![], None);
    let control = |name| ctx.read_response(area.with(name)).unwrap().rect.center();
    let play = control("play");
    let selected = |desk: &Desktop| desk.report.as_ref().unwrap().selected;
    render(&mut desk, 1., vec![], Some(play));
    render(&mut desk, 2.1, vec![], None);
    assert_eq!(selected(&desk), Some(1));
    render(&mut desk, 2.2, vec![], Some(play));
    render(&mut desk, 4., vec![], None);
    assert_eq!(selected(&desk), Some(1));
    render(&mut desk, 4.1, vec![], Some(control("Next")));
    assert_eq!(selected(&desk), Some(2));
    render(&mut desk, 4.2, vec![], Some(control("Previous")));
    assert_eq!(selected(&desk), Some(1));
    render(&mut desk, 4.3, vec![], Some(play));
    assert!(desk.report.as_ref().unwrap().transport.clock.is_some());
    desk.switch_view(View::Workbench);
    render(&mut desk, 4.4, vec![], None);
    desk.switch_view(View::Timeline);
    render(&mut desk, 8., vec![], None);
    assert!(desk.report.as_ref().unwrap().transport.clock.is_none());
    assert_eq!(selected(&desk), Some(1));
    render(&mut desk, 8.1, vec![], Some(control("Open recording")));
    assert!(desk.opening.is_some());
    desk.opening = None;
    render(&mut desk, 8.2, vec![], Some(control("Close recording")));
    assert!(desk.report.is_none() && matches!(desk.page, Page::Report));
}

#[test]
fn timeline_uses_the_last_start_marker_and_a_recording_clock() {
    let status = json!({"session":"a"});
    let event = |seq, ms, kind| json!({"session":"a","seq":seq,"ms":ms,"event":kind});
    let rows = [
        event(1, 50, "listening"),
        event(2, 500, "recording"),
        event(3, 900, "step"),
        event(4, 1010, "recording"),
        event(5, 1020, "step"),
    ];
    let mut capture = Inspector::live(&status);
    capture.append_recorded(&rows).unwrap();
    capture.append_recorded(&[event(6, 1030, "step")]).unwrap();
    assert_eq!(capture.len(), 3);
    assert_eq!(capture.rows[0]["seq"], 4);
    assert!(capture.rows[0].get("gap").is_none());
    assert!(capture.rows[0]["before"].is_null());
    assert_eq!(capture.rows[0]["ms"], 0);
    assert_eq!(capture.rows[1]["ms"], 10);
    assert_eq!(capture.rows[2]["ms"], 20);

    let mut startup = Inspector::live(&status);
    startup.append_recorded(&rows[..1]).unwrap();
    assert_eq!(startup.rows[0]["event"], "listening");
    assert_eq!(startup.rows[0]["ms"], 50);
}
