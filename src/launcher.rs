// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

#![cfg_attr(windows, windows_subsystem = "windows")]

mod child;

use std::{env, io, process::ExitCode};

fn main() -> io::Result<ExitCode> {
    // The full executable keeps its identity for worker selection and diagnostics.
    let exe = env::current_exe()?.with_file_name(format!("rsk-emu{}", env::consts::EXE_SUFFIX));
    let status = child::command(exe).status()?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
