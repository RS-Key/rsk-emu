// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn waiting() -> Desktop {
    let mut desk = Desktop::default();
    for (name, backend) in [
        ("button-key-with-a-very-long-name", "native"),
        ("second", "picoem"),
    ] {
        let path = PathBuf::from(name);
        desk.select(path.clone());
        let d = desk.devices.get_mut(&path).unwrap();
        d.status = json!({"name":name,"backend":backend,"session":name,"process":true,"usb":true,"attachment":2,"panel":false,"request":"q","waiting":true,"actions":["touch","deny","button","disconnect","power-cycle"]});
        d.prompt = json!({"request":"q","kind":"presence","actions":["touch","deny"]});
        d.inspector = inspector::Inspector::live(&d.status);
        d.inspector
            .append(&[json!({"event":"waiting","session":name,"seq":1,"ms":0,"request":"q"})])
            .unwrap();
        d.inspector.reveal();
    }
    desk
}

#[test]
fn review_is_passive_and_live_requires_a_new_observation() {
    let mut desk = waiting();
    let path = PathBuf::from("second");
    let d = desk.devices.get_mut(&path).unwrap();
    assert!(d.can("touch"));
    d.board.rotate();
    assert!(!d.can("touch") && !d.can("button") && !d.can("deny"));
    d.contact = Some(session::Contact::new().0);
    desk.switch_view(View::Timeline);
    let ctx = egui::Context::default();
    configure(&ctx);
    let _ = ctx.run(
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: Key::Space,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
                physical_key: None,
            }],
            focused: true,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| desk.show(ui));
        },
    );
    for device in desk.devices.values() {
        assert!(!device.busy());
        assert!(device.contact.is_none() && !device.board.rotating());
        assert_eq!(device.inspector.cursor(), 1);
    }
    desk.switch_view(View::Focus);
    let d = &desk.devices[&path];
    assert!(d.prompt.is_null() && d.screen.is_none() && !d.can("touch"));
    assert_eq!(d.status["attachment"], 2);
    assert_eq!(d.inspector.cursor(), 1);
}

#[test]
fn timeline_waits_for_record_even_when_workbench_has_events() {
    let mut desk = waiting();
    let ctx = egui::Context::default();
    configure(&ctx);
    desk.switch_view(View::Timeline);
    let idle = focus_frame(&mut desk, &ctx, vec![]);
    for name in [
        "Not recording",
        "Start recording",
        "Open recording",
        "Return to live",
    ] {
        assert!(
            idle.iter().any(|label| label == name),
            "missing {name} in {idle:?}"
        );
    }
    for name in ["Play", "Event details", "Follow live", "Stop recording"] {
        assert!(!idle.iter().any(|label| label == name), "{name}");
    }
    desk.switch_view(View::Workbench);
    assert_eq!(desk.devices[&PathBuf::from("second")].inspector.cursor(), 1);
}

#[test]
fn normal_launch_leaves_the_new_key_dialog_closed() {
    let mut desk = Desktop::new(None, None);
    desk.update_saved(json!([]));
    assert_eq!(desk.prefs.view, View::Focus);
    assert!(matches!(desk.page, Page::Focus));
    desk.switch_view(View::Workbench);
    assert!(matches!(desk.page, Page::Workbench));
    desk.switch_view(View::Focus);
    assert!(matches!(desk.page, Page::Focus));
    desk.switch_view(View::Timeline);
    assert!(desk.opening.is_none());
    assert!(matches!(desk.page, Page::Report));
    assert!(desk.devices.is_empty());

    assert!(matches!(
        Desktop::new(Some(defaults()), None).page,
        Page::New
    ));
    let path = PathBuf::from("live.sock");
    assert!(Desktop::new(None, Some(path.clone())).current(&path));
}

fn focus_frame(desk: &mut Desktop, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<String> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(940., 660.))),
        focused: true,
        events,
        ..Default::default()
    };
    ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                if matches!(desk.page, Page::Library) {
                    desk.shell(ui);
                } else {
                    desk.show(ui);
                }
            });
    })
    .shapes
    .into_iter()
    .filter_map(|s| match s.shape {
        egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
        _ => None,
    })
    .collect()
}

