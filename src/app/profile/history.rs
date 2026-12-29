// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use std::collections::BTreeMap;

const FILE: &str = "profile.json";
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(serde::Serialize, Deserialize)]
pub(in crate::app) struct Origin {
    profile: String,
    fields: Value,
}

#[derive(serde::Serialize, Deserialize)]
struct Link {
    key: String,
    #[serde(flatten)]
    origin: Origin,
}

pub(in crate::app) struct Update {
    pub name: String,
    pub original: Value,
    pub current: Value,
}

fn private_id(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn fields(p: &Profile) -> Value {
    let mut features = p.build.features.clone().unwrap_or_default();
    features.sort_unstable();
    features.dedup();
    let mut apps = p
        .management
        .as_ref()
        .map(|m| m["enabled"].clone())
        .unwrap_or_default();
    if let Some(list) = apps.as_array_mut() {
        list.sort_unstable_by(|a, b| a.as_str().cmp(&b.as_str()));
        list.dedup();
    }
    let mut data = json!({
        "board": p.build.board.as_deref().unwrap_or("default"),
        "revision": p.build.revision,
        "features": features,
        "interfaces": (["fido","ccid","otp"].into_iter().filter(|s| p.usb.has(s)).collect::<Vec<_>>()),
        "usb": p.usb.vidpid.as_deref().unwrap_or(if p.usb.vid.is_some() {"custom"} else {"RSKey"}),
        "vid": p.usb.vid, "pid": p.usb.pid,
        "manufacturer": p.usb.manufacturer, "product": p.usb.product,
        "serial": p.usb.serial.as_deref().map(private_id),
        "chip_id": p.identity.chip_id.as_deref().map(|s| private_id(&s.to_ascii_lowercase())),
        "timeout": p.presence.as_ref().map(|x| x.timeout),
        "enabled": apps,
        "brightness": p.led.as_ref().and_then(|v| v.get("brightness")),
        "always_uv": p.fido.as_ref().and_then(|v| v.get("always_uv")),
        "min_pin_length": p.fido.as_ref().and_then(|v| v.get("min_pin_length")),
    });
    // Record reference changes without storing the reference name. Never
    // fingerprint a PIN or another literal, including in imported profiles.
    for (app, table) in [
        ("device", &p.device),
        ("fido", &p.fido),
        ("piv", &p.piv),
        ("openpgp", &p.openpgp),
        ("oath", &p.oath),
        ("otp", &p.otp),
    ] {
        if let Some(table) = table.as_ref().and_then(Value::as_object) {
            for (field, value) in table {
                if value.is_string() || value.is_object() {
                    data[app][field] = value["secret"]
                        .as_str()
                        .map_or(json!(true), |name| json!(private_id(name)));
                }
            }
        }
    }
    data
}

impl Origin {
    pub(super) fn new(profile: String, p: &Profile) -> Self {
        Self {
            profile,
            fields: fields(p),
        }
    }

    // Outside the flash generation. Snapshots, exports and recordings
    // must not carry a local profile ID or private comparison metadata.
    pub(in crate::app) fn save(self, dir: &Path, key: &str) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            &mut file,
            &Link {
                key: key.into(),
                origin: self,
            },
        )?;
        file.persist_noclobber(dir.join(FILE))?;
        Ok(())
    }
}

fn read_local(path: &Path) -> Result<String> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES,
        "invalid profile file"
    );
    Ok(fs::read_to_string(path)?)
}

fn original(dir: &Path) -> Option<Link> {
    // Older entries and copies have no link. Never guess from a key name.
    let text = read_local(&dir.join(FILE)).ok()?;
    let link: Link = serde_json::from_str(&text).ok()?;
    (library::object_id(&link.key)
        && library::object_id(&link.origin.profile)
        && link.origin.fields.is_object())
    .then_some(link)
}

fn current(dir: &Path) -> Result<Value> {
    let text = read_local(&dir.join("profile.toml"))?;
    let p = parse(&text)?;
    let data = fields(&p);
    validate_document(p)?;
    Ok(data)
}

pub(in crate::app) type Updates = BTreeMap<String, Update>;

pub(in crate::app) fn updates() -> Result<Updates> {
    let catalog = library::Catalog::open()?;
    let mut links = BTreeMap::<String, Vec<(String, Value)>>::new();
    let mut add = |key, origin: Origin| {
        links
            .entry(origin.profile)
            .or_default()
            .push((key, origin.fields))
    };
    for device in catalog.entries(library::Kind::Device)? {
        if let Some(link) = original(&device.dir)
            && device.info["generation"] == link.key
            && let Some(id) = device.info["id"].as_str()
        {
            add(id.to_owned(), link.origin);
        }
    }
    for entry in fs::read_dir(store::disposable::root()?)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(store::disposable::BASE)
            && entry.file_type().is_ok_and(|t| t.is_dir())
            && let Some(link) = original(&entry.path())
        {
            add(link.key, link.origin);
        }
    }
    let mut changed = Updates::new();
    if links.is_empty() {
        return Ok(changed);
    }
    let profiles = catalog.entries(library::Kind::Profile)?;
    drop(catalog);
    for entry in profiles {
        let Some(id) = entry.info["id"].as_str() else {
            continue;
        };
        let Some(keys) = links.remove(id) else {
            continue;
        };
        // Invalid or concurrently deleted templates cannot describe an update.
        let Ok(current) = current(&entry.dir) else {
            continue;
        };
        for (key, original) in keys {
            if current != original {
                changed.insert(
                    key,
                    Update {
                        name: entry.name().into(),
                        original,
                        current: current.clone(),
                    },
                );
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
