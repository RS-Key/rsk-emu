// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn readiness(value: &Value) -> &'static str {
    match value.as_bool() {
        Some(true) => "ready",
        Some(false) => "needs attention",
        None => "not checked",
    }
}

impl Document {
    pub(super) fn doctor(&mut self, row: &Value) {
        self.heading(&format!(
            "RS-Key Emulator {}  ·  {} {}",
            text(&row["version"]),
            text(&row["os"]),
            text(&row["arch"])
        ));
        self.field("USB/IP client", readiness(&row["host"]));
        if let Some(check) = row.get("connection") {
            self.heading(&format!(
                "USB connection  ·  {}",
                if check["ok"] == true {
                    "passed"
                } else {
                    "failed"
                }
            ));
            self.fields(
                check,
                &[
                    ("phase", "Stage"),
                    ("imported", "Imported"),
                    ("fido", "FIDO"),
                    ("otp", "OTP"),
                    ("pcsc", "PC/SC"),
                    ("elapsed_ms", "Elapsed (ms)"),
                ],
            );
            self.line(&text(&check["detail"]));
            return;
        }
        self.fields(
            row,
            &[
                ("client_version", "Client version"),
                ("diagnosis", "USB check"),
            ],
        );
        let mut build_check = false;
        for backend in [Backend::Native, Backend::Picoem] {
            let Some(info) = row["backends"].get(backend.name()) else {
                continue;
            };
            self.heading(engine(&Value::from(backend.name())));
            self.field("Run", readiness(&info["run_ready"]));
            self.field("Build", readiness(&info["build_ready"]));
            build_check |= info["build_ready"].is_boolean();
            self.fields(info, &[("source", "Source"), ("target", "Target")]);
            if let Some(tools) = info["tools"].as_object() {
                for (tool, details) in tools {
                    self.value(tool, &details["version"]);
                }
            }
            for issue in rows(&info["issues"]) {
                match issue["code"].as_str() {
                    Some("missing_tool") if !build_check => {}
                    Some("host_usb") if row["diagnosis"].is_string() => {}
                    _ => self.warning(&text(&issue["detail"])),
                }
            }
            if info["run_ready"] == false
                && info["artifact_ready"] == true
                && row["host"] == false
                && (backend == Backend::Native || row["bootrom"] == true)
            {
                self.next(&format!(
                    "rsk-emu start --backend {} --export-only",
                    backend.name()
                ));
            } else if info["artifact_ready"] != true && info["build_ready"] != false {
                self.value("Source plan", &info["action"]);
            }
        }
        if !build_check {
            self.field("Check tools", "rsk-emu doctor --build --offline");
        }
    }

    pub(super) fn build(&mut self, row: &Value) {
        if row["native"].is_object() || row["picoem"].is_object() {
            for name in ["native", "picoem"] {
                if let Some(info) = row.get(name) {
                    self.variant(engine(&Value::from(name)), info);
                }
            }
        } else {
            self.variant(engine(&row["backend"]), row);
        }
    }

    fn variant(&mut self, name: &str, r: &Value) {
        if let Some(error) = r["error"].as_str() {
            self.heading(&format!("{name}  ·  Build failed"));
            self.warning(error);
            return;
        }
        self.heading(&format!("{name}  ·  {}", board(&r["board"])));
        self.fields(
            r,
            &[
                ("build_id", "Build ID"),
                ("target", "Target"),
                ("source", "Source"),
                ("revision", "Revision"),
                ("previous_revision", "Previous"),
                ("features", "Features"),
            ],
        );
        self.field("Interfaces", &text(&r["interfaces"]).to_uppercase());
        if let (Some(vid), Some(pid)) = (r["vid"].as_u64(), r["pid"].as_u64()) {
            self.field("USB VID/PID", &format!("{vid:04x}:{pid:04x}"));
        }
        self.fields(r, &[("presence", "Presence"), ("sha256", "SHA-256")]);
    }

    pub(super) fn cache(&mut self, op: CacheOp, apply: bool, r: &Value) {
        let title = match op {
            CacheOp::List => "Cached builds",
            CacheOp::Info => "Build details",
            CacheOp::Clean if apply => "Cache cleanup",
            CacheOp::Clean => "Cleanup preview · No files changed",
        };
        self.heading(title);
        if rows(r).is_empty() {
            self.line("No matching builds.");
            return;
        }
        for item in rows(r) {
            let plan = &item["plan"];
            self.value("Build ID", &item["build_id"]);
            if item["invalid"] == true {
                self.warning(&text(&item["reason"]));
            } else {
                let action = match item["action"].as_str() {
                    Some("removed") => "removed",
                    Some("in-use") => "in use",
                    Some("would-remove") => "would remove",
                    _ => "cached",
                };
                self.field(
                    "Artifact",
                    &format!(
                        "{}  ·  {}  ·  {} bytes  ·  {action}",
                        engine(&plan["backend"]),
                        board(&plan["board"]),
                        text(&item["bytes"])
                    ),
                );
            }
            if op == CacheOp::Info {
                self.fields(
                    plan,
                    &[
                        ("target", "Target"),
                        ("features", "Features"),
                        ("revision", "Revision"),
                        ("source_hash", "Source hash"),
                    ],
                );
                self.fields(
                    item,
                    &[
                        ("origin", "Origin"),
                        ("modified", "Local edits"),
                        ("sha256", "SHA-256"),
                    ],
                );
            }
        }
        if op == CacheOp::Clean && !apply {
            self.line("Repeat with --apply to remove unused builds.");
        }
    }
}
