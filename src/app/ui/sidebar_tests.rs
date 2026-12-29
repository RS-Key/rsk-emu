// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn restores_the_same_saved_id_after_a_rename_without_starting_it() {
    let dir = store::temporary().tempdir().unwrap();
    remember(dir.path(), ID).unwrap();
    let mut desk = Desktop {
        resume: previous(dir.path()),
        ..Default::default()
    };
    desk.update_saved(json!([{"id":ID,"name":"renamed"}]));
    assert_eq!(desk.selected_id(), Some(ID));
    assert!(matches!(desk.page, Page::Focus));
    assert!(desk.devices.is_empty());

    let mut replaced = Desktop {
        resume: previous(dir.path()),
        ..Default::default()
    };
    replaced.update_saved(json!([{"id":"different","name":"renamed"}]));
    assert!(matches!(replaced.page, Page::Focus));
    assert!(replaced.selected_id().is_none());
    assert!(remember(dir.path(), "renamed").is_err());
    assert_eq!(previous(dir.path()).as_deref(), Some(ID));
}

#[test]
fn live_session_is_matched_by_device_id_not_display_name() {
    let mut desk = Desktop::default();
    let path = PathBuf::from("device.sock");
    desk.select(path.clone());
    desk.devices.get_mut(&path).unwrap().status = json!({"name":"same","process":true});
    assert!(desk.live(ID).is_none());
    desk.devices.get_mut(&path).unwrap().status["device_id"] = json!(ID);
    assert_eq!(desk.live(ID).unwrap().path, path);
    desk.devices.get_mut(&path).unwrap().status["process"] = json!(false);
    assert!(desk.live(ID).is_none());
}

fn frame(desk: &mut Desktop, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    frame_at(desk, ctx, events, None)
}

fn frame_at(
    desk: &mut Desktop,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    time: Option<f64>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            time,
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, MIN_WINDOW)),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    desk.shell(ui);
                });
        },
    )
}

fn center(frame: &egui::FullOutput, name: &str) -> egui::Pos2 {
    frame
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                let r = Rect::from_min_size(t.pos, t.galley.size());
                s.clip_rect.contains_rect(r).then_some(r.center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing visible sidebar entry: {name}"))
}

fn click_at(pos: egui::Pos2) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(pos)];
    events.extend([true, false].map(|pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }));
    events
}

#[test]
fn sidebar_keeps_its_rows_and_shows_the_current_destination() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        desk.prefs.light = light;
        desk.prefs.animations = false;
        desk.prefs.apply(&ctx);
        let path = PathBuf::from("demo");
        desk.select(path.clone());
        desk.devices.get_mut(&path).unwrap().status =
            json!({"process":true,"name":"demo","actions":["restore"]});
        desk.switch_view(View::Workbench);
        let rows = |f: &egui::FullOutput| {
            ["Key settings", "Events", "Tests", "Recordings", "Library"].map(|name| center(f, name))
        };
        let board = frame(&mut desk, &ctx, vec![]);
        let [settings, events, tests, recordings, library] = rows(&board);
        frame(&mut desk, &ctx, click_at(library));
        assert!(matches!(desk.page, Page::Library));
        let catalog = frame(&mut desk, &ctx, vec![]);
        assert_eq!(rows(&catalog), rows(&board));

        let painted = |f: &egui::FullOutput, pos, color| {
            f.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect.contains(pos) && r.fill == palette(!light, color))
            })
        };
        assert!(painted(&catalog, library, PICK));
        let hover = frame(&mut desk, &ctx, vec![egui::Event::PointerMoved(tests)]);
        assert!(painted(&hover, library, PICK));
        assert!(painted(&hover, tests, RAISED));
        frame(&mut desk, &ctx, click_at(recordings));
        assert!(matches!(desk.page, Page::Recordings(_)) && desk.opening.is_none());
        let list = frame(&mut desk, &ctx, vec![]);
        assert!(painted(&list, recordings, PICK) && !painted(&list, library, PICK));
        frame(&mut desk, &ctx, click_at(events));
        assert!(desk.current(&path) && desk.devices[&path].tab == Tab::Events);
        let stream = frame(&mut desk, &ctx, vec![]);
        assert!(painted(&stream, events, PICK) && !painted(&stream, recordings, PICK));
        frame(&mut desk, &ctx, click_at(tests));
        assert!(desk.current(&path) && desk.devices[&path].tab == Tab::Tests);
        let tab = frame(&mut desk, &ctx, vec![]);
        assert!(painted(&tab, tests, PICK) && !painted(&tab, library, PICK));
        frame(&mut desk, &ctx, click_at(library));
        frame(&mut desk, &ctx, click_at(settings));
        assert!(desk.current(&path) && desk.devices[&path].tab == Tab::Settings);
        let page = frame(&mut desk, &ctx, vec![]);
        assert!(painted(&page, settings, PICK) && !painted(&page, tests, PICK));
    }
}

