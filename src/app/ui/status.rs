// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Tab {
    #[default]
    Workspace,
    Events,
    Build,
    #[cfg(not(target_arch = "wasm32"))]
    Tests,
}

impl State {
    pub fn caption(self) -> (&'static str, egui::Color32) {
        match self {
            Self::Starting => ("Starting", SUB),
            Self::Ready => ("Connected", GOOD),
            Self::Waiting => ("Awaiting input", AMBER),
            Self::Disconnected => ("Disconnected", MUTED),
            Self::Export => ("Exporting", BLUE),
            Self::External => ("External USB", GOOD),
            Self::Stopped => ("Stopped", MUTED),
            Self::Unavailable => ("Unavailable", BAD),
        }
    }
}

pub(super) fn enabled(s: &Value, op: &str) -> bool {
    s["actions"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v == op))
}
