// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Shared by application packaging and explicit builds of local checkouts.
use sha2::{Digest, Sha256};
use std::{fs, io, io::Write, path::Path};
use zip::{ZipWriter, write::SimpleFileOptions};
pub const ROOTS: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    "LICENSE",
    "firmware",
    "rsk-wipe",
    "crates",
    "third_party/ibm-plex",
    "third_party/crypto-bigint",
    "third_party/p256",
    "third_party/p384",
    "third_party/sequential-storage",
];

pub(crate) fn add(
    root: &Path,
    path: &Path,
    zip: &mut ZipWriter<fs::File>,
    prefix: &str,
) -> io::Result<()> {
    let name = path
        .to_str()
        .ok_or(io::ErrorKind::InvalidInput)?
        .replace('\\', "/");
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let source = root.join(path);
    let meta = source.symlink_metadata()?;
    if meta.is_dir() {
        if matches!(
            file,
            "target" | ".git" | "tests" | "benches" | "examples" | "__pycache__"
        ) || matches!(
            name.as_str(),
            "src/app" | "src/image" | "tools/emu/src/app" | "tools/emu/src/image"
        ) {
            return Ok(());
        }
        let mut files = fs::read_dir(source)?
            .map(|e| e.map(|f| f.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        files.sort();
        for f in files {
            add(root, &path.join(f), zip, prefix)?
        }
    } else if meta.is_file()
        && (matches!(
            file,
            "Cargo.toml"
                | "Cargo.lock"
                | "README.md"
                | "LICENSE"
                | "LICENSE-APACHE"
                | "LICENSE-MIT"
                | "LICENSE.txt"
        ) || matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("rs" | "x" | "ld" | "S" | "s" | "c" | "h")
        ) || name == ".cargo/config.toml"
            || (name.starts_with("third_party/winit/")
                && matches!(path.extension().and_then(|e| e.to_str()), Some("md" | "js")))
            || (name.starts_with("firmware/boards/") && name.ends_with(".toml")))
    {
        zip.start_file(format!("{prefix}{name}"), SimpleFileOptions::default())?;
        io::copy(&mut fs::File::open(source)?, zip)?;
    }
    Ok(())
}
pub fn supports_worker(root: &Path) -> io::Result<bool> {
    let path = root.join("crates/rsk-ui/Cargo.toml");
    if !path.try_exists()? {
        return Ok(false);
    }
    let ui: toml::Table = toml::from_str(&fs::read_to_string(path)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(ui.get("features").is_some_and(|f| f.get("std").is_some()))
}

pub fn pack(root: &Path, path: &Path, worker: &[u8]) -> io::Result<()> {
    let mut zip = ZipWriter::new(fs::File::create(path)?);
    for f in ROOTS {
        add(root, Path::new(f), &mut zip, "")
            .map_err(|e| io::Error::new(e.kind(), format!("{f}: {e}")))?;
    }
    if supports_worker(root)? {
        zip.merge_archive(zip::ZipArchive::new(io::Cursor::new(worker))?)?;
        zip.start_file("worker/source.sha256", SimpleFileOptions::default())?;
        write!(zip, "{:x}", Sha256::digest(worker))?;
    } else if root.join("tools/emu/native/Cargo.toml").is_file() {
        // Older firmware revisions must use the worker that shipped with them.
        for item in ["Cargo.toml", "Cargo.lock", "native", "src"] {
            add(root, &Path::new("tools/emu").join(item), &mut zip, "")?;
        }
    }
    zip.finish()?.sync_all()
}
