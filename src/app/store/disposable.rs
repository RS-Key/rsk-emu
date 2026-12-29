// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

// Only directories marked after acquiring the store lock participate in cleanup.
// Older stores have no reliable way to distinguish --store from a temporary key.
const MARKER: &str = ".rsk-temporary-v1";

pub(in crate::app) const BASE: &str = "rsk-base-";

pub(in crate::app) fn root() -> Result<PathBuf> {
    #[cfg(unix)]
    let name = format!("rsk-emu-temp-{}", rustix::process::getuid().as_raw());
    #[cfg(windows)]
    let name = "rsk-emu-temp";
    let base = std::env::temp_dir().join(name);
    #[cfg(windows)]
    windows::scratch(&base)?;
    private(&base)?;
    let scope = scoped_directory(base);
    private(&scope)?;
    let dir = scope.join("keys");
    private(&dir)?;
    Ok(dir)
}

impl Disposable {
    pub(super) fn new(prefix: &str) -> Result<Self> {
        let directory = temporary().prefix(prefix).tempdir_in(root()?)?;
        let guard = lock(directory.path())?;
        File::create_new(directory.path().join(MARKER))?.sync_all()?;
        Ok(Self { guard, directory })
    }

    pub(super) fn copy(prefix: &str, source: &Path) -> Result<Self> {
        let copy = Self::new(prefix)?;
        copy_state(source, copy.directory.path())?;
        Ok(copy)
    }
}

fn reclaim(entry: fs::DirEntry) -> Result<()> {
    if !entry.file_type()?.is_dir() || !entry.file_name().to_string_lossy().starts_with("rsk-") {
        return Ok(());
    }
    let dir = entry.path();
    #[cfg(unix)]
    {
        let meta = entry.metadata()?;
        if meta.uid() != rustix::process::getuid().as_raw() || meta.mode() & 0o077 != 0 {
            return Ok(());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if entry.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Ok(());
        }
    }
    if !dir
        .join(MARKER)
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 0)
        || !dir.join(LOCK).symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return Ok(());
    }
    let guard = File::options()
        .read(true)
        .write(true)
        .open(dir.join(LOCK))?;
    match guard.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let mut files = Vec::new();
    for file in fs::read_dir(&dir)? {
        let file = file?;
        if !file.file_type()?.is_file() {
            return Ok(());
        }
        if file.file_name() != MARKER && file.file_name() != LOCK {
            files.push(file.path());
        }
    }
    // Leave the marker and lock for a retry if deleting the state fails.
    for file in files {
        fs::remove_file(file)?;
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

pub(in crate::app) fn cleanup() -> Result<()> {
    sweep(&root()?)
}

fn sweep(root: &Path) -> Result<()> {
    let mut failure = None;
    for entry in fs::read_dir(root)? {
        // Normal shutdown or another cleanup can win the race.
        if let Err(e) = reclaim(entry?)
            && !e
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            failure = Some(e);
        }
    }
    failure.map_or(Ok(()), Err)
}

#[cfg(test)]
#[path = "disposable_tests.rs"]
mod tests;
