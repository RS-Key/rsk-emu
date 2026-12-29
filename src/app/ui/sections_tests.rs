// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn draw(
    desk: &mut Desktop,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> BTreeMap<String, Rect> {
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, MIN_WINDOW)),
            focused: true,
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| desk.show(ui));
        },
    );
    output
        .shapes
        .into_iter()
        .filter_map(|s| {
            let egui::Shape::Text(t) = s.shape else {
                return None;
            };
            let r = Rect::from_min_size(t.pos, t.galley.size());
            (r.left() >= 204. && s.clip_rect.contains_rect(r))
                .then(|| (t.galley.text().to_owned(), r))
        })
        .collect()
}

fn press(pos: egui::Pos2) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(pos)];
    events.extend([true, false].map(|pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }));
    events
}

fn escape() -> Vec<egui::Event> {
    [true, false]
        .map(|pressed| egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        })
        .to_vec()
}

fn desktop(ctx: &egui::Context, light: bool) -> Desktop {
    configure(ctx);
    let mut desk = Desktop::default();
    desk.prefs.light = light;
    desk.prefs.animations = false;
    desk.prefs.apply(ctx);
    desk.select("demo".into());
    desk.devices.get_mut(Path::new("demo")).unwrap().status = json!({
        "name":"demo", "panel":false, "process":true, "backend":"native",
        "actions":["restore","record","cycle","bootsel"], "ready":true
    });
    desk.switch_view(View::Workbench);
    desk
}

#[test]
fn sections_align_and_return_to_the_same_board_by_button_or_escape() {
    let dir = store::temporary().tempdir().unwrap();
    for light in [false, true] {
        let ctx = egui::Context::default();
        let mut desk = desktop(&ctx, light);
        let mut back = None;
        for section in Section::ALL {
            for keyboard in [false, true] {
                desk.open_section(section);
                match section {
                    Section::Recordings => {
                        desk.page =
                            Page::Recordings(Box::new(recordings::Browser::fixture(dir.path())))
                    }
                    Section::Library => {
                        desk.library = catalog::Browser::fixture(json!([[], [], []]))
                    }
                    _ => {}
                }
                let page = draw(&mut desk, &ctx, vec![]);
                assert!(ctx.memory(|m| m.top_modal_layer().is_none()));
                let title = page[section.label().0];
                let button = page["Back to board"];
                assert_eq!(
                    *back.get_or_insert((title.min, button)),
                    (title.min, button)
                );
                for name in match section {
                    Section::Settings => ["Board controls", "Configure", "Device & build"],
                    Section::Events => ["Event inspector", "Follow live", "Latest"],
                    Section::Tests => {
                        ["Session recording", "Start recording", "Run reconnect test"]
                    }
                    Section::Recordings => ["Open file…", "Saved recordings", "Refresh"],
                    Section::Library => ["Devices", "Snapshots", "Profiles"],
                } {
                    assert!(
                        page.contains_key(name),
                        "missing {name} in {:?}",
                        page.keys()
                    );
                }
                let events = if keyboard {
                    escape()
                } else {
                    press(button.center())
                };
                draw(&mut desk, &ctx, events);
                assert!(desk.current(Path::new("demo")));
                assert!(desk.devices[Path::new("demo")].tab == Tab::Workspace);
                assert_eq!(desk.prefs.view, View::Workbench);
            }
        }
    }
}

#[test]
fn escape_closes_bootsel_confirmation_before_leaving_settings() {
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, false);
    desk.open_section(Section::Settings);
    let page = draw(&mut desk, &ctx, vec![]);
    draw(&mut desk, &ctx, press(page["Enter BOOTSEL"].center()));
    let path = Path::new("demo");
    assert!(desk.devices[path].confirm.is_some());
    draw(&mut desk, &ctx, vec![]);
    draw(&mut desk, &ctx, escape());
    assert!(desk.devices[path].confirm.is_none());
    assert!(desk.section() == Some(Section::Settings));
    assert!(!desk.devices[path].busy());
}

