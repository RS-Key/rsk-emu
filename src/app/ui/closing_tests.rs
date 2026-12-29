// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

use egui::{Event, Key, Pos2, ViewportEvent, ViewportId};

fn desktop(ctx: &Context, compact: bool) -> Desktop {
    configure(ctx);
    let mut desk = Desktop::default();
    desk.prefs.animations = false;
    desk.prefs.apply(ctx);
    desk.select("first.sock".into());
    let d = desk.devices.get_mut(Path::new("first.sock")).unwrap();
    d.board.only = compact;
    d.status = json!({"name":"first","session":"abc","attachment":7,"process":true,"panel":false,"actions":["restore","stop"]});
    desk
}

fn frame(
    desk: &mut Desktop,
    ctx: &Context,
    close: bool,
    events: Vec<Event>,
) -> (Vec<ViewportCommand>, BTreeMap<String, Rect>) {
    let size = if desk.devices.values().any(|d| d.board.only) {
        vec2(208., 280.)
    } else {
        MIN_WINDOW
    };
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let mut input = egui::RawInput {
        screen_rect: Some(screen),
        focused: true,
        events,
        ..Default::default()
    };
    if close {
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .events
            .push(ViewportEvent::Close);
    }
    let mut out = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| desk.show(ui));
    });
    let text = out
        .shapes
        .into_iter()
        .filter_map(|s| {
            let egui::Shape::Text(t) = s.shape else {
                return None;
            };
            let r = Rect::from_min_size(t.pos, t.galley.size());
            (s.clip_rect.contains_rect(r) && screen.contains_rect(r))
                .then(|| (t.galley.text().to_owned(), r))
        })
        .collect();
    (
        out.viewport_output
            .remove(&ViewportId::ROOT)
            .unwrap()
            .commands,
        text,
    )
}

fn click(pos: Pos2) -> Vec<Event> {
    let mut events = vec![Event::PointerMoved(pos)];
    events.extend([true, false].map(|pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }));
    events
}

