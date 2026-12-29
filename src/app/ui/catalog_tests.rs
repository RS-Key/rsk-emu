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
