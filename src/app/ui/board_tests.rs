// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn inertia_preserves_flick_distance_and_stops_on_lock_or_stall() {
    let spin = || Board {
        spin: vec2(16., -8.),
        rotating: true,
        ..Default::default()
    };
    let mut slow = spin();
    let mut fast = spin();
    for _ in 0..60 {
        slow.coast(1. / 60.);
        fast.coast(1. / 120.);
        fast.coast(1. / 120.);
    }
    assert!((slow.angles - fast.angles).length() < 0.0001);
    assert!(slow.angles.x > 3. && slow.spin.length() < 0.5);
    slow.lock();
    assert!(!slow.coast(0.01));
    assert!(!fast.coast(0.5));
    let mut free = spin();
    for _ in 0..180 {
        free.coast(1. / 60.);
    }
    assert_eq!(free.spin, Vec2::ZERO);
}

#[test]
fn all_models_render_front_side_and_rear_without_sending_input() {
    for kind in [Kind::Display, Kind::One, Kind::Pico] {
        let model = Model::get(kind);
        let front = model.render([196, 236], Vec2::ZERO, None);
        for angle in [vec2(0.82, 0.44), vec2(std::f32::consts::PI, 0.)] {
            let view = model.render([196, 236], angle, None);
            assert!(view.pixels.iter().filter(|p| p.a() != 0).count() > 1500);
            assert_ne!(view.pixels, front.pixels);
        }
    }
}

#[test]
fn copper_contacts_reflect_the_light_as_the_board_turns() {
    for (kind, height, point) in [
        (Kind::Pico, 43., [-3.6, 16., 1.26]),
        (Kind::One, 36., [-3.52, 13., 1.08]),
    ] {
        let model = Model::get(kind);
        let sample = |angle: f32| {
            let frame = model.render([400, 640], vec2(angle, 0.), None);
            let scale = 640. * 0.94 / height;
            let [x, y, z] = point;
            let col = 200. + scale * (angle.cos() * x + angle.sin() * z);
            let row = 320. - scale * y;
            let p = frame[(col.round() as usize, row.round() as usize)];
            assert!(
                p.r() > p.g() && p.g() > p.b() && p.a() == 255,
                "{height} mm pad {p:?}"
            );
            p.g()
        };
        let readings = [-0.38, -0.22, 0., 0.22, 0.38].map(sample);
        assert!(
            readings.iter().max().unwrap() - readings.iter().min().unwrap() >= 24,
            "{height} mm contact has a fixed highlight: {readings:?}"
        );
    }
}

#[test]
fn turning_the_lcd_never_relights_the_live_frame() {
    let model = Model::get(Kind::Display);
    let color = Color32::from_rgb(39, 180, 94);
    let panel = egui::ColorImage::filled([240, 320], color);
    for angle in [Vec2::ZERO, vec2(0.7, -0.43)] {
        let view = model.render([420, 540], angle, Some(&panel));
        assert_eq!(view[(210, 270)], color);
    }
}

#[test]
fn the_unlit_display_keeps_the_blue_pcb_visible() {
    let model = Model::get(Kind::Display);
    let rear = model.render([420, 540], vec2(std::f32::consts::PI, 0.), None);
    // Bare solder mask between the ribbon connector and the Waveshare mark.
    for y in 105..115 {
        for x in 238..254 {
            let p = rear[(x, y)];
            assert!(p.b() > p.g() && p.g() > p.r(), "PCB at ({x}, {y}): {p:?}");
        }
    }
}

#[test]
fn the_lcd_frame_stays_on_the_front_glass() {
    let model = Model::get(Kind::Display);
    let color = Color32::MAGENTA;
    let panel = egui::ColorImage::filled([240, 320], color);
    let render = |angle| model.render([420, 540], angle, Some(&panel));
    let back = std::f32::consts::PI;
    for angle in [
        vec2(back, 0.),
        vec2(back + 0.18, 0.15),
        vec2(back - 0.45, -0.3),
        vec2(91_f32.to_radians(), 84_f32.to_radians()),
    ] {
        let view = render(angle);
        let leaks = view.pixels.iter().filter(|&&p| p == color).count();
        assert_eq!(leaks, 0, "LCD pixels visible on the back at {angle:?}");
    }

    // Seen almost edge-on, the glass is to the right of the rear connectors.
    let side = render(vec2(1.5, 0.));
    assert!(side.pixels.contains(&color));
    for row in side.pixels.chunks_exact(side.width()) {
        assert!(!row[..side.width() / 2].contains(&color));
    }
}

