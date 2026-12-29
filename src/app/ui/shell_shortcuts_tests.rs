// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn recording_path_and_chooser_use_the_dialog_field_spacing() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut chooser = dialogs::Recording::default();
    for light in [true, false] {
        Preferences {
            light,
            animations: false,
            ..Default::default()
        }
        .apply(&ctx);
        let mut show = || {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(940., 660.))),
                    ..Default::default()
                },
                |ctx| {
                    chooser.show(ctx);
                },
            )
        };
        show();
        let frame = show();
        let field = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(t)
                    if (t.rect.width() - 490.).abs() < 1. && t.rect.height() < 45. =>
                {
                    Some(t.rect)
                }
                _ => None,
            })
            .unwrap();
        assert!(field.height() >= 32., "cramped recording path {field:?}");
        let mut last = field.left() - 8.;
        for name in ["Choose file…", "Choose folder…", "Cancel", "Open"] {
            let text = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == name => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap();
            let button = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(t) if t.rect.contains_rect(text) && t.rect.height() < 45. => {
                        Some(t.rect)
                    }
                    _ => None,
                })
                .unwrap();
            assert!(
                button.height() >= 34.
                    && button.top() >= field.bottom() + 7.
                    && button.left() >= last + 8.,
                "{name} {button:?}"
            );
            last = button.right();
        }
        assert!((field.right() - last).abs() < 1.);
    }
}

#[test]
fn keyboard_focus_surrounds_the_switch_in_both_positions() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut prefs = Preferences {
        animations: false,
        ..Default::default()
    };
    let r = Rect::from_min_size(egui::pos2(20., 20.), vec2(142., 26.));
    for light in [false, true] {
        prefs.light = light;
        prefs.apply(&ctx);
        for mut on in [false, true] {
            let frame = ctx.run(
                egui::RawInput {
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.memory_mut(|m| m.request_focus(ui.id().with("Check PC/SC")));
                        style::switch(ui, r, "Check PC/SC", &mut on);
                    });
                },
            );
            let track = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(t) if t.rect.size() == vec2(34., 20.) => Some(t.rect),
                    _ => None,
                })
                .unwrap();
            let ring = track.expand(3.);
            assert!(
                frame.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Rect(t) if t.rect == ring && t.stroke.width == 2.
                        && t.stroke.color == palette(!light, BLUE)
                        && s.clip_rect.contains_rect(ring)
                )),
                "focus must remain visible beside the track, on={on}, light={light}"
            );
            assert!(r.contains_rect(ring));
        }
    }
}

#[test]
fn footer_focus_leaves_room_for_the_outline_and_content() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = waiting();
    desk.prefs.animations = false;
    let controls = ["key-picker", "waiting", "diagnostics", "theme", "shortcuts"];
    for light in [false, true] {
        desk.prefs.light = light;
        desk.prefs.apply(&ctx);
        for size in [vec2(940., 660.), vec2(1440., 900.)] {
            let mut last_edge = 0.;
            for control in controls {
                let mut color = BLUE;
                let frame = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        focused: true,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                color = tone(ui, BLUE);
                                ui.memory_mut(|m| m.request_focus(ui.id().with(control)));
                                desk.show(ui);
                            });
                    },
                );
                for name in ["Press BOOT", "Space"] {
                    assert!(
                        frame.shapes.iter().any(
                            |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == name)
                        ),
                        "{control} focus hid {name}"
                    );
                }
                let ring = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.rect.top() >= size.y - FOOT && r.stroke.color == color =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("no focus outline on {control}"));
                let pad = ctx.style().spacing.button_padding;
                assert!(
                    ring.top() >= size.y - FOOT + pad.y && ring.bottom() <= size.y - pad.y,
                    "{control} touches a window edge or divider at {size:?}: {ring:?}"
                );
                assert!(ring.left() >= last_edge + ctx.style().spacing.item_spacing.x);
                assert!(ring.right() <= size.x - pad.x);
                last_edge = ring.right();
                for shape in &frame.shapes {
                    if let egui::Shape::Text(t) = &shape.shape
                        && ring.contains(t.pos)
                    {
                        let lead = if control == "waiting" {
                            12.
                        } else {
                            16. + ctx.style().spacing.item_spacing.x
                        };
                        let left = t.pos.x - ring.left() - lead;
                        let right = ring.right() - t.pos.x - t.galley.size().x;
                        assert!(
                            (left - pad.x).abs() <= 1. && (right - pad.x).abs() <= 1.,
                            "uneven padding on {control}: {left} pt left, {right} pt right"
                        );
                        assert!(!t.galley.elided);
                    }
                }
            }
        }
    }
}