#[test]
fn a_saved_recording_opens_in_timeline_without_a_key() {
    let dir = store::temporary().tempdir().unwrap();
    let root = dir.path();
    let recording = report::Recording::new(root, "example", &json!({}), "usbip").unwrap();
    recording.finish(true).unwrap();
    std::fs::create_dir(root.join("empty")).unwrap();
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut desk = Desktop {
        page: Page::Recordings(Box::new(recordings::Browser::fixture(root))),
        ..Default::default()
    };
    let page = draw(&mut desk, &ctx, vec![]);
    assert!(page.contains_key("example") && !page.contains_key("empty"));
    assert!(page.contains_key("Back to Workbench"));
    draw(&mut desk, &ctx, press(page["Open in Timeline"].center()));
    let start = Instant::now();
    while desk.report.is_none() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
        draw(&mut desk, &ctx, vec![]);
    }
    assert!(matches!(desk.page, Page::Report));
    assert!(
        desk.report
            .as_ref()
            .is_some_and(|r| r.saved() && r.len() == 2)
    );
    assert!(desk.opening.is_none() && desk.devices.is_empty());
    let mut play = egui::Id::NULL;
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            play = ui.id().with(egui::Id::new("recording")).with("play");
            desk.show(ui);
        });
    });
    assert!(ctx.read_response(play).is_some());
}

#[test]
fn library_selection_keeps_the_running_display_and_its_settings() {
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, true);
    let path = Path::new("demo");
    desk.devices.get_mut(path).unwrap().status["panel"] = json!(true);
    desk.open_section(Section::Library);
    let id = "0123456789abcdef0123456789abcdef";
    desk.library = catalog::Browser::fixture(json!([[{"name":"saved","id":id}],[],[]]));
    let list = draw(&mut desk, &ctx, vec![]);
    draw(&mut desk, &ctx, press(list["saved"].center()));
    let details = draw(&mut desk, &ctx, vec![]);
    assert!(details.contains_key("Save snapshot") && details.contains_key("Start"));
    assert_eq!(desk.library.selected_device(), Some(id));
    desk.open_section(Section::Settings);
    let settings = draw(&mut desk, &ctx, vec![]);
    assert!(desk.current(path) && settings.contains_key("Touchscreen"));
    assert!(!settings.contains_key("Button board") && !settings.contains_key("Board LED"));
    desk.select(path.into());
    assert!(desk.section().is_none());
}

#[test]
fn recording_in_progress_stays_out_of_the_list_and_back_works_without_a_key() {
    let dir = store::temporary().tempdir().unwrap();
    let root = dir.path();
    let recording = report::Recording::new(root, "unfinished", &json!({}), "usbip").unwrap();
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, false);
    desk.devices.get_mut(Path::new("demo")).unwrap().status["record"] = json!(recording.directory);
    desk.page = Page::Recordings(Box::new(recordings::Browser::fixture(root)));
    assert!(!draw(&mut desk, &ctx, vec![]).contains_key("Open in Timeline"));
    recording.finish(true).unwrap();
    desk.devices.clear();
    assert!(!desk.sync_running());
    let saved = draw(&mut desk, &ctx, vec![]);
    assert!(saved.contains_key("Open in Timeline"));
    draw(&mut desk, &ctx, press(saved["Back to Workbench"].center()));
    assert!(matches!(desk.page, Page::Workbench));
}

#[test]
fn events_use_the_sidebar_and_do_not_open_a_second_navigation_bar() {
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, false);
    desk.devices.get_mut(Path::new("demo")).unwrap().tab = Tab::Events;
    let page = draw(&mut desk, &ctx, vec![]);
    assert!(
        !page.contains_key("Board") && !page.contains_key("Tests"),
        "duplicate navigation above the inspector"
    );
    assert!(page.contains_key("Event inspector") && page.contains_key("Back to board"));
}

#[test]
fn library_underline_slides_and_retargets_without_a_jump() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        let mut desk = desktop(&ctx, light);
        desk.page = Page::Library;
        desk.library = catalog::Browser::fixture(json!([[], [], []]));
        let mut frame = |time: f64, click: Option<egui::Pos2>, animations| {
            desk.prefs.animations = animations;
            desk.prefs.apply(&ctx);
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, MIN_WINDOW)),
                    time: Some(time),
                    focused: true,
                    events: click.map(press).unwrap_or_default(),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| desk.show(ui));
                },
            );
            let mut lines = output.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Rect(r)
                    if r.fill == palette(!light, BLUE) && r.rect.height() == 2. =>
                {
                    Some(r.rect)
                }
                _ => None,
            });
            let line = lines.next().expect("selected library tab");
            assert!(lines.next().is_none(), "multiple active underlines");
            let tabs = ["Devices", "Snapshots", "Profiles"].map(|name| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == name && t.pos.y > 140. => {
                            Some(Rect::from_min_size(t.pos, t.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap()
            });
            (line, tabs)
        };
        let (start, [devices, snapshots, profiles]) = frame(0., None, true);
        let _ = frame(0.1, Some(snapshots.center()), true);
        let _ = frame(0.1, None, true);
        let mid = frame(0.16, None, true).0;
        assert!(
            start.left() < mid.left() && mid.left() < snapshots.left(),
            "library underline jumped"
        );
        assert!(start.width() < mid.width() && mid.width() < snapshots.width());
        let _ = frame(0.16, Some(profiles.center()), true);
        assert_eq!(frame(0.16, None, true).0, mid);
        let end = frame(0.45, None, true).0;
        assert!(
            (end.left() - profiles.left()).abs() < 1.
                && (end.width() - profiles.width()).abs() < 1.
        );
        let _ = frame(0.46, Some(devices.center()), false);
        assert_eq!(frame(0.46, None, false).0, start);
    }
}

