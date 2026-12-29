// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

pub(super) fn event(row: &Value) -> String {
    let mut name = text(&row["event"]).replace('-', " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let mut parts = vec![name];
    for key in [
        "protocol",
        "applet",
        "operation",
        "action",
        "purpose",
        "status_code",
        "result",
    ] {
        let value = text(&row[key]);
        if !value.is_empty() {
            parts.push(value)
        }
    }
    if row["event"] == "button"
        && let Some(down) = row["down"].as_bool()
    {
        parts.push(if down { "pressed" } else { "released" }.into());
    }
    if let Some(n) = row["iteration"].as_u64() {
        parts.push(format!("cycle {n}"));
    }
    if let Some(n) = row["gap"].as_u64() {
        parts.push(format!("{n} events missing"));
    }
    parts.join(" · ")
}

impl Document {
    pub(super) fn events(&mut self, values: &Value) {
        let data = rows(values);
        if data.is_empty() {
            self.heading("No events to show");
            return;
        }
        self.heading(&format!("Events  ·  {}", data.len()));
        self.line("    SEQ    TIME (ms)   EVENT");
        for e in data {
            self.line(&format!(
                "{:>7}  {:>11}   {}",
                text(&e["seq"]),
                text(&e["ms"]),
                event(e)
            ));
        }
        if data.len() == EVENT_PAGE_SIZE
            && let Some(n) = data.last().and_then(|e| e["seq"].as_u64())
        {
            self.line(&format!("Continue with --after {n}"));
        }
    }

    pub(super) fn report(&mut self, view: View, r: &Value) {
        let title = if view == View::Trace {
            "Timeline"
        } else {
            "Session report"
        };
        self.heading(&format!(
            "{title}  ·  {}  ·  {}",
            engine(&r["backend"]),
            transport(r)
        ));
        self.fields(
            r,
            &[("session", "Session"), ("duration_ms", "Duration (ms)")],
        );
        if r["complete"] != true {
            self.warning("Recording incomplete. The last events may be missing.");
        }
        if r["truncated"] == true {
            self.warning(&format!(
                "Recording truncated. Events omitted · {}",
                text(&r["omitted"])
            ));
        }
        if view == View::Trace {
            self.events(&r["events"]);
        } else {
            self.stats(&r["stats"]);
        }
    }

    fn stats(&mut self, s: &Value) {
        if let Some(failure) = s.get("first_failure").filter(|r| r.is_object()) {
            self.warning(&format!(
                "First failure at {} ms · {}",
                text(&failure["ms"]),
                event(failure)
            ));
        }
        if let Some(counts) = s["counts"].as_object() {
            let detail = counts
                .iter()
                .map(|(key, n)| format!("{key} × {}", text(n)))
                .collect::<Vec<_>>();
            self.field("Events", &detail.join(", "));
        }
        for (field, label) in [
            ("open_requests", "Open requests"),
            ("open_exchanges", "Open exchanges"),
            ("unmatched_ends", "Unmatched ends"),
            ("unmatched_responses", "Missing pairs"),
        ] {
            if s[field].as_u64().is_some_and(|n| n > 0) {
                self.value(label, &s[field]);
            }
        }
        for (metric, label) in [
            ("connect_ms", "Connect (ms)"),
            ("disconnect_ms", "Disconnect (ms)"),
            ("reconnect_ms", "Reconnect (ms)"),
            ("presence_ms", "Presence (ms)"),
            ("usb_service_us", "Service (µs)"),
            ("usb_exchange_us", "Exchange (µs)"),
        ] {
            let timing = &s[metric];
            if timing["n"].as_u64().is_some_and(|n| n > 0) {
                self.field(
                    label,
                    &format!(
                        "median {}  ·  p95 {}  ·  max {}",
                        text(&timing["median"]),
                        text(&timing["p95"]),
                        text(&timing["max"])
                    ),
                );
            }
        }
    }

    pub(super) fn compare(&mut self, r: &Value) {
        self.heading("Recording comparison");
        if r["full_history"] != true {
            self.warning("Partial history. Only available events were compared.");
        }
        self.value("Changed events", &r["different_events"]);
        if let Some(index) = r["first_difference"].as_u64() {
            self.field(
                "First change",
                &format!("event {}", index.saturating_add(1)),
            );
        }
        let changes = text(&r["configuration_changes"]);
        self.field(
            "Config changes",
            if changes.is_empty() { "none" } else { &changes },
        );
        for (i, title) in ["Original", "Repeat"].iter().enumerate() {
            self.heading(title);
            self.value("Duration (ms)", &r["duration_ms"][i]);
            self.stats(&r["stats"][i]);
        }
    }

    pub(super) fn plan(&mut self, r: &Value) {
        self.heading("Reproduction plan · No key started");
        self.fields(r, &[("source_session", "Source session"), ("mode", "Mode")]);
        self.field(
            "Device",
            &format!(
                "{}  ·  {}  ·  {}",
                board(&r["build"]["board"]),
                engine(&r["backend"]),
                transport(r)
            ),
        );
        for (i, step) in rows(&r["steps"]).iter().enumerate() {
            self.line(&format!("{:>3}. {}", i + 1, event(step)));
        }
    }
}
