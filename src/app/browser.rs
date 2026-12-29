// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Desktop modules shared by the browser build, without host IPC and file I/O.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::Instant;

#[path = "panel/views.rs"]
mod panel;
#[path = "profile/boot.rs"]
mod profile;
#[path = "report/sample.rs"]
mod report;
#[path = "requests/fields.rs"]
mod requests;
mod state;
mod ui;