fn click_count(desk: &mut Desktop, ctx: &egui::Context) -> bool {
    let pos = egui::pos2(60., 642.);
    focus_frame(desk, ctx, vec![]);
    focus_frame(desk, ctx, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        focus_frame(
            desk,
            ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    egui::Popup::is_any_open(ctx)
}

#[test]
fn empty_focus_offers_creation_without_library_or_recording_links() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.update_saved(json!([]));
    let labels = focus_frame(&mut desk, &ctx, vec![]);
    assert!(labels.iter().any(|s| s == "New virtual key"));
    assert!(!labels.iter().any(|s| s == "Key library"));
    assert!(!labels.iter().any(|s| s == "Open recording"));
}

#[test]
fn footer_opens_recordings_with_or_without_saved_keys() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.update_saved(json!([]));
    assert!(click_count(&mut desk, &ctx));
    focus_frame(&mut desk, &ctx, vec![]);
    let menu = focus_frame(&mut desk, &ctx, vec![]);
    assert!(menu.iter().any(|s| s.starts_with("Open recording")));
    assert!(menu.iter().any(|s| s == "Library"));
    desk.update_saved(json!([{"id":"0123456789abcdef0123456789abcdef","name":"Saved"}]));
    let saved = focus_frame(&mut desk, &ctx, vec![]);
    assert!(saved.iter().any(|s| s == "Key library"));
    assert!(!saved.iter().any(|s| s == "Open recording"));
    focus_frame(&mut desk, &ctx, vec![]);
    let menu = focus_frame(&mut desk, &ctx, vec![]);
    assert!(menu.iter().any(|s| s == "Saved"));
    assert!(menu.iter().any(|s| s.starts_with("Open recording")));

    desk.update_saved(json!([]));
    focus_frame(&mut desk, &ctx, vec![]);
    let empty = focus_frame(&mut desk, &ctx, vec![]);
    assert!(!empty.iter().any(|s| s == "Saved" || s == "Key library"));
    assert!(empty.iter().any(|s| s.starts_with("Open recording")));
}

#[test]
fn recording_actions_stay_available_after_the_last_key_stops() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    let path = PathBuf::from("trial.sock");
    desk.select(path.clone());
    let key = desk.devices.get_mut(&path).unwrap();
    key.status = json!({"name":"Trial","process":true,"usb":false});
    key.present = true;
    desk.update_saved(json!([{"id":"0123456789abcdef0123456789abcdef","name":"Saved"}]));
    assert!(click_count(&mut desk, &ctx));
    focus_frame(&mut desk, &ctx, vec![]);
    let menu = focus_frame(&mut desk, &ctx, vec![]);
    assert!(menu.iter().any(|s| s == "0 connected"));
    assert!(menu.iter().any(|s| s.starts_with("Open recording")));
    desk.devices.get_mut(&path).unwrap().status["process"] = json!(false);
    desk.sync_running();
    let menu = focus_frame(&mut desk, &ctx, vec![]);
    assert!(menu.iter().any(|s| s == "Saved"));
    assert!(!menu.iter().any(|s| s == "Trial"));
    assert!(menu.iter().any(|s| s.starts_with("Open recording")));
    desk.page = Page::Library;
    desk.report = Some(Default::default());
    let sidebar = focus_frame(&mut desk, &ctx, vec![]);
    assert!(sidebar.iter().any(|s| s == "Virtual keys"));
    assert!(sidebar.iter().any(|s| s == "Recordings"));
    assert!(sidebar.iter().any(|s| s == "Recorded session"));
}

