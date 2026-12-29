// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::{Event, Key, ViewportId};

fn desktop() -> Desktop {
    let mut desk = Desktop::default();
    let path = PathBuf::from("board.sock");
    desk.select(path.clone());
    let d = desk.devices.get_mut(&path).unwrap();
    d.status = json!({"process":true,"session":"one","panel":false});
    d.board.only = true;
    desk
}

fn frame(
    desk: &mut Desktop,
    ctx: &Context,
    rect: Rect,
    events: Vec<Event>,
) -> Vec<ViewportCommand> {
    draw(desk, ctx, rect.size(), Some(rect), events)
}

fn draw(
    desk: &mut Desktop,
    ctx: &Context,
    size: Vec2,
    outer: Option<Rect>,
    events: Vec<Event>,
) -> Vec<ViewportCommand> {
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
    viewport.outer_rect = outer;
    viewport.inner_rect = outer.map(|r| r.translate(vec2(0., 28.)));
    ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| desk.show(ui));
    })
    .viewport_output
    .remove(&ViewportId::ROOT)
    .unwrap()
    .commands
}

fn pin(rect: Rect) -> Vec<Event> {
    click_at(egui::pos2(rect.width() - 60., 28.))
}

fn click_at(pos: Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![Event::PointerMoved(pos), button(true), button(false)]
}

fn escape() -> Vec<Event> {
    vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        repeat: false,
        pressed: true,
        modifiers: Default::default(),
    }]
}

#[test]
fn board_only_reopens_at_the_last_size_and_position_and_remembers_unpinning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("settings");
    let full = Rect::from_min_size(egui::pos2(16., 21.), vec2(1180., 720.));
    let compact = Rect::from_min_size(egui::pos2(-427., 94.), vec2(352., 608.));
    let mut desk = desktop();
    let ctx = Context::default();
    configure(&ctx);
    frame(&mut desk, &ctx, full, vec![]);
    frame(&mut desk, &ctx, full, vec![]);
    assert!(desk.prefs.board_only == Placement::default());
    let previous = desk.prefs;
    frame(&mut desk, &ctx, compact, vec![]);
    desk.persist_settings(&ctx, previous);
    assert!(desk.save_after.is_some());
    frame(&mut desk, &ctx, compact, pin(compact));
    let exit = frame(&mut desk, &ctx, compact, escape());
    assert!(exit.contains(&ViewportCommand::WindowLevel(WindowLevel::Normal)));
    assert!(exit.contains(&ViewportCommand::InnerSize(full.size())));
    assert!(exit.contains(&ViewportCommand::OuterPosition(full.min)));
    desk.prefs.save(&root).unwrap();

    let mut reopened = desktop();
    reopened.prefs = Preferences::load(&root).unwrap();
    let ctx = Context::default();
    configure(&ctx);
    let next = frame(&mut reopened, &ctx, full, vec![]);
    assert!(
        next.contains(&ViewportCommand::InnerSize(compact.size())),
        "lost the compact window size"
    );
    assert!(
        next.contains(&ViewportCommand::OuterPosition(compact.min)),
        "lost the monitor to the left"
    );
    assert!(next.contains(&ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop)));
    frame(&mut reopened, &ctx, compact, vec![]);
    frame(&mut reopened, &ctx, compact, pin(compact));
    frame(&mut reopened, &ctx, compact, escape());
    reopened.prefs.save(&root).unwrap();
    let mut unpinned = desktop();
    unpinned.prefs = Preferences::load(&root).unwrap();
    let next = frame(&mut unpinned, &ctx, full, vec![]);
    assert!(next.contains(&ViewportCommand::InnerSize(compact.size())));
    assert!(!next.contains(&ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop)));
}

#[test]
fn board_only_moving_an_auto_sized_board_keeps_the_next_board_auto_sized() {
    let mut desk = desktop();
    let ctx = Context::default();
    configure(&ctx);
    let full = Rect::from_min_size(Pos2::ZERO, vec2(1280., 768.));
    frame(&mut desk, &ctx, full, vec![]);
    let size = desk.expanded.as_ref().unwrap().compact_size;
    let moved = Rect::from_min_size(egui::pos2(740., 45.), size);
    frame(&mut desk, &ctx, moved, vec![]);
    frame(&mut desk, &ctx, moved, escape());
    assert_eq!(desk.prefs.board_only.size, None);
    assert_eq!(desk.prefs.board_only.position, Some([740, 45]));
}

