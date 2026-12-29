// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use library::commands::{Operation, Profiles, SnapArgs};

impl View {
    pub(super) fn library(op: &Operation) -> Self {
        Self::Entry(match op {
            Operation::Create { .. } => "Key created",
            Operation::Clone { .. } => "Key copied",
            Operation::Rename { .. } => "Key renamed",
            Operation::Delete { .. } => "Key deleted",
            Operation::Export { .. } => "Private archive exported",
            Operation::Import { .. } => "Key imported",
            Operation::Profile { command } => match command {
                Profiles::List => return Self::Profiles,
                Profiles::Show { .. } => "Saved profile",
                Profiles::Validate { .. } => "Profile is valid",
                Profiles::Import { .. } => "Profile imported",
                Profiles::Delete { .. } => "Profile deleted",
            },
        })
    }

    pub(super) fn snapshot(args: &SnapArgs) -> Self {
        if args.store.is_some() {
            return Self::Entry("Snapshot saved");
        }
        Self::Entry(match args.operation.as_str() {
            "list" => return Self::Snapshots,
            "create" => "Snapshot created",
            "rename" => "Snapshot renamed",
            "delete" => "Snapshot deleted",
            "describe" => "Description updated",
            _ => "Saved snapshot",
        })
    }
}

fn list_state(row: &Value) -> &'static str {
    if row["process"] == true {
        return device::state_name(row);
    }
    match row["state"].as_str() {
        Some("starting") => "Starting",
        Some("reserved") => "Reserved",
        Some("fault") => "Unavailable",
        Some("interrupted") => "Interrupted",
        _ => "Stopped",
    }
}

impl Document {
    pub(super) fn list(&mut self, view: View, r: &Value) {
        let data = rows(r);
        let (label, hint) = match view {
            View::Profiles => ("profiles", "rsk-emu profile import FILE NAME"),
            View::Snapshots => ("snapshots", "rsk-emu snapshot create DEVICE NAME"),
            _ => ("keys", "rsk-emu start --name demo"),
        };
        if data.is_empty() {
            self.heading(&format!("No {label} in this library"));
            self.next(hint);
            return;
        }
        let title = match view {
            View::Profiles => "Profiles",
            View::Snapshots => "Snapshots",
            _ => "Virtual keys",
        };
        self.heading(&format!("{title}  ·  {}", data.len()));
        let width = data
            .iter()
            .map(|r| text(&r["name"]).len())
            .max()
            .unwrap_or_default()
            .clamp(8, 32);
        let columns = match view {
            View::Profiles => "PROFILE ID",
            View::Snapshots => "ENGINE    BOARD                DESCRIPTION",
            _ => "STATE               ENGINE    STORAGE",
        };
        self.line(&format!("{:<width$}  {columns}", "NAME"));
        for item in data {
            let name = text(&item["name"]);
            let backend = engine(&item["backend"]);
            let info = match view {
                View::Profiles => text(&item["id"]),
                View::Snapshots => format!(
                    "{backend:<8}  {:<19}  {}",
                    board(&item["board"]),
                    text(&item["description"])
                ),
                _ => {
                    let storage = if item["id"].is_string() || item["device_id"].is_string() {
                        "Saved"
                    } else if rows(&item["actions"]).iter().any(|a| a == "restore") {
                        "Temporary"
                    } else if item["process"] == true
                        && item["fault"] != true
                        && item["bootloader"] != true
                    {
                        "Custom store"
                    } else {
                        "—"
                    };
                    format!("{:<18}  {backend:<8}  {storage}", list_state(item))
                }
            };
            self.line(format!("{name:<width$}  {info}").trim_end());
        }
    }

    pub(super) fn entry(&mut self, title: &str, row: &Value) {
        self.heading(title);
        let item = row.get("device").unwrap_or(row);
        self.fields(
            item,
            &[
                ("name", "Name"),
                ("description", "Description"),
                ("id", "ID"),
            ],
        );
        if item["backend"].is_string() {
            self.field("Engine", engine(&item["backend"]));
        }
        if item["board"].is_string() {
            self.field("Board", board(&item["board"]));
        }
        self.fields(
            item,
            &[
                ("features", "Features"),
                ("build_id", "Build ID"),
                ("revision", "Revision"),
            ],
        );
        self.fields(row, &[("file", "Archive"), ("snapshot", "Snapshot")]);
        self.value("Backup", &row["backup"]["name"]);
        if row["cleanup_pending"] == true {
            self.warning("Previous state cleanup is pending.");
        }
    }
}