#[test]
fn view_indicator_moves_independently_and_stops_when_disabled() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = waiting();
    desk.prefs.apply(&ctx);
    let mut render = |view, time: f64, enabled| {
        desk.prefs.animations = enabled;
        desk.prefs.apply(&ctx);
        desk.switch_view(view);
        let frame = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
                time: Some(time),
                focused: true,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        desk.shell(ui);
                    });
            },
        );
        assert_eq!(desk.prefs.view, view);
        frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r)
                    if r.rect.top() == 18. && r.rect.height() == 32. && r.fill == RAISED =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no solid indicator for {view:?} at {time}"))
    };
    let start = render(View::Focus, 0., true);
    assert_eq!(render(View::Workbench, 0.1, true), start);
    let moving = render(View::Workbench, 0.2, true);
    assert!(moving.left() > start.left() && moving.left() < start.right() + 1.);
    assert_eq!(render(View::Timeline, 0.2, true), moving);
    let end = render(View::Timeline, 0.21, false);
    assert!(end.left() > moving.right());
    assert_eq!(render(View::Timeline, 0.23, true), end);
    assert_eq!(render(View::Timeline, 0.8, true), end);
}

#[test]
fn board_menu_keeps_the_desktop_button_padding() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut measured = None;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let res = ui.button("Board view");
            egui::Popup::open_id(ctx, egui::Popup::default_response_id(&res));
            style::menu(&res).show(|ui| {
                measured = Some(ui.spacing().button_padding);
            });
        });
    });
    assert_eq!(measured, Some(ctx.style().spacing.button_padding));
}