#[test]
fn board_only_without_window_coordinates_only_changes_the_size() {
    let mut desk = desktop();
    let ctx = Context::default();
    configure(&ctx);
    let mut saved = Placement {
        position: Some([27, 38]),
        pinned: true,
        size: Some([258, 540]),
    };
    desk.prefs.board_only = saved;
    let enter = draw(&mut desk, &ctx, vec2(1280., 768.), None, vec![]);
    assert!(enter.contains(&ViewportCommand::InnerSize(vec2(258., 540.))));
    let resized = Rect::from_min_size(Pos2::ZERO, vec2(330., 560.));
    draw(&mut desk, &ctx, resized.size(), None, vec![]);
    let click = draw(&mut desk, &ctx, resized.size(), None, pin(resized));
    let exit = draw(&mut desk, &ctx, resized.size(), None, escape());
    for commands in [enter, click, exit] {
        assert!(!commands.iter().any(|c| matches!(
            c,
            ViewportCommand::OuterPosition(_) | ViewportCommand::WindowLevel(_)
        )));
    }
    saved.size = Some([330, 560]);
    assert!(desk.prefs.board_only == saved);
}

#[test]
fn board_only_shows_only_current_button_requests_and_accepts_both_answers() {
    for answer in ["Press BOOT", "Deny"] {
        let ctx = Context::default();
        configure(&ctx);
        let mut desk = desktop();
        let path = desk.last.clone().unwrap();
        let draw = |desk: &mut Desktop, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, MIN_SIZE)),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| desk.show(ui));
            })
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t)
                    if matches!(
                        t.galley.text(),
                        "Press BOOT" | "Deny" | "Click BOOT" | "Hold"
                    ) =>
                {
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    assert!(
                        !t.galley.elided && s.clip_rect.contains_rect(rect),
                        "clipped {:?}",
                        t.galley.text()
                    );
                    Some((t.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect::<BTreeMap<_, _>>()
        };
        let d = desk.devices.get_mut(&path).unwrap();
        d.status["actions"] = json!(["touch", "deny", "button", "restore"]);
        d.prompt = json!({"request":"q","kind":"presence","actions":["touch","deny"]});
        assert!(draw(&mut desk, vec![]).is_empty());
        let d = desk.devices.get_mut(&path).unwrap();
        d.status["waiting"] = json!(true);
        d.status["request"] = json!("next");
        assert!(draw(&mut desk, vec![]).is_empty());
        let d = desk.devices.get_mut(&path).unwrap();
        d.status["request"] = json!("q");
        d.status["panel"] = json!(true);
        assert!(draw(&mut desk, vec![]).is_empty());
        let d = desk.devices.get_mut(&path).unwrap();
        d.status["panel"] = json!(false);
        d.status["bootloader"] = json!(true);
        assert!(draw(&mut desk, vec![]).is_empty());
        desk.devices.get_mut(&path).unwrap().status["bootloader"] = json!(false);
        let controls = draw(&mut desk, vec![]);
        assert_eq!(controls.len(), 2, "missing compact actions");
        assert!(controls["Press BOOT"].right() < controls["Deny"].left());
        draw(&mut desk, click_at(controls[answer].center()));
        assert!(desk.devices[&path].busy(), "no action from {answer}");
    }
}

#[test]
fn the_last_key_disappearing_restores_the_full_window_even_with_saved_placement() {
    let ctx = Context::default();
    configure(&ctx);
    let mut desk = desktop();
    let full = Rect::from_min_size(egui::pos2(16., 21.), vec2(1180., 720.));
    let compact = Rect::from_min_size(egui::pos2(48., 48.), MIN_SIZE);
    frame(&mut desk, &ctx, full, vec![]);
    frame(&mut desk, &ctx, compact, vec![]);
    frame(&mut desk, &ctx, compact, pin(compact));
    assert!(desk.prefs.board_only.pinned);
    desk.devices.clear();
    assert!(desk.sync_running());
    let result = frame(&mut desk, &ctx, compact, vec![]);
    assert!(result.contains(&ViewportCommand::InnerSize(full.size())));
    assert!(result.contains(&ViewportCommand::MinInnerSize(MIN_WINDOW)));
    assert!(result.contains(&ViewportCommand::WindowLevel(WindowLevel::Normal)));
    let mut reopened = Desktop {
        prefs: desk.prefs,
        ..Desktop::default()
    };
    assert!(reopened.prefs.board_only.pinned);
    assert!(
        !frame(&mut reopened, &ctx, full, vec![])
            .iter()
            .any(|cmd| matches!(
                cmd,
                ViewportCommand::InnerSize(_) | ViewportCommand::WindowLevel(_)
            ))
    );
    assert!(reopened.expanded.is_none());
}