#[test]
fn build_and_device_details_expand_inside_settings() {
    for (name, field) in [
        ("Device details", "Session"),
        ("Build details", "Emulator version"),
    ] {
        let ctx = egui::Context::default();
        let mut desk = desktop(&ctx, false);
        let d = desk.devices.get_mut(Path::new("demo")).unwrap();
        d.status =
            json!({"process":true,"panel":true,"name":"demo","build":{"build_id":"demo-build"}});
        desk.open_section(Section::Settings);
        let settings = draw(&mut desk, &ctx, vec![]);
        assert!(settings.contains_key("demo-build") && !settings.contains_key(field));
        draw(&mut desk, &ctx, press(settings[name].center()));
        let details = draw(&mut desk, &ctx, vec![]);
        assert!(
            details.contains_key(field),
            "missing {field} in {:?}",
            details.keys()
        );
        assert!(desk.section() == Some(Section::Settings));
    }
}

#[test]
fn library_expands_only_the_chosen_row_and_keeps_actions_with_it() {
    for light in [false, true] {
        let ctx = egui::Context::default();
        let mut desk = desktop(&ctx, light);
        desk.page = Page::Library;
        desk.library = catalog::Browser::fixture(json!([
            [{"name":"alpha","id":"0123456789abcdef0123456789abcdef","backend":"native","board":"default"},
             {"name":"beta","id":"1123456789abcdef0123456789abcdef","backend":"picoem","board":profile::DISPLAY_V2}],
            [{"name":"before","id":"2123456789abcdef0123456789abcdef","source_id":"0123456789abcdef0123456789abcdef","description":"Clean setup"}],
            [{"name":"lab","id":"3123456789abcdef0123456789abcdef"}]
        ]));
        let mut click = |name: &str| {
            let frame = draw(&mut desk, &ctx, vec![]);
            draw(&mut desk, &ctx, press(frame[name].center()));
            draw(&mut desk, &ctx, vec![])
        };
        let open = click("alpha");
        assert!(
            open["Start"].top() < open["beta"].top(),
            "actions must be inside the chosen row"
        );
        assert!(!open.contains_key("Manage selection") && !open.contains_key("Rename"));
        let next = click("beta");
        assert!(next["Start"].top() > next["beta"].bottom());
        assert!(!click("beta").contains_key("Start"));
        click("alpha");
        let filtered = click("Related snapshots");
        assert!(filtered.contains_key("Snapshots of alpha"));
        let snap = click("before");
        assert!(snap.contains_key("Start temporary copy") && snap.contains_key("Clean setup"));
        click("Profiles");
        let profile = click("lab");
        assert!(profile.contains_key("Configure new key") && profile.contains_key("Edit / export"));
        assert!(!profile.contains_key("Selected profile") && !profile.contains_key("File"));
        assert!(!click("lab").contains_key("Configure new key"));
    }
}

