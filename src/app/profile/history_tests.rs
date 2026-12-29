// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[test]
fn profile_comparison_ignores_formatting_reordering_and_explicit_defaults() -> Result<()> {
    let first = fields(&parse(
        "version = 1\n[build]\nfeatures=['strict-up','display']\n[management]\nenabled=['fido','piv']",
    )?);
    let next = fields(&parse(
        "version=1\n[build]\nboard='default'\nfeatures=['display','strict-up']\n[usb]\nvidpid='RSKey'\ninterfaces=['otp','ccid','fido']\n[management]\nenabled=['piv','fido']",
    )?);
    assert_eq!(first, next);
    Ok(())
}

#[test]
fn profile_comparison_keeps_neither_credentials_nor_literal_digests() -> Result<()> {
    let text = "version=1\n[identity]\nchip_id='0123456789abcdef'\n[usb]\nserial='private-serial'\n[fido]\npin='test-pin'\nalways_uv=true\n[piv]\npuk={secret='private-ref'}\n[otp]\nslot1='0123456789abcdef0123456789abcdef01234567'\n";
    let p = fields(&parse(text)?);
    let serialized = p.to_string();
    for secret in [
        "0123456789abcdef",
        "test-pin",
        "private-ref",
        "private-serial",
        &private_id("test-pin"),
    ] {
        assert!(!serialized.contains(secret));
    }
    assert_eq!(p["always_uv"], true);
    assert_eq!(p, fields(&parse(&text.replace("test-pin", "new-pin"))?));
    assert_ne!(p, fields(&parse(&text.replace("private-ref", "next-ref"))?));
    Ok(())
}

#[test]
fn profile_comparison_follows_edits_by_id_across_sessions_and_generations() -> Result<()> {
    const CHILD: &str = "RSK_TEST_PROFILE_HISTORY";
    let Some(test_root) = std::env::var_os(CHILD) else {
        let home = store::temporary().tempdir()?;
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact","app::profile::history::tests::profile_comparison_follows_edits_by_id_across_sessions_and_generations"])
            .env(CHILD, home.path()).env("RSK_EMU_HOME",home.path().join("lib")).status()?;
        ensure!(status.success(), "profile discovery failed");
        return Ok(());
    };
    assert_eq!(library::root()?, Path::new(&test_root).join("lib"));
    let initial = "version=1\n";
    let edited = "version=1\n[usb]\ninterfaces=['fido']";
    let profile = library::Catalog::open()?.save_profile("office", initial, None)?;
    let from_name = |name: &str| -> Result<Origin> {
        let mut key = ui::defaults();
        key.profile = Some(format!("@{name}").into());
        load_input(&key)?.1.context("missing profile")
    };
    let session = id()?;
    let temp = store::temporary()
        .prefix(store::disposable::BASE)
        .tempdir_in(store::disposable::root()?)?;
    from_name("office")?.save(temp.path(), &session)?;
    let device = id()?;
    let generation = id()?;
    let dir = library::root()?.join("devices").join(&device);
    store::private(&dir)?;
    let set_generation = |g: &str| {
        fs::write(
            dir.join("entry.json"),
            json!({"id":device, "name":"demo", "format":1, "kind":"devices", "generation":g})
                .to_string(),
        )
    };
    set_generation(&generation)?;
    from_name(&profile)?.save(&dir, &generation)?;
    let edit = |name: &str, text: &str, old: &str, old_text: &str| {
        library::Catalog::open()?.save_profile(name, text, Some((&profile, old, old_text)))
    };
    edit("renamed", initial, "office", initial)?;
    assert!(updates()?.is_empty());
    edit("renamed", edited, "renamed", initial)?;
    let changes = updates()?;
    assert_eq!(changes.len(), 2);
    for id in [&session, &device] {
        assert_eq!(changes[id].name, "renamed");
        assert_eq!(
            changes[id].original["interfaces"],
            json!(["fido", "ccid", "otp"])
        );
        assert_eq!(changes[id].current["interfaces"], json!(["fido"]));
    }
    edit("renamed", initial, "renamed", edited)?;
    assert!(updates()?.is_empty());
    edit("renamed", edited, "renamed", initial)?;
    let new_session = id()?;
    let other = store::temporary()
        .prefix(store::disposable::BASE)
        .tempdir_in(store::disposable::root()?)?;
    from_name("renamed")?.save(other.path(), &new_session)?;
    assert!(!updates()?.contains_key(&new_session));
    drop(temp);
    assert!(!updates()?.contains_key(&session));
    set_generation(&id()?)?;
    assert!(!updates()?.contains_key(&device));
    set_generation(&generation)?;
    assert!(updates()?.contains_key(&device));
    library::Catalog::open()?.remove_entry(library::Kind::Profile, &profile)?;
    library::Catalog::open()?.save_profile("renamed", edited, None)?;
    assert!(updates()?.is_empty());
    Ok(())
}
