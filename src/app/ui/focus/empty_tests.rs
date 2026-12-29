// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn frame(
    ctx: &egui::Context,
    desk: &mut Desktop,
    time: f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(940., 660.))),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    if matches!(desk.page, Page::New) {
                        desk.draft
                            .show(ui, ui.max_rect(), &desk.doctor, desk.prefs.pico);
                    } else {
                        desk.empty_focus(ui, ui.max_rect());
                    }
                });
        },
    )
}

#[test]
fn the_board_highlight_follows_the_latest_choice_and_respects_reduced_motion() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        let mut draw = |kind, time, animations| {
            desk.preview = Some(kind);
            desk.prefs.light = light;
            desk.prefs.animations = animations;
            desk.prefs.apply(&ctx);
            let frame = frame(&ctx, &mut desk, time, vec![]);
            frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill == palette(!light, PICK) => {
                        Some(r.rect.center().y)
                    }
                    _ => None,
                })
                .expect("one selected board")
        };
        let first = draw(Kind::One, 0., false);
        assert_eq!(draw(Kind::Display, 0.1, true), first);
        let moving = draw(Kind::Display, 0.14, true);
        let reversed = draw(Kind::One, 0.14, true);
        assert_eq!(moving, reversed);
        assert!(draw(Kind::One, 0.2, true) < moving);
        let second = draw(Kind::Pico, 0.21, false);
        assert!(first < moving && moving < second);
        assert_eq!(draw(Kind::Pico, 0.25, true), second);
        let last = draw(Kind::Display, 0.3, false);
        assert!(last > second);
        draw(Kind::One, 0.32, true);
        assert_eq!(draw(Kind::One, 0.6, true), first);
    }
}

#[test]
fn a_click_selects_the_new_preview_before_the_highlight_arrives() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.prefs.apply(&ctx);
    let pos = egui::pos2(720., 348.);
    let pointer = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&ctx, &mut desk, 0., vec![egui::Event::PointerMoved(pos)]);
    frame(&ctx, &mut desk, 0.01, vec![pointer(true)]);
    let click = frame(&ctx, &mut desk, 0.02, vec![pointer(false)]);
    assert!(desk.preview == Some(Kind::Pico));
    let preview = |frame: egui::FullOutput| {
        let mut images = frame.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.calc_bounds().height() > 300. => {
                Some((m.texture_id, m.vertices[0].color.a()))
            }
            _ => None,
        });
        let image = images.next().expect("board preview");
        assert!(images.next().is_none(), "overlapping board previews");
        image
    };
    let (id, alpha) = preview(click);
    assert!(alpha > 0 && alpha < 255);
    assert_eq!(preview(frame(&ctx, &mut desk, 0.32, vec![])), (id, 255));
    assert!(desk.devices.is_empty());
}

#[test]
fn dragging_the_large_preview_turns_only_the_artwork_until_double_click() {
    use egui::{Event::PointerMoved, pos2};

    for (kind, form, start) in [
        (Kind::Display, false, pos2(250., 330.)),
        (Kind::One, false, pos2(35., 340.)),
        (Kind::Pico, false, pos2(250., 340.)),
        (Kind::Display, true, pos2(210., 320.)),
    ] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        desk.prefs.animations = false;
        desk.prefs.apply(&ctx);
        desk.preview = Some(kind);
        if form {
            desk.draft = form::Draft::for_board(desk.prefs, kind);
            desk.page = Page::New;
        }
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let draw = |desk: &mut Desktop, time, events| {
            let frame = frame(&ctx, desk, time, events);
            let id = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) if m.calc_bounds().height() > 300. => Some(m.texture_id),
                    _ => None,
                })
                .expect("large preview");
            let redrawn = frame.textures_delta.set.iter().any(|(tex, _)| *tex == id);
            (id, redrawn)
        };
        let front = draw(&mut desk, 0., vec![PointerMoved(start)]).0;
        draw(&mut desk, 0.02, vec![button(start, true)]);
        let end = start + vec2(85., -15.);
        let turned = draw(&mut desk, 0.06, vec![PointerMoved(end)]).0;
        assert_ne!(turned, front, "drag left the preview facing forward");
        draw(&mut desk, 0.08, vec![button(end, false)]);
        assert_eq!(draw(&mut desk, 0.4, vec![]), (turned, false));
        for time in [0.5, 0.6] {
            draw(&mut desk, time, vec![button(end, true)]);
            draw(&mut desk, time + 0.01, vec![button(end, false)]);
        }
        assert_eq!(draw(&mut desk, 0.8, vec![]).0, front);
        assert!(desk.preview == Some(kind));
        if !form {
            draw(&mut desk, 0.9, vec![button(end, true)]);
            let again = draw(&mut desk, 1., vec![PointerMoved(start)]).0;
            assert_ne!(again, front);
            draw(&mut desk, 1.1, vec![button(start, false)]);
            desk.preview = Some(if kind == Kind::One {
                Kind::Pico
            } else {
                Kind::One
            });
            draw(&mut desk, 1.2, vec![]);
            desk.preview = Some(kind);
            assert_eq!(draw(&mut desk, 1.3, vec![]).0, front);
        }
        assert!(desk.devices.is_empty() && !desk.draft.busy());
    }
}