#[test]
fn discovery_opens_live_keys_in_focus_and_follows_the_last_one_out() {
    let mut desk = Desktop::new(None, None);
    desk.prefs.view = View::Timeline;
    desk.startup = Some(Instant::now() + Duration::from_secs(30));
    let a = PathBuf::from("a.sock");
    let b = PathBuf::from("b.sock");
    for path in [&a, &b] {
        desk.devices.insert(path.clone(), Device::new(path.clone()));
    }
    let id = "0123456789abcdef0123456789abcdef";
    desk.resume = Some(id.into());
    desk.update_saved(json!([{"id":id}]));
    desk.devices.get_mut(&a).unwrap().status = json!({"process":true,"usb":false});
    desk.sync_running();
    assert!(matches!(desk.page, Page::Focus));
    desk.devices.get_mut(&b).unwrap().status = json!({"process":true,"device_id":id});
    desk.sync_running();
    assert!(desk.current(&b));
    assert_eq!(desk.prefs.view, View::Focus);
    desk.switch_view(View::Workbench);
    desk.devices.get_mut(&b).unwrap().status["process"] = json!(false);
    desk.sync_running();
    assert!(desk.current(&a));
    assert_eq!(desk.prefs.view, View::Workbench);
    desk.devices.get_mut(&a).unwrap().status["process"] = json!(false);
    desk.sync_running();
    assert!(desk.last.is_none());
    assert!(matches!(desk.page, Page::Workbench));
    desk.switch_view(View::Timeline);
    assert!(matches!(desk.page, Page::Report));
    assert!(desk.opening.is_none());
}

#[test]
fn discovery_preserves_deliberate_navigation() {
    let mut desk = waiting();
    desk.report = Some(Default::default());
    for page in [
        Page::Library,
        Page::Recordings(Default::default()),
        Page::New,
        Page::Report,
    ] {
        desk.page = page;
        desk.sync_running();
        assert!(!matches!(desk.page, Page::Key(_) | Page::Focus));
    }
}

#[test]
fn settings_fields_leave_clearance_on_both_sides_of_the_row() {
    let row = Rect::from_min_size(egui::Pos2::ZERO, vec2(570., 50.));
    let field = field_rect(row, 240.);
    assert_eq!(field.top() - row.top(), 8.);
    assert_eq!(row.bottom() - field.bottom(), 8.);
    assert_eq!(field.right(), row.right());
    assert_eq!(field.width(), 240.);
}

#[test]
fn preferences_round_trip_and_refuse_invalid_zoom() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("private");
    let mut p = Preferences {
        view: View::Workbench,
        light: true,
        zoom: 140,
        pico: true,
        keep: true,
        ..Default::default()
    };
    p.save(&root).unwrap();
    assert!(Preferences::load(&root).unwrap() == p);
    p.zoom = 0;
    p.save(&root).unwrap();
    assert!(Preferences::load(&root).is_err());
}

#[test]
fn navigation_and_owner_status_render_in_both_themes_at_supported_scales() {
    let mut desk = waiting();
    assert!(engine(&json!({"backend":"native"})) != engine(&json!({"backend":"picoem"})));
    for light in [false, true] {
        let ctx = egui::Context::default();
        configure(&ctx);
        desk.prefs.light = light;
        desk.prefs.apply(&ctx);
        for size in [vec2(940., 660.), vec2(1440., 900.)] {
            for scale in [1., 1.5, 2.] {
                ctx.set_pixels_per_point(scale);
                for view in [View::Focus, View::Workbench, View::Timeline] {
                    desk.prefs.view = view;
                    let raw = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let frame = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| desk.show(ui));
                    });
                    let labels = frame
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Text(t) => Some(t.galley.text()),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    for name in [
                        "RS-Key",
                        "Focus",
                        "Workbench",
                        "Timeline",
                        "Settings",
                        "2 awaiting input",
                    ] {
                        assert!(labels.contains(&name), "{name} at {size:?} {scale}×");
                    }
                    assert_eq!(labels.contains(&"Press BOOT"), view != View::Timeline);
                    assert_eq!(labels.contains(&"Space"), view != View::Timeline);
                    if view != View::Timeline {
                        let span = |name| {
                            frame
                                .shapes
                                .iter()
                                .find_map(|s| match &s.shape {
                                    egui::Shape::Text(t) if t.galley.text() == name => {
                                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                                    }
                                    _ => None,
                                })
                                .unwrap()
                        };
                        let boot = span("Press BOOT");
                        let hint = span("Space");
                        assert!(
                            hint.left() - boot.right() >= 16.,
                            "{view:?}: {boot:?} {hint:?}"
                        );
                        assert!((hint.center().y - boot.center().y).abs() <= 1.);
                    }
                    assert!(
                        !labels
                            .iter()
                            .any(|label| label.contains("use of widget ID"))
                    );
                }
            }
        }
    }
}