#[test]
fn shortcuts_use_the_same_header_and_insets_as_settings() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = waiting();
    desk.prefs.animations = false;
    desk.prefs.apply(&ctx);
    let mut render = |name: &str, settings: bool| {
        desk.settings = settings.then_some(desk.prefs);
        let mut output = None;
        for i in 0..4 {
            let frame = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
                    focused: true,
                    events: if !settings && i == 0 {
                        vec![egui::Event::Key {
                            key: Key::F1,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Default::default(),
                        }]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ctx| {
                    desk.settings(ctx);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| desk.show(ui));
                },
            );
            output = Some(frame);
        }
        fn collect(shapes: &egui::Shape, rects: &mut Vec<egui::epaint::RectShape>) {
            match shapes {
                egui::Shape::Vec(children) => children.iter().for_each(|s| collect(s, rects)),
                egui::Shape::Rect(r) => rects.push(r.clone()),
                _ => {}
            }
        }
        let shapes = output.unwrap().shapes;
        let mut rects = Vec::new();
        shapes.iter().for_each(|s| collect(&s.shape, &mut rects));
        let text = |s: &str, bounds: Rect| {
            shapes
                .iter()
                .find_map(|s1| match &s1.shape {
                    egui::Shape::Text(t) if bounds.contains(t.pos) && t.galley.text() == s => {
                        Some(t)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {s}"))
        };
        let title = text(name, Rect::EVERYTHING);
        let frame = rects
            .iter()
            .rev()
            .find(|r| r.rect.contains(title.pos) && r.rect.height() > 200. && r.fill == BG)
            .unwrap_or_else(|| panic!("no frame for {name}"));
        assert!(
            (frame.rect.center() - egui::pos2(512., 384.)).length() < 2.,
            "{name}"
        );
        if !settings {
            for s in [
                "Navigation",
                "Device",
                "Application",
                "Closing the window leaves keys running.",
            ] {
                assert_eq!(text(s, frame.rect).pos.x, title.pos.x, "{s}");
            }
            let keys = [
                "1", "2", "3", "Space", "R", "Escape", "N", "P", ",", "T", "F1",
            ];
            for key in keys {
                // The BOOT button behind the modal also shows Space.
                let cap = text(key, frame.rect);
                let center = cap.pos + cap.galley.size() * 0.5;
                let rect = shapes
                    .iter()
                    .rev()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.rect.contains(center) && r.rect.height() <= 32. =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .expect("keycap");
                assert!(rect.height() >= 26.);
                let inset = title.pos.x - frame.rect.left();
                assert!((rect.right() - frame.rect.right() + inset).abs() <= 1.);
            }
        }
        (
            title.pos - frame.rect.min,
            title.galley.size().y,
            frame.corner_radius,
        )
    };
    let settings = render("Emulator settings", true);
    assert_eq!(render("Keyboard shortcuts", false), settings);
}

#[test]
fn shortcuts_help_captures_device_keys_and_restores_focus() {
    let mut desk = waiting();
    let ctx = egui::Context::default();
    configure(&ctx);
    desk.prefs.animations = false;
    desk.prefs.apply(&ctx);
    let press = |desk: &mut Desktop, keys: &[Key]| {
        let events = keys
            .iter()
            .flat_map(|&key| {
                [true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                })
            })
            .collect();
        focus_frame(desk, &ctx, events);
    };
    focus_frame(&mut desk, &ctx, vec![]);
    press(&mut desk, &[Key::F1, Key::Space]);
    assert!(desk.help.active());
    let labels = focus_frame(&mut desk, &ctx, vec![]);
    for name in [
        "Navigation",
        "Device",
        "Application",
        "Space",
        "F1",
        "Closing the window leaves keys running.",
    ] {
        assert!(labels.iter().any(|label| label == name), "missing {name}");
    }
    press(&mut desk, &[Key::R, Key::Num2, Key::Space]);
    assert!(desk.help.active());
    assert_eq!(desk.prefs.view, View::Focus);
    assert!(
        desk.devices
            .values()
            .all(|d| !d.busy() && !d.board.rotating())
    );
    press(&mut desk, &[Key::Escape]);
    assert!(!desk.help.active());
    let trigger = ctx
        .memory(|m| m.focused())
        .expect("return focus to Shortcuts");
    assert!(
        focus_frame(&mut desk, &ctx, vec![])
            .iter()
            .any(|s| s == "Space")
    );
    press(&mut desk, &[Key::Space]);
    assert!(desk.help.active());
    assert!(desk.devices.values().all(|d| !d.busy()));
    press(&mut desk, &[Key::Escape]);
    press(&mut desk, &[Key::Enter]);
    assert!(desk.help.active());
    press(&mut desk, &[Key::Escape]);
    assert_eq!(ctx.memory(|m| m.focused()), Some(trigger));
    press(&mut desk, &[Key::F1]);
    assert!(desk.help.active(), "F1 should reopen help from its trigger");
    press(&mut desk, &[Key::Escape]);
    press(&mut desk, &[Key::Comma]);
    assert!(
        desk.settings.is_some(),
        "settings still reachable by keyboard"
    );
    assert!(desk.devices.values().all(|d| !d.busy()));
    desk.settings = None;
    ctx.memory_mut(|m| m.surrender_focus(trigger));
    desk.prefs.shortcuts = false;
    let labels = focus_frame(&mut desk, &ctx, vec![]);
    assert!(labels.iter().any(|s| s == "Press BOOT"));
    assert!(!labels.iter().any(|s| s == "Space"));
    press(&mut desk, &[Key::F1, Key::Space]);
    assert!(desk.devices.values().all(|d| !d.busy()));
    assert!(!desk.help.active());
}

#[test]
fn theme_shortcut_requests_a_reveal_only_with_motion() {
    for animations in [true, false] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        desk.prefs.animations = animations;
        desk.prefs.apply(&ctx);
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
                focused: true,
                events: vec![egui::Event::Key {
                    key: Key::T,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    desk.shell(ui);
                });
            },
        );
        assert!(desk.prefs.light);
        let capture = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::Screenshot(_)));
        assert_eq!(
            capture, animations,
            "T should reveal the new theme only when motion is enabled"
        );
        assert_eq!(ctx.theme() == egui::Theme::Light, !animations);
    }
}
