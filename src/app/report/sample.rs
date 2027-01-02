// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

pub(crate) fn sample(row: &Value, previous: Option<&Value>, ms: u128) -> Value {
    let mut item = json!({"ms":ms,"event":row["event"]});
    for key in [
        "seq",
        "attachment",
        "request",
        "down",
        "iteration",
        "attempt",
        "controller",
        "control_epoch",
        "fault",
        "step",
        "elapsed_ms",
        "elapsed_us",
        "completed",
        "count",
        "kind",
        "purpose",
        "protocol",
        "applet",
        "operation",
        "request_seq",
        "origin_seq",
        "status_code",
        "result",
        "length",
        "endpoint",
        "up",
        "uv",
        "rk",
        "credential_count",
        "action",
        "usb",
        "waiting",
        "interval_ms",
        "timeout_s",
    ] {
        if let Some(value) = row.get(key) {
            item[key] = value.clone();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(
        row["event"].as_str(),
        Some("display" | "input" | "recording")
    ) && let Some(tab) = panel::Tab::from_event(row)
    {
        item["tab"] = json!(tab);
    }
    #[cfg(not(target_arch = "wasm32"))]
    panel::record_theme(&mut item, panel::event_theme(row));
    let before = previous
        .map(|r| r["after"].clone())
        .unwrap_or_else(|| json!({"usb":false,"attachment":0,"waiting":false}));
    let mut after = before.clone();
    for field in [
        "usb",
        "attachment",
        "down",
        "waiting",
        "controller",
        "control_epoch",
        "fault",
    ] {
        if let Some(value) = row.get(field) {
            after[field] = value.clone();
        }
    }
    match row["event"].as_str() {
        Some("waiting" | "prompt") => {
            after["waiting"] = json!(true);
            after["request"] = row["request"].clone();
            if row["event"] == "waiting" || row["purpose"] == "button" {
                after["presence_indicator"] = json!(true);
            } else {
                after["screen"] = if row["purpose"] == "onboarding" {
                    json!("onboarding")
                } else {
                    Value::Null
                };
            }
        }
        Some("confirmed" | "cancelled" | "denied" | "timeout" | "prompt-closed") => {
            after["waiting"] = json!(false);
            after["request"] = Value::Null;
            if after["presence_indicator"] == true {
                after["presence_indicator"] = json!(false);
            }
            after["screen"] = Value::Null;
        }
        Some("recording") => {
            after["request"] = row["request"].clone();
            if row["purpose"] == "onboarding" {
                after["screen"] = json!("onboarding");
            } else if row["purpose"] == "button" {
                after["presence_indicator"] = row["waiting"].clone();
            }
        }
        _ => {}
    }
    item["before"] = before;
    item["after"] = after;

    item
}