#[test]
fn library_confirmation_belongs_to_one_row_and_escape_cancels_the_form() {
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, false);
    desk.page = Page::Library;
    desk.library = catalog::Browser::fixture(json!([
        [{"name":"alpha","id":"0123456789abcdef0123456789abcdef"},
         {"name":"beta","id":"1123456789abcdef0123456789abcdef"}],[],[]
    ]));
    let mut click = |name: &str| {
        let first = draw(&mut desk, &ctx, vec![]);
        let pos = first
            .get(name)
            .unwrap_or_else(|| panic!("missing {name} in {:?}", first.keys()))
            .center();
        draw(&mut desk, &ctx, press(pos));
        draw(&mut desk, &ctx, vec![]);
        draw(&mut desk, &ctx, vec![])
    };
    click("alpha");
    let actions = click("More");
    assert!(actions.contains_key("Export private copy") && actions.contains_key("Rename"));
    let delete = click("Delete");
    assert!(delete.contains_key("Permanently delete alpha from the library."));
    assert!(!delete.contains_key("File"));
    click("Permanently delete alpha from the library.");
    let other = click("beta");
    assert!(!other.contains_key("Cancel") && !other.contains_key("Delete"));
    let save = click("Save snapshot");
    assert!(save.contains_key("Cancel") && save.contains_key("Name"));
    assert!(!save.contains_key("File"));
    draw(&mut desk, &ctx, escape());
    let row = draw(&mut desk, &ctx, vec![]);
    assert!(row.contains_key("Start") && !row.contains_key("Cancel"));
    draw(&mut desk, &ctx, press(row["Import…"].center()));
    let import = draw(&mut desk, &ctx, vec![]);
    assert!(
        import.contains_key("File") && import.contains_key("Name") && !import.contains_key("Start")
    );
    draw(&mut desk, &ctx, press(import["Profiles"].center()));
    let profile = draw(&mut desk, &ctx, vec![]);
    assert!(profile.contains_key("New profile") && !profile.contains_key("File"));
}

fn profile_update() -> profile::history::Update {
    profile::history::Update {
        name: "office".into(),
        original: json!({"interfaces":["fido","ccid"], "timeout":20, "piv":{"pin":"hidden-old"}}),
        current: json!({"interfaces":["fido","ccid","otp"], "timeout":45, "piv":{"pin":"hidden-new"}}),
    }
}

#[test]
fn profile_updated_opens_a_private_comparison_for_the_selected_key() {
    for light in [false, true] {
        for view in [View::Workbench, View::Focus] {
            let ctx = egui::Context::default();
            let mut desk = desktop(&ctx, light);
            desk.switch_view(view);
            let path = Path::new("demo");
            desk.devices.get_mut(path).unwrap().status["session"] = json!("live");
            desk.library.updates.insert("live".into(), profile_update());
            let board = draw(&mut desk, &ctx, vec![]);
            if view == View::Workbench {
                assert!(board.contains_key("office"));
            }
            let button = board["Profile updated"].center();
            assert!(board["View changes"].left() > button.x);
            draw(&mut desk, &ctx, press(button));
            assert!(desk.section() == Some(Section::Settings));
            let settings = draw(&mut desk, &ctx, vec![]);
            for field in [
                "At creation",
                "Current profile",
                "FIDO, CCID",
                "FIDO, CCID, OTP",
                "20 s",
                "45 s",
                "PIV PIN",
                "Changed",
            ] {
                assert!(
                    settings.contains_key(field),
                    "missing {field} in {:?}",
                    settings.keys()
                );
            }
            assert!(settings["45 s"].left() > settings["20 s"].right());
            assert!(!settings.keys().any(|k| k.contains("hidden")));
            desk.switch_view(view);
            desk.devices.get_mut(path).unwrap().status["session"] = json!("another");
            assert!(!draw(&mut desk, &ctx, vec![]).contains_key("Profile updated"));
        }
    }
}

#[test]
fn profile_updated_expands_inside_the_saved_library_row() {
    let ctx = egui::Context::default();
    let mut desk = desktop(&ctx, true);
    desk.page = Page::Library;
    desk.library = catalog::Browser::fixture(json!([
        [{"name":"alpha","id":"saved","board":"default","backend":"native"},
         {"name":"beta","id":"other","board":"default","backend":"native"}],[],[]
    ]));
    desk.library
        .updates
        .insert("saved".into(), profile_update());
    let list = draw(&mut desk, &ctx, vec![]);
    let badge = list["Profile updated"];
    assert_eq!(badge.center().y.round(), list["alpha"].center().y.round());
    draw(&mut desk, &ctx, press(badge.center()));
    let details = draw(&mut desk, &ctx, vec![]);
    assert!(details.contains_key("Current profile") && details.contains_key("At creation"));
    assert!(matches!(desk.page, Page::Library));
    desk.library.updates.clear();
    let unchanged = draw(&mut desk, &ctx, vec![]);
    assert!(!unchanged.contains_key("Profile updated") && !unchanged.contains_key("At creation"));
}