#[test]
fn locking_restores_the_original_front_and_input_for_every_model() {
    let ctx = egui::Context::default();
    configure(&ctx);
    for kind in [Kind::One, Kind::Pico, Kind::Display] {
        let mut d = Device::new("test.sock".into());
        d.status = json!({"process":true,"panel":kind==Kind::Display});
        d.board.pico = Some(kind == Kind::Pico);
        let front = Model::get(kind).texture(&ctx, false).board;
        let draw = |d: &mut Device, key: Option<egui::Key>| {
            let frame = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(520., 640.))),
                    focused: true,
                    events: key
                        .into_iter()
                        .flat_map(|key| {
                            [true, false].map(|pressed| egui::Event::Key {
                                key,
                                pressed,
                                physical_key: None,
                                repeat: false,
                                modifiers: Default::default(),
                            })
                        })
                        .collect(),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        show(ui, d, ui.max_rect(), Preferences::default(), true);
                    });
                },
            );
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Mesh(m) if m.texture_id==front.id()))
        };
        assert!(draw(&mut d, None));
        assert!(!draw(&mut d, Some(egui::Key::R)));
        d.board.angles = vec2(0.7, -0.43);
        d.board.spin = vec2(1., 0.2);
        d.board.changed();
        assert!(!draw(&mut d, None));
        assert!(!d.board.accepts_input() && d.board.render.is_some());
        assert!(draw(&mut d, Some(egui::Key::Escape)));
        assert!(d.board.accepts_input() && d.board.render.is_none());
        assert_eq!(d.board.angles, Vec2::ZERO);
        assert_eq!(d.board.spin, Vec2::ZERO);
        assert!(!d.busy());
    }
}

#[test]
fn one_rear_exposes_ground_and_gpio_25_through_17() {
    let rear = Model::get(Kind::One).render([532, 1008], vec2(std::f32::consts::PI, 0.), None);
    // Sample inside the pad column. Ignore isolated gold pixels at the edges.
    let gold = |y| {
        let pixel = rear[(403, y)];
        pixel.r() > pixel.g() && pixel.g() > pixel.b() && pixel.g() > 100
    };
    let pads = (1..rear.height() - 12)
        .filter(|&y| !gold(y - 1) && (y..y + 12).all(gold))
        .count();
    assert_eq!(pads, 10);
}

#[test]
fn outside_hits_and_stale_releases_do_not_send_a_command() {
    let ctx = egui::Context::default();
    let mut device = Device::new("test.sock".into());
    device.status =
        json!({"session":"a","process":true,"actions":["press"],"attachment":1,"request":"q"});
    let tex = egui::ColorImage::filled([240, 320], Color32::WHITE);
    device.screen = Some(ctx.load_texture("panel", tex, Default::default()));
    let draw = |p: Pos2, pressed: bool, d: &mut Device| {
        let _ = ctx.run(
            egui::RawInput {
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(p),
                    egui::Event::PointerButton {
                        pos: p,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    panel(
                        ui,
                        d,
                        Rect::from_min_size(egui::pos2(40., 40.), vec2(240., 320.)),
                    );
                });
            },
        );
    };
    let p = egui::pos2(150., 150.);
    assert!(device.can("press"));
    draw(p, false, &mut device);
    for p in [
        egui::pos2(39., 200.),
        egui::pos2(281., 200.),
        egui::pos2(135., 39.),
        egui::pos2(135., 361.),
    ] {
        draw(p, true, &mut device);
        assert!(device.contact.is_none());
        draw(p, false, &mut device);
    }
    draw(p, true, &mut device);
    assert!(device.contact.is_some());
    assert!(
        device.busy(),
        "pointer down must deliver contact before release"
    );
    device.contact = None;
    draw(p, false, &mut device);
    assert!(device.contact.is_none());
}

#[test]
fn led_preview_uses_the_selected_board_and_keeps_input_locked() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut d = Device::new("test.sock".into());
    d.status = json!({"session":"a","process":true,"actions":["button"]});
    for pico in [false, true] {
        d.board.pico = Some(pico);
        d.board.edit_led();
        assert!(!d.can("button"));
        let draw = |d: &mut Device| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(940., 660.))),
                    ..Default::default()
                },
                |ctx| led_dialog(ctx, d, !pico),
            )
        };
        for _ in 0..3 {
            draw(&mut d);
        }
        let frame = draw(&mut d);
        for name in [face(false, pico).1, "Brightness", "Effect", "Done", "Touch"] {
            assert!(frame.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==name&&s.clip_rect.contains(t.pos))),"{name}");
        }
        assert!(!d.busy());
        d.board.lock();
        assert!(d.can("button"));
    }
}

#[test]
fn plated_holes_do_not_alternate_between_substrate_and_gold() {
    // At a shallow angle the wall of each via is wide enough to inspect.
    let model = Model::get(Kind::One);
    for angle in [0.61, 0.62, 0.63] {
        let view = model.render([640, 760], vec2(angle, 0.), None);
        let mut specks = 0;
        for row in view.pixels.as_chunks::<640>().0 {
            for group in row.windows(3) {
                let gold = |c: Color32| c.r() > 150 && c.b() < 125;
                let mid = group[1];
                if gold(group[0]) && gold(group[2]) && mid.r() < 125 && mid.a() == 255 {
                    specks += 1;
                }
            }
        }
        assert!(
            specks < 12,
            "{specks} single-pixel gaps in the plating at {angle}"
        );
    }
}
