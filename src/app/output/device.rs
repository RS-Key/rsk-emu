// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use state::State;

impl View {
    pub(super) fn device(cmd: &DeviceCmd) -> Self {
        use DeviceCmd::*;
        match cmd {
            Status(_) => Self::Status,
            Inspect(_) => Self::Inspect,
            Capabilities(_) => Self::Capabilities,
            Prompt(_) => Self::Prompt,
            Events(_) => Self::Events,
            Panel(_) => Self::Panel,
            Restore(a) if a.snapshot.is_some() => Self::Entry("Key restored from snapshot"),
            Stop(_) => Self::Action("Key stopped"),
            Connect(_) => Self::Action("USB connected"),
            Disconnect(_) => Self::Action("USB disconnected"),
            Restart(_) => Self::Action("Key restarted"),
            Bootsel(_) => Self::Action("BOOTSEL requested"),
            Touch(_) => Self::Action("Touch sent"),
            Deny(_) => Self::Action("Request denied"),
            Claim(_) => Self::Action("Input reserved"),
            Yield(_) => Self::Action("Input released"),
            Step(_) => Self::Action("Step marked"),
            Button(_) => Self::Action("BOOT gesture sent"),
            Wake(_) => Self::Action("Wake sent"),
            Press(_) => Self::Action("Press sent"),
            Approve(_) => Self::Action("Approval sent"),
            Select(_) => Self::Action("Choice sent"),
            EnterPin(_) => Self::Action("PIN submitted"),
            Cycle(_) => Self::Action("Reconnect series completed"),
            CancelCycle(_) => Self::Action("Cancellation requested"),
            Record(_) => Self::Action("Recording started"),
            StopRecording(_) => Self::Action("Recording saved"),
            Restore(_) => Self::Action("Initial key state restored"),
            TakeControl(_) => Self::Action("Previous controller revoked"),
            Resume(_) => Self::Action("Scenario resumed"),
        }
    }
}

pub(super) fn state_name(row: &Value) -> &'static str {
    match State::from_status(row) {
        State::Starting => "Starting",
        State::Ready => "Connected",
        State::Waiting => "Waiting for input",
        State::Disconnected => "Disconnected",
        State::Export => "Export only",
        State::External => "External client",
        State::Stopped => "Stopped",
        State::Unavailable => "Backend offline",
    }
}

impl Document {
    pub(super) fn status(&mut self, view: View, r: &Value) {
        let name = text(&r["name"]);
        let build = &r["build"];
        let state = State::from_status(r);
        self.heading(&format!("{name}  ·  {}", state_name(r)));
        let model = if r["bootloader"] == true {
            "BOOTSEL"
        } else {
            board(&build["board"])
        };
        self.field("Device", &format!("{model}  ·  {}", engine(&r["backend"])));
        let mut link = transport(r).to_owned();
        if r["transport"] == "usbip"
            && r["listening"] == true
            && let Some(port) = r["export_port"].as_u64()
        {
            link.push_str(&format!("  ·  127.0.0.1:{port}"));
        }
        self.field("Transport", &link);
        if r["host"] == false {
            self.field(
                "External client",
                if r["usb"] == true {
                    "connected"
                } else if r["listening"] == true {
                    "waiting for connection"
                } else {
                    "offline"
                },
            );
        } else {
            self.value("Local USB ready", &r["ready"]);
        }
        if r["bootloader"] != true {
            self.field("USB functions", &text(&build["interfaces"]).to_uppercase());
        }
        if r["bootloader"] == true || r["interfaces"] != build["interfaces"] {
            self.field("Interfaces", &text(&r["interfaces"]).to_uppercase());
        }
        self.fields(
            r,
            &[
                ("hid", "FIDO HID"),
                ("otp_hid", "OTP HID"),
                ("reader", "PC/SC reader"),
                ("controller", "Controller"),
                ("record", "Recording"),
            ],
        );
        if r["button"].is_boolean() {
            self.field(
                "BOOT",
                if r["button"] == true {
                    "pressed"
                } else {
                    "released"
                },
            );
        } else if r["panel"] == true {
            self.field(
                "Touchscreen",
                if r["touch_pending"] == true {
                    "touch pending"
                } else {
                    "enabled"
                },
            );
        } else if r["bootloader"] != true {
            self.value("Presence", &build["presence"]);
        }
        if r["series"].is_object() {
            self.field(
                "Reconnects",
                &format!(
                    "{} of {}",
                    text(&r["series"]["completed"]),
                    text(&r["series"]["count"])
                ),
            );
        }
        if r["paused"] == true {
            self.warning("Scenario paused. Use resume to continue.");
        }
        if r["interrupted"] == true {
            self.warning("The previous session was interrupted.");
        }
        if matches!(
            view,
            View::Start | View::Serve | View::Inspect | View::Reproduce
        ) {
            self.value("Control", &r["control"]);
        }
        if view == View::Inspect {
            self.heading("Session");
            self.fields(
                r,
                &[
                    ("session", "Session ID"),
                    ("device_id", "Saved key ID"),
                    ("seq", "Last event"),
                    ("attachment", "Attachment"),
                ],
            );
            self.fields(
                build,
                &[
                    ("build_id", "Build ID"),
                    ("revision", "Revision"),
                    ("features", "Features"),
                ],
            );
            self.prompt(&r["prompt"]);
            self.events(&r["events"]);
        } else {
            self.value("Last event", &r["seq"]);
            if library::valid(&name) {
                let key = if self.selector.is_empty() {
                    format!(" {name}")
                } else {
                    self.selector.clone()
                };
                match state {
                    State::Waiting => self.next(&format!("rsk-emu prompt{key}")),
                    State::Disconnected if r["host"] == true => {
                        self.next(&format!("rsk-emu connect{key}"))
                    }
                    State::Unavailable => self.next(&format!("rsk-emu restart{key}")),
                    _ if view == View::Serve => {
                        self.field("Stop elsewhere", &format!("rsk-emu stop{key}"))
                    }
                    _ if view == View::Start => self.next(&format!("rsk-emu status{key}")),
                    _ => {}
                }
            }
        }
        if view == View::Reproduce {
            self.value("Mode", &r["mode"]);
            self.line(&text(&r["instructions"]));
        }
    }