#[test]
fn sidebar_keeps_key_actions_disabled_until_a_key_runs() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.switch_view(View::Workbench);
    let idle = frame(&mut desk, &ctx, vec![]);
    for name in ["Key settings", "Events", "Tests"] {
        frame(&mut desk, &ctx, click_at(center(&idle, name)));
        assert!(matches!(desk.page, Page::Workbench) && desk.devices.is_empty());
    }
    frame(&mut desk, &ctx, click_at(center(&idle, "Library")));
    assert!(matches!(desk.page, Page::Library));
    frame(&mut desk, &ctx, click_at(center(&idle, "Recordings")));
    assert!(matches!(desk.page, Page::Recordings(_)) && desk.opening.is_none());
}

#[test]
fn library_tools_name_and_open_the_last_running_key_even_with_a_long_list() {
    for (name, tab) in [
        ("Tests", Tab::Tests),
        ("Events", Tab::Events),
        ("Key settings", Tab::Settings),
    ] {
        let ctx = egui::Context::default();
        configure(&ctx);
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let mut desk = Desktop::default();
        for name in ["alpha", "beta", "gamma", "delta", "omega"] {
            desk.select(name.into());
            desk.devices.get_mut(Path::new(name)).unwrap().status =
                json!({"process":true,"name":name,"actions":["restore"]});
        }
        desk.update_saved(json!([{"id":ID,"name":"stopped"}]));
        desk.library.focus(ID.into());
        desk.page = Page::Library;
        desk.report = Some(Default::default());
        let last = Path::new("omega");
        let catalog = frame(&mut desk, &ctx, vec![]);
        center(&catalog, "Recorded session");
        let pos = center(&catalog, name);
        frame(&mut desk, &ctx, vec![egui::Event::PointerMoved(pos)]);
        let hover = frame(&mut desk, &ctx, vec![]);
        center(&hover, &format!("{name} · omega"));
        frame(&mut desk, &ctx, click_at(pos));
        assert!(desk.current(last) && desk.prefs.view == View::Workbench);
        assert!(desk.devices[last].tab == tab);
    }
}

#[test]
fn choosing_a_live_key_in_library_keeps_workbench_visible() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.select("demo".into());
    desk.devices.get_mut(Path::new("demo")).unwrap().status = json!({"process":true,"name":"demo"});
    desk.page = Page::Library;
    let catalog = frame(&mut desk, &ctx, vec![]);
    frame(&mut desk, &ctx, click_at(center(&catalog, "demo")));
    assert!(desk.current(Path::new("demo")));
    let key = frame(&mut desk, &ctx, vec![]);
    assert_eq!(center(&key, "Library"), center(&catalog, "Library"));
}

fn indicator(frame: &egui::FullOutput, light: bool) -> Rect {
    let mut highlights = frame.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == palette(!light, PICK) && r.rect.left() < 100. => {
            Some(r.rect)
        }
        _ => None,
    });
    let selected = highlights.next().expect("sidebar selection");
    assert!(highlights.next().is_none(), "multiple sidebar highlights");
    selected
}