#[test]
fn closing_the_window_with_a_temporary_key_requires_a_choice_in_both_views() {
    for compact in [true, false] {
        for light in [false, true] {
            let ctx = Context::default();
            let mut desk = desktop(&ctx, compact);
            desk.prefs.light = light;
            desk.prefs.apply(&ctx);
            frame(&mut desk, &ctx, false, vec![]);
            assert!(
                frame(&mut desk, &ctx, true, vec![])
                    .0
                    .contains(&ViewportCommand::CancelClose),
                "temporary key left running without a choice"
            );
            let (_, dialog) = frame(&mut desk, &ctx, false, vec![]);
            for name in [
                "Temporary key",
                "first",
                "Keep in background",
                "Stop and delete",
                "Cancel",
            ] {
                assert!(
                    dialog.contains_key(name),
                    "missing {name} in {:?}",
                    dialog.keys()
                );
            }
            frame(
                &mut desk,
                &ctx,
                false,
                vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
            assert!(!desk.closing.active());
            assert_eq!(desk.devices[Path::new("first.sock")].board.only, compact);
            frame(&mut desk, &ctx, true, vec![]);
            let (_, dialog) = frame(&mut desk, &ctx, false, vec![]);
            let (commands, _) = frame(
                &mut desk,
                &ctx,
                false,
                click(dialog["Keep in background"].center()),
            );
            assert!(commands.contains(&ViewportCommand::Close));
            assert!(
                !frame(&mut desk, &ctx, true, vec![])
                    .0
                    .contains(&ViewportCommand::CancelClose)
            );
            assert!(desk.devices[Path::new("first.sock")].active());
        }
    }
}

#[test]
fn one_choice_covers_only_the_running_temporary_sessions() {
    let ctx = Context::default();
    let mut desk = desktop(&ctx, true);
    for (name, status) in [
        (
            "other",
            json!({"process":true,"session":"second","attachment":2,"build":{"origin":"profile"}}),
        ),
        (
            "saved",
            json!({"process":true,"device_id":"id","build":{"origin":"snapshot"}}),
        ),
        (
            "external",
            json!({"process":true,"build":{"origin":"snapshot"}}),
        ),
        ("gone", json!({"process":false,"actions":["restore"]})),
    ] {
        let mut d = Device::new(name.into());
        d.status = status;
        desk.devices.insert(d.path.clone(), d);
    }
    frame(&mut desk, &ctx, true, vec![]);
    let (_, dialog) = frame(&mut desk, &ctx, false, vec![]);
    assert!(
        dialog.contains_key("Stop and delete all") && dialog.contains_key("2 temporary keys"),
        "{:?}",
        dialog.keys()
    );
    let Exit::Confirm(keys) = &desk.closing else {
        panic!("missing close prompt")
    };
    assert_eq!(keys.len(), 2);
    assert_eq!(
        keys[0].request,
        json!({"action":"stop","session":"abc","attachment":7})
    );
    assert_eq!(
        keys[1].request,
        json!({"action":"stop","session":"second","attachment":2})
    );
    frame(&mut desk, &ctx, false, click(dialog["Cancel"].center()));
    desk.devices.retain(|_, d| !d.temporary());
    assert!(
        !frame(&mut desk, &ctx, true, vec![])
            .0
            .contains(&ViewportCommand::CancelClose)
    );
    assert!(!desk.closing.active());
}

#[cfg(unix)]
#[test]
fn stop_waits_for_the_confirmed_owner_and_keeps_the_window_on_a_stale_reply() {
    use std::io::{BufRead, Write};
    use std::os::unix::net::UnixListener;
    for stale in [false, true] {
        let ctx = Context::default();
        let mut desk = desktop(&ctx, true);
        let dir = store::temporary().tempdir().unwrap();
        let endpoint = dir.path().join("k");
        let socket = UnixListener::bind(&endpoint).unwrap();
        let d = desk.devices.get_mut(Path::new("first.sock")).unwrap();
        d.path = endpoint.clone();
        frame(&mut desk, &ctx, true, vec![]);
        let (_, dialog) = frame(&mut desk, &ctx, false, vec![]);
        let (commands, _) = frame(
            &mut desk,
            &ctx,
            false,
            click(dialog["Stop and delete"].center()),
        );
        assert!(!commands.contains(&ViewportCommand::Close));
        assert!(matches!(desk.closing, Exit::Stopping(_)));
        socket.set_nonblocking(true).unwrap();
        let start = Instant::now();
        let (mut client, _) = loop {
            match socket.accept() {
                Ok(pair) => break pair,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(3) =>
                {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("missing stop request: {e}"),
            }
        };
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut line = String::new();
        BufReader::new(&client).read_line(&mut line).unwrap();
        let q: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(q["session"], "abc");
        assert_eq!(q["attachment"], 7);
        assert_eq!(q["action"], "stop");
        let result = if stale {
            json!({"v":1,"id":1,"error":{"code":"stale","message":"key changed"}})
        } else {
            json!({"v":1,"id":1,"result":{"process":false}})
        };
        writeln!(client, "{result}").unwrap();
        drop(client);
        if !stale {
            assert!(
                frame(&mut desk, &ctx, true, vec![])
                    .0
                    .contains(&ViewportCommand::CancelClose)
            );
            std::fs::remove_file(endpoint).unwrap();
        }
        let start = Instant::now();
        loop {
            let (commands, _) = frame(&mut desk, &ctx, false, vec![]);
            if !matches!(desk.closing, Exit::Stopping(_)) {
                assert_eq!(commands.contains(&ViewportCommand::Close), !stale);
                assert_eq!(matches!(desk.closing, Exit::Failed(_)), stale);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn closing_during_discovery_includes_keys_that_have_not_answered_yet() {
    for running in [true, false] {
        let ctx = Context::default();
        let mut desk = desktop(&ctx, false);
        if !running {
            desk.devices.clear();
        }
        desk.scan = Some(Job::spawn(&ctx, || {
            Ok(sidebar::Discovery {
                paths: vec![],
                saved: Ok(json!([])),
                updates: Ok(Default::default()),
            })
        }));
        let (commands, _) = frame(&mut desk, &ctx, true, vec![]);
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(
            !matches!(desk.closing, Exit::Confirm(_)),
            "incomplete key list"
        );
        desk.scan.take().unwrap().wait();
        let path = PathBuf::from("late.sock");
        desk.devices.insert(path.clone(), Device::new(path.clone()));
        let (commands, _) = frame(&mut desk, &ctx, false, vec![]);
        assert!(!commands.contains(&ViewportCommand::Close));
        assert!(!matches!(desk.closing, Exit::Confirm(_)));
        desk.devices.get_mut(&path).unwrap().status = json!({
            "process":running,"session":"second","attachment":1,"actions":["restore"]
        });
        let (commands, _) = frame(&mut desk, &ctx, false, vec![]);
        assert_eq!(commands.contains(&ViewportCommand::Close), !running);
        if running {
            let (_, dialog) = frame(&mut desk, &ctx, false, vec![]);
            assert!(dialog.contains_key("2 temporary keys") && dialog.contains_key("late"));
        }
    }
}
