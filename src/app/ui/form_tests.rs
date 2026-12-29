// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn validate_name_paths_and_presence_before_launch() {
    let mut draft = Draft::default();
    let default = draft.plan().unwrap();
    assert!(!default.auto && default.free_button && !default.export_only);
    assert!(!defaults().free_button, "CLI start must still opt in");
    draft.key.free_button = false;
    assert!(!draft.plan().unwrap().free_button);
    assert_eq!(default.target.name.as_deref(), Some("default"));
    draft.name = "../invalid".into();
    assert!(draft.plan().is_err());
    draft.name = "desk-a".into();
    draft.secrets = "secrets.toml".into();
    assert!(draft.plan().is_err());
    draft.profile = "profile.toml".into();
    draft.restore = "copy".into();
    assert!(draft.plan().is_err());
    draft.restore.clear();
    draft.key.auto = true;
    draft.key.free_button = true;
    draft.key.wait_pcsc = true;
    draft.preview = Some(editor::Preview {
        label: String::new(),
        display: true,
        card: false,
        summary: String::new(),
    });
    let display = draft.plan().unwrap();
    assert!(!display.auto && !display.free_button && !display.wait_pcsc);
    draft.preview = None;
    draft.key.export_only = true;
    let other = draft.plan().unwrap();
    assert!(other.auto && !other.free_button && !other.wait_pcsc);
    assert!(draft.key.wait_pcsc && draft.key.free_button);
}

#[test]
fn preview_selection_keeps_the_board_and_the_desktop_defaults() {
    for (kind, _, _) in board::CHOICES {
        let prefs = Preferences {
            keep: true,
            picoem: true,
            ..Default::default()
        };
        let draft = Draft::for_board(prefs, kind);
        assert!(draft.persistent && draft.key.backend == Backend::Picoem);
        assert_eq!(draft.pico, Some(kind == board::Kind::Pico));
        assert_eq!(draft.display(), kind == board::Kind::Display);
        assert_eq!(
            draft.plan().unwrap().free_button,
            kind != board::Kind::Display
        );
    }
}

#[test]
fn changing_sources_invalidates_an_explicit_build() {
    let mut draft = Draft::default();
    for file in [File::Restore, File::Profile, File::Source, File::Store] {
        draft.build_id = "previous".into();
        draft.details = json!({"ok":true});
        draft.changed(file);
        assert!(draft.build_id.is_empty() && draft.details.is_null());
    }
}

#[test]
fn start_reports_a_build_failure_before_launching_the_owner() -> Result<()> {
    let dir = store::temporary().tempdir()?;
    std::fs::write(dir.path().join("sources"), b"occupied")?;
    let mut key = defaults();
    key.cache = Some(dir.path().to_owned());
    key.features = Some("advertise-pqc,composite-pqc".into());
    key.offline = true;
    key.export_only = true;
    assert!(profile::resolve(&key).is_err());
    let progress = std::cell::RefCell::new(Vec::new());
    let error = finish(key, false, true, |active| {
        progress.borrow_mut().push(active)
    })
    .err()
    .context("launch should stop at the unreadable sources directory")?;
    assert_eq!(*progress.borrow(), [true, false]);
    assert_eq!(error.to_string(), "Could not unpack bundled device sources");
    Ok(())
}

#[test]
fn desktop_never_substitutes_a_missing_build_or_revision() -> Result<()> {
    let dir = store::temporary().tempdir()?;
    let mut key = defaults();
    key.cache = Some(dir.path().join("cache"));
    key.features = Some("strict-up".into());
    key.offline = true;
    let id = "a".repeat(64);
    key.build_id = Some(id.clone());
    profile::prepare_desktop(&mut key, &|| panic!("replaced exact build"))?;
    assert_eq!(key.build_id.as_ref(), Some(&id));
    assert!(profile::resolve(&key).is_err());

    key.build_id = None;
    let profile = dir.path().join("revision.toml");
    std::fs::write(&profile, "version = 1\n[build]\nrevision = \"dev\"\n")?;
    key.profile = Some(profile);
    assert!(profile::prepare_desktop(&mut key, &|| panic!("built a remote revision")).is_err());
    assert!(key.build_id.is_none());
    Ok(())
}