#[test]
fn sidebar_slides_between_keys_and_sections_and_retargets_in_flight() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut desk = Desktop::default();
        desk.prefs.light = light;
        desk.prefs.apply(&ctx);
        for name in ["alpha", "beta"] {
            desk.select(name.into());
            desk.devices.get_mut(Path::new(name)).unwrap().status =
                json!({"process":true,"name":name,"actions":["restore"]});
        }
        desk.switch_view(View::Workbench);
        let draw = |desk: &mut Desktop, time| frame_at(desk, &ctx, vec![], Some(time));
        let position = |desk: &mut Desktop, time| indicator(&draw(desk, time), light);
        let first = draw(&mut desk, 0.);
        let beta = indicator(&first, light);
        let library = center(&first, "Library");
        let tests = center(&first, "Tests");
        desk.select("alpha".into());
        assert_eq!(position(&mut desk, 0.1), beta, "key selection jumped");
        let moving = position(&mut desk, 0.14);
        let alpha = position(&mut desk, 0.4);
        assert!(alpha.top() < moving.top() && moving.top() < beta.top());
        desk.open_section(Section::Library);
        assert_eq!(position(&mut desk, 0.5), alpha);
        let mid = draw(&mut desk, 0.6);
        assert_eq!(center(&mid, "Library"), library);
        let highlight = indicator(&mid, light);
        assert!(highlight.top() > alpha.top() && highlight.center().y < library.y);
        assert!(highlight.height() < alpha.height());
        desk.open_section(Section::Tests);
        assert_eq!(position(&mut desk, 0.6), highlight);
        let tab = position(&mut desk, 0.9);
        assert!((tab.center().y - tests.y).abs() < 1.);
        assert!(tab.height() < highlight.height());
        desk.open_section(Section::Library);
        assert_eq!(position(&mut desk, 1.), tab);
        let moving = position(&mut desk, 1.05);
        assert!(moving.top() > tab.top() && moving.center().y < library.y);
        desk.prefs.animations = false;
        desk.prefs.apply(&ctx);
        assert!((position(&mut desk, 1.06).center().y - library.y).abs() < 1.);
        desk.select("beta".into());
        assert_eq!(position(&mut desk, 1.07), beta);
    }
}

#[test]
fn clicking_the_key_moves_the_highlight_back_from_library() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.prefs.apply(&ctx);
    desk.select("demo".into());
    desk.devices.get_mut(Path::new("demo")).unwrap().status = json!({"process":true,"name":"demo"});
    desk.page = Page::Library;
    let library = frame_at(&mut desk, &ctx, vec![], Some(0.));
    let pos = center(&library, "demo");
    let start = indicator(&library, false);
    let click = frame_at(&mut desk, &ctx, click_at(pos), Some(0.1));
    assert!(desk.current(Path::new("demo")));
    assert_eq!(indicator(&click, false), start);
    let mid = indicator(&frame_at(&mut desk, &ctx, vec![], Some(0.15)), false);
    assert!(pos.y < mid.center().y && mid.center().y < start.center().y);
    let done = frame_at(&mut desk, &ctx, vec![], Some(0.4));
    assert!(indicator(&done, false).contains(pos));
    desk.update_saved(json!([{"id":ID,"name":"saved"}]));
    let shifted = frame_at(&mut desk, &ctx, vec![], Some(0.41));
    assert!(indicator(&shifted, false).contains(center(&shifted, "demo")));
}

#[test]
fn selecting_a_key_from_the_sidebar_opens_its_board_after_inspecting_events() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop::default();
    desk.switch_view(View::Workbench);
    for name in ["alpha", "beta"] {
        desk.select(name.into());
        desk.devices.get_mut(Path::new(name)).unwrap().status = json!({"process":true,"name":name});
    }
    desk.open_section(Section::Events);
    let events = frame(&mut desk, &ctx, vec![]);
    frame(&mut desk, &ctx, click_at(center(&events, "alpha")));
    assert!(desk.current(Path::new("alpha")) && desk.section().is_none());
    let board = frame(&mut desk, &ctx, vec![]);
    frame(&mut desk, &ctx, click_at(center(&board, "beta")));
    assert!(desk.current(Path::new("beta")) && desk.section().is_none());
}
