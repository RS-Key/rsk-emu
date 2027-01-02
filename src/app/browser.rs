// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

#[path = "report/sample.rs"]
mod report;
#[path = "requests/fields.rs"]
mod requests;
use anyhow::{Context, Result, ensure};
mod state;
mod ui;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use web_time::{Duration, Instant};

mod panel {
    pub(super) use rsk_emu_chip::panel::{HEIGHT, WIDTH};
}
