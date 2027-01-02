// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Prepare the Native sources once for both bundled and user-selected firmware.
use crate::inputs;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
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
                == Some("https://github.com/RS-Key/RS-Key")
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
            .is_some_and(|s| s.starts_with("git+https://github.com/RS-Key/RS-Key?rev="))
        {
            row.remove("source");
        }
    }
    toml::to_string(&doc).unwrap()
}

// Package the same graph Cargo selected for this build, including local overrides.
fn lock_path(repo: &Path) -> io::Result<PathBuf> {
    let Some(config) = std::env::var_os("RSK_EMU_CONFIG") else {
        return Ok(repo.join("Cargo.lock"));
    };
    let config: toml::Table = toml::from_str(&fs::read_to_string(config)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let path = config
        .get("resolver")
        .and_then(|r| r.get("lockfile-path"))
        .and_then(toml::Value::as_str)
        .unwrap_or("Cargo.lock");
    Ok(repo.join(path))
}

pub fn pack(repo: &Path, path: &Path) -> io::Result<()> {
    let mut zip = ZipWriter::new(fs::File::create(path)?);
    for (file, input, convert) in [
        (
            "Cargo.toml",
            repo.join("Cargo.toml"),
            manifest as fn(&str) -> String,
        ),
        ("Cargo.lock", lock_path(repo)?, lockfile),
    ] {
        println!("cargo:rerun-if-changed={}", input.display());
        zip.start_file(format!("worker/{file}"), SimpleFileOptions::default())?;
        zip.write_all(convert(&fs::read_to_string(input)?).as_bytes())?;
    }
    for file in [
        "native",
        "third_party/winit",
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
