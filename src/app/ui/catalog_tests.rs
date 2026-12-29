// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn preview_shows_only_public_setup_and_follows_the_profile_into_the_form() {
    let dir = store::temporary().tempdir().unwrap();
    let file = dir.path().join("test.toml");
    std::fs::write(&file,format!("version = 1\n[build]\nboard = '{}'\n[usb]\ninterfaces = ['fido','ccid']\n[device]\npin = {{secret='private-ref'}}\n[fido]\npin = '003399'\n",profile::DISPLAY)).unwrap();
    let setup = editor::Editor::load(Some(&file)).unwrap().setup();
    let ctx = egui::Context::default();
    configure(&ctx);
    let id = "1123456789abcdef0123456789abcdef";
    let mut library = Browser::fixture(json!([[],[],[{"name":"lab","id":id}]]));
    library.browse(Kind::Profile);
    library.select(id.into());
    library.setup = Some(Ok(setup));
    let out = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            library.show(ui, Preferences::default());
        });
    });
    let text = out
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for label in ["Touch", "FIDO", "CCID", "Configure new key"] {
        assert!(text.iter().any(|t| t == label), "missing {label}");
    }
    for hidden in ["003399", "private-ref", id, "OTP"] {
        assert!(!text.iter().any(|t| t.contains(hidden)));
    }
    library.apply(&ctx, Choice::Configure);
    let mut draft = library.draft.take().unwrap();
    let out = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            draft.show(ui, ui.max_rect(), &Value::Null, false);
        });
    });
    assert!(out.shapes.iter().any(
        |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("USB fido, ccid"))
    ));
}

#[test]
fn switching_profiles_drops_the_old_preview_and_its_pending_reply() {
    let ctx = egui::Context::default();
    let mut library = Browser::fixture(json!([[], [], []]));
    library.browse(Kind::Profile);
    library.select("first".into());
    library.setup = Some(Ok(editor::Editor::load(None).unwrap().setup()));
    library.loading = Some(Job::spawn(&ctx, || Ok(editor::Editor::load(None)?.setup())));
    library.apply(&ctx, Choice::Toggle("second".into()));
    assert!(library.setup.is_none() && library.loading.is_none());
}

#[test]
fn temporary_copy_prepares_an_edited_profile() -> Result<()> {
    // Keep both the library and the default build cache private to this process.
    const CHILD: &str = "RSK_TEST_LIBRARY_START";
    let Some(root) = std::env::var_os(CHILD) else {
        let home = store::temporary().tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "app::ui::catalog::tests::temporary_copy_prepares_an_edited_profile",
                "--nocapture",
            ])
            .env(CHILD, home.path())
            .env("RSK_EMU_HOME", home.path().join("library"))
            .env("XDG_CACHE_HOME", home.path())
            .status()?;
        assert!(status.success());
        return Ok(());
    };
    assert_eq!(library::root()?, Path::new(&root).join("library"));
    assert_eq!(std::env::var_os("XDG_CACHE_HOME").as_ref(), Some(&root));

    let original = "version = 1\n";
    let edited =
        "version = 1\n[build]\nfeatures = ['advertise-pqc', 'composite-pqc', 'preview-sign']\n";
    let id = {
        let catalog = Catalog::open()?;
        let id = catalog.save_profile("trial", original, None)?;
        catalog.save_profile("trial", edited, Some((&id, "trial", original)))?
    };
    // Stop at source preparation, before running Cargo or starting an owner.
    let cache = PathBuf::from(root).join("rsk-emu");
    store::private(&cache)?;
    std::fs::write(cache.join("sources"), b"occupied")?;
    let ctx = egui::Context::default();
    let mut browser = Browser::fixture(json!([[],[],[{"name":"trial","id":id}]]));
    browser.browse(Kind::Profile);
    browser.select(id);
    browser.apply(&ctx, Choice::Submit(Action::Start));
    let until = Instant::now() + Duration::from_secs(10);
    while browser.job.is_some() {
        assert!(Instant::now() < until);
        assert!(browser.poll(&ctx).is_none());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(browser.building.message().is_none());
    let (message, color) = browser.notice.context("missing build failure")?;
    assert_eq!(color, BAD);
    assert!(
        message.starts_with("Could not unpack bundled device sources"),
        "{message}"
    );
    Ok(())
}

#[test]
fn build_progress_stays_readable_while_library_actions_are_disabled() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let mut browser = Browser::fixture(json!([[], [], []]));
    browser.browse(Kind::Profile);
    let (tx, rx) = std::sync::mpsc::channel();
    browser.job = Some(Job::spawn(&ctx, move || Ok(rx.recv()?)));
    browser.notice = Some(("Starting key…".into(), SUB));
    browser.building.reporter(&ctx)(true);
    for light in [false, true] {
        let prefs = Preferences {
            light,
            animations: !light,
            ..Default::default()
        };
        prefs.apply(&ctx);
        let frame = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                browser.show(ui, prefs);
            });
        });
        let opacity = |label: &str| {
            frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t.fallback_color.a()),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(opacity(browser.building.message().unwrap()), 255);
        assert!(opacity("New profile") < 255);
    }
    tx.send((Action::Start, Value::Null)).unwrap();
}