#[test]
fn animation_default_supports_old_preferences_and_off_applies_to_both_themes() {
    let mut prefs: Preferences = toml::from_str("grid = false").unwrap();
    assert!(prefs.animations);
    prefs.animations = false;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("home");
    prefs.save(&root).unwrap();
    let mut prefs = Preferences::load(&root).unwrap();
    let ctx = egui::Context::default();
    for light in [true, false] {
        prefs.light = light;
        prefs.apply(&ctx);
        assert_eq!(ctx.style().animation_time, 0.);
        assert!(!ctx.style().visuals.text_cursor.blink);
        assert_eq!(ctx.style().scroll_animation.duration.max, 0.);
    }
    prefs.animations = true;
    prefs.apply(&ctx);
    assert!(ctx.style().animation_time > 0.);
    assert!(ctx.style().visuals.text_cursor.blink);
    assert!(ctx.style().scroll_animation.duration.max > 0.);
}

#[test]
fn profiles_open_over_the_current_key() {
    let mut desk = waiting();
    let ctx = egui::Context::default();
    configure(&ctx);
    let _ = ctx.run(
        egui::RawInput {
            focused: true,
            events: vec![egui::Event::Key {
                key: Key::P,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| desk.show(ui));
        },
    );
    assert!(
        matches!(desk.page, Page::Key(_)),
        "profile picker replaced the active page"
    );
    assert!(!desk.shortcuts(&ctx));
}

#[test]
fn focus_fits_the_selected_name_before_abbreviating_it() {
    let mut desk = waiting();
    desk.devices
        .get_mut(&PathBuf::from("second"))
        .unwrap()
        .status["name"] = json!("defaultdgko");
    let ctx = egui::Context::default();
    configure(&ctx);
    let frame = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1440., 900.))),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| desk.show(ui));
        },
    );
    assert!(
        frame
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,egui::Shape::Text(t)
        if t.galley.text()=="defaultdgko" && !t.galley.elided && t.galley.size().y>24.)),
        "the key heading was cut off"
    );
}

#[path = "shell_shortcuts_tests.rs"]
mod keyboard;

#[test]
fn shortcuts_ignore_key_repeat_modals_and_text_focus() {
    let mut desk = waiting();
    let ctx = egui::Context::default();
    configure(&ctx);
    let send = |desk: &mut Desktop, pressed: bool, editing: bool| {
        let raw = egui::RawInput {
            focused: true,
            events: vec![egui::Event::Key {
                key: Key::Num2,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if editing {
                    ui.text_edit_singleline(&mut String::new()).request_focus();
                }
                desk.show(ui);
            });
        });
        if !pressed {
            ctx.memory_mut(|m| m.stop_text_input());
        }
    };
    desk.settings = Some(desk.prefs);
    send(&mut desk, true, false);
    desk.settings = None;
    assert_eq!(desk.prefs.view, View::Focus);
    // egui sets repeat when the key is still down after the dialog closes.
    send(&mut desk, true, false);
    assert_eq!(desk.prefs.view, View::Focus);
    send(&mut desk, false, false);
    send(&mut desk, true, true);
    assert_eq!(desk.prefs.view, View::Focus);
    send(&mut desk, false, false);
    send(&mut desk, true, false);
    assert_eq!(desk.prefs.view, View::Workbench);
    assert!(desk.devices.values().all(|d| !d.busy()));
}