    pub(super) fn prompt(&mut self, r: &Value) {
        if r.is_null() {
            self.heading("No pending request");
            return;
        }
        self.heading("Pending request");
        self.fields(
            r,
            &[
                ("kind", "Type"),
                ("purpose", "Purpose"),
                ("choices", "Choices"),
                ("actions", "Actions"),
                ("request", "Request"),
            ],
        );
        let actions = rows(&r["actions"]);
        let has = |action: &str| actions.iter().any(|a| a == action);
        if has("touch") {
            self.next(&format!("rsk-emu touch{}", self.selector));
        } else if has("approve") {
            self.next(&format!("rsk-emu approve{}", self.selector));
        } else if has("enter-pin") {
            self.next(&format!(
                "rsk-emu enter-pin --pin-file FILE{}",
                self.selector
            ));
        } else if has("select") {
            self.next(&format!("rsk-emu select CHOICE{}", self.selector));
        }
        if has("deny") {
            self.field("Decline", &format!("rsk-emu deny{}", self.selector));
        }
    }

    pub(super) fn panel(&mut self, r: &Value) {
        self.heading("Touchscreen");
        self.fields(
            r,
            &[
                ("input_ready", "Input ready"),
                ("sleeping", "Sleeping"),
                ("backlight", "Backlight"),
                ("painting", "Updating"),
                ("writes", "Screen writes"),
                ("touch_reports", "Touch reports"),
                ("touch_pending", "Touch pending"),
                ("power_ups", "Power cycles"),
            ],
        );
        if r["sleeping"] == "true" {
            self.next(&format!("rsk-emu wake{}", self.selector));
        }
    }

    pub(super) fn capabilities(&mut self, r: &Value) {
        self.heading(&format!("{}  ·  Available actions", text(&r["name"])));
        let actions = rows(&r["actions"]);
        for (label, ops) in [
            (
                "Key",
                &[
                    "status",
                    "stop",
                    "connect",
                    "disconnect",
                    "power-cycle",
                    "bootsel",
                    "cycle",
                    "cancel-cycle",
                    "restore",
                    "snapshot",
                ][..],
            ),
            (
                "Input",
                &[
                    "prompt",
                    "touch",
                    "deny",
                    "button",
                    "panel",
                    "wake",
                    "press",
                    "approve",
                    "select",
                    "enter-pin",
                ],
            ),
            ("Control", &["claim", "yield", "take-control", "resume"]),
            ("Events", &["events", "step", "record", "stop-recording"]),
            ("API only", &["frame", "release", "pause"]),
        ] {
            let available = ops
                .iter()
                .copied()
                .filter(|op| actions.iter().any(|a| a == *op))
                .map(|op| if op == "power-cycle" { "restart" } else { op })
                .collect::<Vec<_>>();
            self.field(label, &available.join(", "));
        }
    }

    pub(super) fn receipt(&mut self, title: &str, r: &Value) {
        self.heading(if r["delivered"] == false {
            "Input was not delivered"
        } else {
            title
        });
        self.fields(
            r,
            &[
                ("name", "Key"),
                ("step", "Event"),
                ("record", "Recording"),
                ("lease", "Lease"),
                ("seconds", "Lease (s)"),
            ],
        );
        if r["process"] == true {
            self.field("State", state_name(r));
        }
        if r["lease"].is_string() {
            self.line("Use --lease TOKEN to send input or release control with yield.");
        }
    }
}
