// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Prepare the Native sources once for both bundled and user-selected firmware.
use crate::inputs;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use zip::{ZipWriter, write::SimpleFileOptions};

fn manifest(text: &str) -> String {
    let mut doc: toml::Table = toml::from_str(text).unwrap();
    // In the private build tree the selected firmware is beside the worker.
    for (group, section, dir) in [
        ("workspace", "dependencies", "crates"),
        ("patch", "crates-io", "third_party"),
    ] {
        for (name, spec) in doc
            .get_mut(group)
            .unwrap()
            .get_mut(section)
            .unwrap()
            .as_table_mut()
            .unwrap()
        {
            let item = spec.as_table_mut().unwrap();
            if item.get("git").and_then(toml::Value::as_str)
                == Some("https://github.com/TheMaxMur/RS-Key")
            {
                item.remove("git");
                item.remove("rev");
                item.insert("path".into(), format!("../{dir}/{name}").into());
            }
        }
    }
    toml::to_string(&doc).unwrap()
}

fn lockfile(text: &str) -> String {
    let mut doc: toml::Table = toml::from_str(text).unwrap();
    for package in doc.get_mut("package").unwrap().as_array_mut().unwrap() {
        let row = package.as_table_mut().unwrap();
        if row
            .get("source")
            .and_then(toml::Value::as_str)
            .is_some_and(|s| s.starts_with("git+https://github.com/TheMaxMur/RS-Key?rev="))
        {
            row.remove("source");
        }
    }
    toml::to_string(&doc).unwrap()
}

pub fn pack(repo: &Path, path: &Path) -> io::Result<()> {
    let mut zip = ZipWriter::new(fs::File::create(path)?);
    for (file, convert) in [
        ("Cargo.toml", manifest as fn(&str) -> String),
        ("Cargo.lock", lockfile),
    ] {
        let input = repo.join(file);
        println!("cargo:rerun-if-changed={}", input.display());
        zip.start_file(format!("worker/{file}"), SimpleFileOptions::default())?;
        zip.write_all(convert(&fs::read_to_string(input)?).as_bytes())?;
    }
    for file in [
        "native",
        "src",
        "firmware.rs",
        "chip/Cargo.toml",
        "chip/src/surface.rs",
    ] {
        println!("cargo:rerun-if-changed={}", repo.join(file).display());
        inputs::add(repo, Path::new(file), &mut zip, "worker/")?;
    }
    zip.finish()?.sync_all()
}
