// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use std::{env, ffi::OsString};

pub struct Tool {
    pub path: PathBuf,
    search: OsString,
    #[cfg(target_env = "msvc")]
    linker: Option<find_msvc_tools::Tool>,
}

fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|st| st.is_file() && st.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

impl Tool {
    pub fn find(name: &str) -> Result<Self> {
        let mut dirs = Vec::new();
        let mut add = |dir: PathBuf| {
            if dir.is_absolute() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        };
        #[cfg(target_env = "msvc")]
        let linker = matches!(name, "link" | "cargo")
            .then(|| find_msvc_tools::find_tool(env!("RSK_HOST"), "link.exe"))
            .flatten();
        #[cfg(target_env = "msvc")]
        if let Some(tool) = &linker {
            for (key, value) in tool.env() {
                if key == "PATH" {
                    env::split_paths(value).for_each(&mut add);
                }
            }
        }
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).for_each(&mut add);
        if let Some(root) = env::var_os("CARGO_HOME") {
            add(PathBuf::from(root).join("bin"));
        }
        if let Some(home) = env::home_dir() {
            add(home.join(".cargo/bin"));
        }
        #[cfg(target_os = "macos")]
        for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
            add(dir.into());
        }
        let explicit = match name {
            "rustc" => env::var_os("RUSTC").map(PathBuf::from),
            #[cfg(target_env = "msvc")]
            "link" => linker.as_ref().map(|tool| tool.path().to_owned()),
            _ => None,
        };
        let file = format!("{name}{}", env::consts::EXE_SUFFIX);
        let path = match explicit {
            Some(p) if p.is_absolute() => {
                ensure!(executable(&p), "selected {name} is unavailable");
                p
            }
            Some(p) if p != Path::new(name) && p != Path::new(&file) => {
                bail!("use an absolute path for {name}")
            }
            _ => dirs
                .iter()
                .map(|dir| dir.join(&file))
                .find(|p| executable(p))
                .with_context(|| format!("install {name} and check PATH"))?,
        };
        Ok(Self {
            path,
            search: env::join_paths(dirs)?,
            #[cfg(target_env = "msvc")]
            linker,
        })
    }

    pub fn command(&self) -> Command {
        let mut cmd = crate::child::command(&self.path);
        #[cfg(target_env = "msvc")]
        if let Some(linker) = &self.linker {
            for (key, value) in linker.env() {
                cmd.env(key, value);
            }
        }
        cmd.env("PATH", &self.search)
            .env("RUSTUP_AUTO_INSTALL", "0");
        cmd
    }
}
