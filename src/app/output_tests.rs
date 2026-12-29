// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

fn render(view: View, row: &Value, color: bool) -> String {
    render_for(view, row, color, "")
}

#[test]
fn status_explains_an_external_key_and_the_prompt_is_separate() {
    let mut row = json!({"name":"alice","process":true,"backend":"native","listening":true,"export_port":1234,"host":false,"ready":false,"usb":false,"transport":"usbip","build":{"board":"default","interfaces":["fido","ccid"],"worker_hash":"hidden"}});
    let status = render(View::Status, &row, false);
    for expected in [
        "alice",
        "Native",
        "RP2350 Button only",
        "Export only",
        "127.0.0.1:1234",
        "FIDO, CCID",
        "waiting for connection",
    ] {
        assert!(status.contains(expected), "{status}");
    }
    assert!(!status.contains("hidden") && !status.contains('\x1b'));
    row["usb"] = json!(true);
    assert!(render(View::Status, &row, false).contains("External client"));
    row["waiting"] = json!(true);
    let status = render(View::Status, &row, false);
    assert!(status.contains("rsk-emu prompt alice") && !status.contains("rsk-emu touch"));
    assert_eq!(
        render(View::Prompt, &Value::Null, false),
        "No pending request"
    );
    let prompt = render(
        View::Prompt,
        &json!({"kind":"presence","actions":["touch","deny"]}),
        false,
    );
    assert!(prompt.contains("rsk-emu touch") && prompt.contains("rsk-emu deny"));
}

#[test]
fn partial_failures_and_untrusted_recordings_are_readable_without_escape_sequences() {
    let build = render(
        View::Build,
        &json!({"native":{"board":"default"},"picoem":{"error":"missing image"}}),
        false,
    );
    assert!(
        build.contains("Native") && build.contains("Picoem") && build.contains("missing image")
    );
    let trace = render(
        View::Trace,
        &json!({"events":[{"seq":5,"ms":98,"event":"input","action":"approve\n\u{1b}[2J","pin":"hidden"}],"truncated":true,"omitted":7}),
        false,
    );
    assert!(
        trace.contains("incomplete") && trace.contains("truncated") && trace.contains("approve")
    );
    assert!(!trace.contains('\x1b') && !trace.contains("hidden") && !trace.contains("approve\n"));
    let diff = render(
        View::Compare,
        &json!({"full_history":false,"first_difference":0,"configuration_changes":["build"]}),
        false,
    );
    assert!(diff.contains("Partial history") && diff.contains("event 1") && diff.contains("build"));
}

#[test]
fn lists_do_not_confuse_stopped_and_running_keys() {
    let rows = json!([{"name":"saved","id":"a","process":false,"state":"reserved"},{"name":"test","host":true,"process":true,"ready":true,"actions":["restore"]}]);
    let list = render(View::Devices, &rows, false);
    for field in ["Saved", "Reserved", "Connected", "Temporary"] {
        assert!(list.contains(field), "{list}");
    }
    assert!(render(View::Devices, &json!([]), true).contains("\x1b["));
    assert!(render(View::Snapshots, &json!([]), false).contains("snapshot create"));
    assert!(render(View::Profiles, &json!([]), false).contains("profile import"));
}

#[test]
fn hints_stay_on_the_requested_key_and_match_the_available_actions() {
    let cli = Cli::try_parse_from(["rsk-emu", "prompt", "second"]).unwrap();
    let output = Output::new(&cli);
    let s = render_for(
        output.view,
        &json!({"actions":["enter-pin","deny"],"request":"req"}),
        false,
        &output.selector,
    );
    assert!(
        s.contains("enter-pin --pin-file FILE --name second")
            && s.contains("deny --name second")
            && !s.contains("rsk-emu touch")
    );
    let capabilities = render(
        View::Capabilities,
        &json!({"actions":["power-cycle","pause","claim","touch"]}),
        false,
    );
    assert!(
        capabilities.contains("restart")
            && capabilities.contains("API only")
            && !capabilities.contains("power-cycle")
    );
}

#[test]
fn doctor_distinguishes_local_usb_from_an_available_device_build() {
    let row = json!({"host":false,"backends":{"native":{"run_ready":false,"artifact_ready":true,"action":"Start with the available device"}}});
    let s = render(View::Doctor, &row, false);
    assert!(s.contains("--export-only") && !s.contains("Start with the available device"));
    let cache = render(
        View::Cache(CacheOp::Clean, false),
        &json!([{"build_id":"abc","action":"would-remove","plan":{"backend":"native","board":"default"},"bytes":42}]),
        false,
    );
    assert!(
        cache.contains("No files changed")
            && cache.contains("would remove")
            && cache.contains("--apply")
    );
}
