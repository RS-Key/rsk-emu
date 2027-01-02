// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

fn positions(width: f32, height: f32, names: [&str; 2]) -> [(Rect, Rect); 2] {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut client = Client {
        pane: Pane::Edit,
        ..Client::default()
    };
    client.draft.family(Family::WebAuthn);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height));
    let frame = || egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let draw = |client: &mut Client, ctx: &egui::Context| {
        client.modal(
            ctx,
            Path::new("temporary"),
            &serde_json::json!({"host": false}),
            "sample",
        );
    };
    for _ in 0..3 {
        let _ = ctx.run(frame(), |ctx| draw(&mut client, ctx));
    }
    let output = ctx.run(frame(), |ctx| draw(&mut client, ctx));
    names.map(|name| {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    let r = Rect::from_min_size(t.pos, t.galley.size());
                    Some((r, s.clip_rect.intersect(screen)))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {name} at {width} x {height}"))
    })
}

#[test]
fn webauthn_actions_stay_visible_outside_the_form() {
    for (width, height) in [
        (320., 740.),
        (390., 844.),
        (736., 414.),
        (800., 720.),
        (1440., 900.),
    ] {
        let [(send, b), (cancel, a)] = positions(width, height, ["Send", "Cancel"]);
        assert!(
            a.contains_rect(cancel) && b.contains_rect(send),
            "{width} x {height}"
        );
        assert!(cancel.right() < send.left());
        assert_eq!(cancel.center().y, send.center().y);
    }
}

#[test]
fn webauthn_pairs_stack_on_small_screens() {
    for width in [320., 390., 800., 1440.] {
        let [(preset, _), (origin, _)] = positions(width, 844., ["Preset", "Test origin"]);
        if width < 400. {
            assert_eq!(preset.left(), origin.left());
            assert!(preset.bottom() < origin.top());
        } else {
            assert_eq!(preset.top(), origin.top());
            assert!(preset.right() < origin.left());
        }
    }
}
