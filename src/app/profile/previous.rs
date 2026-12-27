// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! A saved key can opt back into the exact executable or ELF it recorded.
use super::*;

pub(super) fn select(
    root: &Path,
    backend: Backend,
    display: bool,
    saved: &Value,
    current: &Value,
) -> Result<Option<PathBuf>> {
    let name = backend.name();
    if current["source"] != "builtin"
        || !saved["build_id"].is_null()
        || !saved["requested_revision"].is_null()
        || saved["board"] != current["board"]
        || saved["features"] != current["features"]
        || store::compatible(saved, name, current)
    {
        return Ok(None);
    }
    let Some(hash) = saved["artifacts"][name].as_str() else {
        return Ok(None);
    };
    ensure!(
        root.is_absolute(),
        "use an absolute RSK_EMU_PREVIOUS directory"
    );
    // Only the operator's directory chooses a path. Never execute a name from a snapshot.
    let path = match backend {
        Backend::Native => root.join(format!("rsk-emu{}", std::env::consts::EXE_SUFFIX)),
        Backend::Picoem => root.join(if display {
            "images/display.elf"
        } else {
            "images/button.elf"
        }),
        Backend::Both => bail!("choose one backend"),
    };
    ensure!(
        path.symlink_metadata()
            .context("missing previous build")?
            .is_file()
            && digest(&path)? == hash,
        "previous build differs from the saved {name} artifact"
    );
    Ok(Some(path))
}

#[cfg(test)]
#[path = "previous_tests.rs"]
mod tests;
