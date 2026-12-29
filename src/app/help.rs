// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Keep accepting legacy arguments while showing only the controls each operation uses.
use super::*;
use clap::{CommandFactory, FromArgMatches};

pub(super) fn parse() -> Cli {
    let mut args = std::env::args_os().collect::<Vec<_>>();
    let command = 1 + usize::from(args.get(1).is_some_and(|s| s == "--json"));
    let name = command + 1 + usize::from(args.get(command + 1).is_some_and(|s| s == "--json"));
    if matches!(
        args.get(command).and_then(|s| s.to_str()),
        Some("start" | "gui" | "attach")
    ) && args
        .get(name)
        .is_some_and(|s| !s.to_string_lossy().starts_with('-'))
    {
        let flag = if args[command] == "attach" {
            "--name"
        } else {
            "--device"
        };
        args.insert(name, flag.into());
    }
    let mut matches = command_line().get_matches_from(args);
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|e| e.exit())
}

fn command_line() -> clap::Command {
    Cli::command().mut_subcommands(|cmd| {
        let name = cmd.get_name().to_owned();
        if cmd.get_arguments().any(|arg| arg.get_id() == "value") {
            return cmd.mut_args(|arg| action(&name, arg));
        }
        if cmd.get_arguments().any(|arg| arg.get_id() == "backend") {
            return cmd.mut_args(|arg| key_option(&name, arg));
        }
        cmd
    })
}

fn key_option(op: &str, arg: clap::Arg) -> clap::Arg {
    let id = arg.get_id().as_str();
    let group = match id {
        "device" | "snapshot" | "name" | "control" | "store" | "restore" | "profile"
        | "secrets" | "record" => "Key and state",
        "backend" | "board" | "features" | "revision" | "build_id" | "cache" | "offline"
        | "image" | "source" => "Device and build",
        "wait_pcsc" | "sudo_usbip" | "export_only" | "usbredir" | "timeout" => "USB connection",
        "auto" | "auto_touch_ms" | "free_button" => "Input",
        _ => return arg,
    };
    let hidden = match op {
        "reproduce" => matches!(id, "backend" | "device" | "snapshot" | "store"),
        "doctor" => matches!(
            id,
            "device" | "snapshot" | "store" | "restore" | "secrets" | "name" | "control" | "record"
        ),
        "build" => matches!(
            id,
            "device"
                | "snapshot"
                | "store"
                | "restore"
                | "secrets"
                | "name"
                | "control"
                | "record"
                | "wait_pcsc"
                | "sudo_usbip"
                | "export_only"
                | "usbredir"
                | "timeout"
        ),
        "create" | "prepare" => {
            matches!(
                id,
                "device"
                    | "name"
                    | "control"
                    | "store"
                    | "record"
                    | "wait_pcsc"
                    | "sudo_usbip"
                    | "export_only"
                    | "usbredir"
            ) || op == "prepare" && matches!(id, "snapshot" | "restore" | "board")
        }
        _ => false,
    };
    if hidden {
        return arg.hide(true);
    }
    let arg = match id {
        "backend" if op == "doctor" => arg
            .hide_default_value(true)
            .hide_possible_values(true)
            .help("Check native, picoem or both (default)."),
        "backend" if op == "build" => arg
            .hide_possible_values(true)
            .help("Build native, picoem or both."),
        "backend" => arg
            .hide_possible_values(true)
            .help("Choose native or picoem."),
        "name" => arg.help("Name the new instance."),
        "profile" if op == "prepare" => arg.help("Required TOML file or saved @NAME."),
        _ => arg,
    };
    arg.help_heading(group)
}

fn action(op: &str, arg: clap::Arg) -> clap::Arg {
    let help = match arg.get_id().as_str() {
        "value" => {
            let (name, hint) = match op {
                "button" => (
                    "GESTURE",
                    "click, hold, down or up. Down and up require a lease. Select a key with --name.",
                ),
                "select" => (
                    "CHOICE",
                    "Choose an option listed by prompt. Select a key with --name.",
                ),
                "record" => (
                    "DIRECTORY",
                    "Create a session folder here. Select a key with --name.",
                ),
                _ => ("KEY", "Key name. Omit when exactly one key is running."),
            };
            return arg.value_name(name).help(hint);
        }
        "session" if !matches!(op, "inspect" | "capabilities" | "status") => {
            "Reject a different key session."
        }
        "lease"
            if !matches!(
                op,
                "status"
                    | "capabilities"
                    | "inspect"
                    | "events"
                    | "panel"
                    | "prompt"
                    | "stop"
                    | "take-control"
                    | "resume"
            ) =>
        {
            "Use the input lease returned by claim."
        }
        "request"
            if matches!(
                op,
                "approve" | "deny" | "enter-pin" | "select" | "touch" | "press" | "button" | "step"
            ) =>
        {
            "Answer only this prompt token."
        }
        "name" | "control" => return arg,
        "duration" if matches!(op, "button" | "press") => {
            "How long to hold the input, in milliseconds."
        }
        "count" if matches!(op, "button" | "cycle") => "Number of repetitions. Defaults to one.",
        "interval" if matches!(op, "button" | "cycle") => {
            "Time between repetitions, in milliseconds."
        }
        "x" | "y" if op == "press" => "Touchscreen coordinate in pixels.",
        "after" if op == "events" => "Return events after this sequence number.",
        "timeout" if op == "events" => "Wait up to 30 seconds for new events. Defaults to zero.",
        "timeout" if op == "cycle" => "Limit the full series in seconds. Defaults to 3600.",
        "pin_file" if op == "enter-pin" => "Read the PIN from a private file.",
        "snapshot" if op == "restore" => "Replace a stopped key from this saved snapshot.",
        "yes" if op == "restore" => "Confirm replacement of the stopped key.",
        _ => return arg.hide(true),
    };
    arg.help(help)
}
