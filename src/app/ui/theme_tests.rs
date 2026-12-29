// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::super::{Desktop, configure};
use super::*;
use egui::{Event, Theme};

fn input(time: f64, events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        time: Some(time),
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1024., 768.))),
        events,
        ..Default::default()
    }
}

fn reply(reveal: &Reveal) -> Event {
    Event::Screenshot {
        viewport_id: egui::ViewportId::ROOT,
        user_data: reveal.pending.as_ref().unwrap().token.clone(),
        image: egui::ColorImage::filled([1024, 768], Color32::BLACK).into(),
    }
}

#[test]
fn theme_click_reveals_from_the_button_and_releases_the_frame() {
    let ctx = Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.prefs.apply(&ctx);
    let pos = std::cell::Cell::new(Pos2::ZERO);
    let mut shell = |ctx: &Context| {
        desk.theme.frame(ctx, desk.prefs);
        egui::CentralPanel::default().show(ctx, |ui| {
            desk.shell(ui);
            pos.set(
                ctx.read_response(ui.id().with("theme"))
                    .unwrap()
                    .rect
                    .center(),
            );
        });
    };
    let _ = ctx.run(input(0., vec![]), &mut shell);
    let center = pos.get();
    let click = |pressed| Event::PointerButton {
        pos: center,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = ctx.run(
        input(
            0.1,
            vec![Event::PointerMoved(center), click(true), click(false)],
        ),
        shell,
    );
    assert!(desk.prefs.light);
    assert_eq!(desk.theme.pending.as_ref().unwrap().origin, center);
    let response = reply(&desk.theme);
    let mut run =
        |time, events| ctx.run(input(time, events), |ctx| desk.theme.frame(ctx, desk.prefs));
    run(0.11, vec![]);
    assert_eq!(ctx.theme(), Theme::Dark);
    let start = run(0.12, vec![response]);
    assert_eq!(ctx.theme(), Theme::Light);
    assert!(!start.shapes.is_empty());
    let mid = run(0.235, vec![]);
    let egui::Shape::Mesh(mesh) = &mid.shapes[0].shape else {
        panic!("missing circular mask")
    };
    assert!(mesh.is_valid());
    let radius = center.distance(Pos2::ZERO) * 0.64412;
    for vertex in &mesh.vertices {
        if vertex.color == Color32::TRANSPARENT {
            assert!((vertex.pos.distance(center) - radius).abs() < 0.1);
        }
        let restored = vertex.uv.to_vec2() * egui::vec2(1024., 768.);
        assert!((vertex.pos.to_vec2() - restored).length() < 0.001);
    }
    assert_eq!(run(0.579, vec![]).shapes.len(), 1);
    let end = run(0.581, vec![]);
    assert!(end.shapes.is_empty());
    assert!(end.textures_delta.free.contains(&mesh.texture_id));
}

#[test]
fn theme_retargets_and_discards_stale_or_missing_frames() {
    let ctx = Context::default();
    let mut reveal = Reveal::default();
    let dark = Preferences::default();
    let light = Preferences {
        light: true,
        ..dark
    };
    dark.apply(&ctx);
    let origin = egui::pos2(800., 740.);
    let _ = ctx.run(input(0., vec![]), |ctx| reveal.switch(ctx, light, origin));
    let stale = reply(&reveal);
    let _ = ctx.run(input(0.01, vec![]), |ctx| {
        reveal.frame(ctx, light);
        reveal.switch(ctx, dark, origin);
    });
    let _ = ctx.run(input(0.02, vec![stale.clone()]), |ctx| {
        reveal.frame(ctx, dark);
        assert!(reveal.cover.is_none());
        assert_eq!(ctx.theme(), Theme::Dark);
        reveal.switch(ctx, light, origin);
    });
    let _ = ctx.run(input(0.03, vec![stale]), |ctx| reveal.frame(ctx, light));
    assert_eq!(ctx.theme(), Theme::Dark);
    let _ = ctx.run(input(0.04, vec![]), |ctx| reveal.frame(ctx, light));
    assert_eq!(ctx.theme(), Theme::Light);
    assert!(reveal.cover.is_none() && reveal.pending.is_none());
}

#[test]
fn theme_cover_stops_on_resize_or_when_motion_is_disabled() {
    for resize in [true, false] {
        let ctx = Context::default();
        let mut reveal = Reveal::default();
        let mut prefs = Preferences {
            light: true,
            ..Default::default()
        };
        let _ = ctx.run(input(0., vec![]), |ctx| {
            reveal.switch(ctx, prefs, ctx.screen_rect().center())
        });
        let _ = ctx.run(input(0.02, vec![reply(&reveal)]), |ctx| {
            reveal.frame(ctx, prefs)
        });
        assert!(reveal.cover.is_some());
        let mut next = input(0.04, vec![]);
        if resize {
            next.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(940., 660.)));
        } else {
            prefs.animations = false;
        }
        let frame = ctx.run(next, |ctx| reveal.frame(ctx, prefs));
        assert!(frame.shapes.is_empty() && reveal.cover.is_none());
        assert_eq!(ctx.theme(), Theme::Light);
    }
}