#[test]
fn desktop_keeps_board_controls_and_inspector_in_their_reference_regions() {
    let mut desk = waiting();
    let key = desk.devices.get_mut(&PathBuf::from("second")).unwrap();
    key.status["record"] = json!("active");
    key.capture = inspector::Inspector::live(&key.status);
    key.capture
        .append_recorded(&[json!({"event":"recording","session":"second","seq":2,"ms":500})])
        .unwrap();
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut render = |view| {
        desk.prefs.view = view;
        let frame = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| desk.show(ui));
            },
        );
        frame
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos)),
                _ => None,
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let focus = render(View::Focus);
    assert!(focus["Rotate"].y > 690., "rotation belongs below the model");
    assert!(focus["Press BOOT"].x < focus["Deny"].x);
    assert!(focus["Key settings"].y > 200.);
    assert!(focus["Recent events"].y > 500.);
    let bench = render(View::Workbench);
    assert!(bench["Inspector"].y > 500.);
    assert!(bench["Event"].x > bench["Source"].x && bench["Source"].x > bench["Elapsed"].x);
    assert!(bench["Press BOOT"].y > bench["Rotate"].y);
    assert!(bench["Tests"].x < 240.);
    let review = render(View::Timeline);
    assert!(review.contains_key("Stop recording"));
    assert!(!review.contains_key("Start recording"));
    assert!(review["Event details"].x > 390.);
    assert!(review["Return to live"].x > 900.);
    assert!(!review.contains_key("Press BOOT"));
}

#[test]
fn diagnostics_offer_local_checks_only_on_the_host_tab() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.connection.start(Backend::Native);
    let mut info = json!({"host":false});
    for platform in ["macos", "linux", "windows"] {
        desk.connection.platform = Some(platform);
        let mut frame = Default::default();
        for _ in 0..3 {
            frame = ctx.run(Default::default(), |ctx| {
                desk.connection.show(ctx, &mut info)
            });
        }
        let visible = |name: &str| {
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==name))
        };
        assert_eq!(
            visible("Check connection"),
            platform == std::env::consts::OS
        );
        assert_eq!(visible("Setup guide"), platform != std::env::consts::OS);
        assert!(visible("Desktop command"));
        assert!(!frame.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("use of widget ID"))),"diagnostics controls share a widget ID");
    }
}

fn press(key: Key) -> Vec<egui::Event> {
    [true, false]
        .map(|pressed| egui::Event::Key {
            key,
            pressed,
            repeat: false,
            modifiers: Default::default(),
            physical_key: None,
        })
        .to_vec()
}

#[test]
fn empty_desktop_opens_workbench_and_timeline_with_shortcuts() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        desk.prefs.light = light;
        desk.prefs.apply(&ctx);
        desk.update_saved(json!([]));
        focus_frame(&mut desk, &ctx, vec![]);
        let workbench = focus_frame(&mut desk, &ctx, press(Key::Num2));
        for name in ["Virtual keys", "New virtual key", "Library", "Recordings"] {
            assert!(
                workbench.iter().any(|s| s == name),
                "Workbench missing {name}"
            );
        }
        let timeline = focus_frame(&mut desk, &ctx, press(Key::Num3));
        assert!(timeline.iter().any(|s| s == "Open recording"));
        assert!(!timeline.iter().any(|s| s == "Return to live"));
        let focus = focus_frame(&mut desk, &ctx, press(Key::Num1));
        assert!(focus.iter().any(|s| s == board::PREVIEW_HINT));
        assert!(desk.devices.is_empty() && desk.last.is_none() && desk.opening.is_none());
    }
}

#[test]
fn recording_dialog_survives_refresh_without_a_key() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop {
        opening: Some(Default::default()),
        doctor: json!({}),
        next: Some(Instant::now() + Duration::from_secs(60)),
        ..Default::default()
    };
    let _ = ctx.run(Default::default(), |ctx| desk.refresh(ctx));
    assert!(
        desk.opening.is_some(),
        "refresh dismissed the recording picker"
    );
    assert!(desk.devices.is_empty());
}