#[test]
#[ignore = "compiles a Native worker from the bundled sources using the offline Cargo cache"]
fn create_builds_a_missing_profile_and_reuses_it() -> Result<()> {
    const CHILD: &str = "RSK_TEST_DESKTOP_CREATE";
    if std::env::var_os(CHILD).is_none() {
        let home = store::temporary().tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--ignored",
                "--exact",
                "app::ui::form::tests::create_builds_a_missing_profile_and_reuses_it",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("RSK_EMU_HOME", home.path())
            .status()?;
        assert!(status.success());
        return Ok(());
    }

    let dir = store::temporary().tempdir()?;
    let profile = dir.path().join("custom.toml");
    std::fs::write(
        &profile,
        "version = 1\n[build]\nfeatures = [\"advertise-pqc\", \"composite-pqc\"]\n",
    )?;
    let mut draft = Draft {
        profile: profile.display().to_string(),
        ..Draft::default()
    };
    draft.key.offline = true;
    draft.key.cache = Some(dir.path().join("cache"));
    draft.key.export_only = true;
    let builds = std::cell::Cell::new(0);
    for name in ["first", "second"] {
        draft.name = name.into();
        let key = draft.plan()?;
        let result = finish(key, true, false, |active| {
            if active {
                builds.set(builds.get() + 1);
            }
        })?;
        assert!(matches!(result, Completion::Created(_)));
        assert_eq!(builds.get(), 1);
    }
    Ok(())
}

#[test]
fn unavailable_usb_uses_export_only_without_changing_the_users_choice() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut draft = Draft::default();
    draft.key.wait_pcsc = true;
    for (available, pane) in [
        (true, Pane::Device),
        (false, Pane::Device),
        (false, Pane::Input),
        (true, Pane::Input),
    ] {
        draft.pane = pane;
        let frame = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(940., 660.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    draft.show(ui, ui.max_rect(), &json!({"host":available}), false);
                });
            },
        );
        let plan = draft.plan().unwrap();
        assert_eq!(plan.export_only, !available);
        assert_eq!(plan.wait_pcsc, available);
        assert!(!draft.key.export_only && draft.key.wait_pcsc);
        assert_eq!(
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if t.galley.text().contains("Export only  ·  USB/IP client unavailable"))),
            !available
        );
        if pane == Pane::Input {
            let has = |label| {
                frame
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label))
            };
            assert!(has("Export only (USB/IP)"));
            assert_eq!(has("Wait for PC/SC"), available);
        }
    }
}

#[test]
fn missing_usb_client_does_not_override_explicit_transports() {
    let absent = json!({"host":false});
    let mut key = defaults();
    assert!(!connection::requires_export(&key, &Value::Null));
    assert!(connection::requires_export(&key, &absent));
    key.usbredir = Some("qemu.sock".into());
    assert!(!connection::requires_export(&key, &absent));
    key.usbredir = None;
    key.sudo_usbip = true;
    assert!(!connection::requires_export(&key, &absent));
}

#[test]
fn desktop_resolves_gestures_for_profiles_and_snapshots_without_a_preview() -> Result<()> {
    for (profile, button) in [("builtin/touchscreen", false), ("builtin/fido-only", true)] {
        let draft = Draft::from_profile(profile, "test");
        let mut key = draft.plan()?;
        profile::apply_desktop_input(&mut key)?;
        assert_eq!(key.free_button, button);
    }
    let dir = store::temporary().tempdir()?;
    std::fs::write(dir.path().join(".rs-key-lab"), b"")?;
    for (board, button) in [(profile::DISPLAY, false), ("default", true)] {
        std::fs::write(
            dir.path().join("manifest.json"),
            json!({"board":board}).to_string(),
        )?;
        let mut key = Draft::default().plan()?;
        key.restore = Some(dir.path().to_owned());
        profile::apply_desktop_input(&mut key)?;
        assert_eq!(key.free_button, button);
    }
    Ok(())
}
