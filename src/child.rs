// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use std::{ffi::OsStr, process::Command};

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keep the parent's console and redirected pipes intact without opening a new window.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[cfg(not(windows))]
    {
        Command::new(program)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(program);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
}