#[test]
fn board_only_hides_the_desktop_and_returns_to_the_same_live_key() {
    for view in [View::Focus, View::Workbench] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = waiting();
        desk.switch_view(view);
        let path = desk.last.clone().unwrap();
        let d = desk.devices.get_mut(&path).unwrap();
        d.board.rotate();
        d.board.angles = vec2(0.7, 0.3);
        let before = focus_frame(&mut desk, &ctx, vec![]);
        assert!(
            before.iter().any(|s| s == "Board only"),
            "missing Board only button in {view:?}"
        );
        focus_frame(&mut desk, &ctx, press(Key::B));
        for key in [Key::R, Key::Num3, Key::N] {
            let frame = focus_frame(&mut desk, &ctx, press(key));
            assert!(
                !frame.iter().any(|s| matches!(
                    s.as_str(),
                    "Focus"
                        | "Workbench"
                        | "Timeline"
                        | "Key settings"
                        | "Click BOOT"
                        | "Hold"
                        | "Lock"
                        | "Rotate"
                        | "Shortcuts"
                        | "Board only"
                        | "Virtual keys"
                )),
                "desktop controls leaked into Board only"
            );
            assert!(
                frame.iter().any(|s| s == "Press BOOT"),
                "missing prompt in Board only"
            );
            assert!(frame.iter().any(|s| s == "Deny"));
            let d = &desk.devices[&path];
            assert!(d.board.accepts_input() && d.can("touch"));
            assert_eq!(d.board.angles, egui::Vec2::ZERO);
            assert!(desk.current(&path));
        }
        focus_frame(&mut desk, &ctx, press(Key::Escape));
        let after = focus_frame(&mut desk, &ctx, vec![]);
        assert!(after.iter().any(|s| s == "Board only"));
        assert!(desk.current(&path));
        assert_eq!(desk.prefs.view, view);
        assert!(desk.devices.values().all(|d| !d.busy()));
    }
}

#[test]
fn board_only_ends_when_the_selected_key_stops() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = waiting();
    desk.switch_view(View::Focus);
    let path = desk.last.clone().unwrap();
    focus_frame(&mut desk, &ctx, press(Key::B));
    focus_frame(&mut desk, &ctx, vec![]);
    assert!(desk.expanded.is_some());
    desk.devices.get_mut(&path).unwrap().status["process"] = json!(false);
    assert!(desk.sync_running());
    focus_frame(&mut desk, &ctx, vec![]);
    assert!(desk.expanded.is_none());
    assert!(!desk.current(&path));
    let frame = focus_frame(&mut desk, &ctx, vec![]);
    assert!(frame.iter().any(|s| s == "Board only"));
    let next = desk.running().unwrap();
    assert!(next.prompt.is_null() && !next.can("touch"));
    assert!(desk.devices.values().all(|d| d.activity.is_none()));
}

#[test]
fn temporary_marker_survives_view_switches_and_does_not_replace_connection_state() {
    let mut desk = waiting();
    let ctx = egui::Context::default();
    configure(&ctx);
    let path = PathBuf::from("second");
    for d in desk.devices.values_mut() {
        d.status["actions"]
            .as_array_mut()
            .unwrap()
            .push(json!("restore"));
    }
    for view in [View::Focus, View::Workbench, View::Timeline] {
        desk.switch_view(view);
        let labels = focus_frame(&mut desk, &ctx, vec![]);
        assert!(
            labels.iter().any(|t| t == "Temporary"),
            "no marker in {view:?}"
        );
        assert!(labels.iter().any(|t| t == "Connected"));
        if view == View::Workbench {
            assert!(labels.iter().any(|t| t == "Temporary keys"));
        }
    }
    desk.switch_view(View::Focus);
    desk.devices.get_mut(&path).unwrap().board.only = true;
    let compact = focus_frame(&mut desk, &ctx, vec![]);
    assert!(compact.iter().any(|t| t == "Temporary"));
    desk.devices.get_mut(&path).unwrap().board.only = false;
    focus_frame(&mut desk, &ctx, vec![]);
    let d = desk.devices.get_mut(&path).unwrap();
    d.status["actions"] = json!(["stop", "power-cycle"]);
    for id in [Value::Null, json!("saved")] {
        desk.devices.get_mut(&path).unwrap().status["device_id"] = id;
        assert!(
            !focus_frame(&mut desk, &ctx, vec![])
                .iter()
                .any(|t| t == "Temporary")
        );
    }
}
