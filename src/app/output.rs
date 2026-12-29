// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Terminal presentation only. The control socket and captured stdout carry the original records.
use super::*;
use std::io::IsTerminal;

mod checks;
mod device;
mod entries;
mod recordings;
#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Status,
    Start,
    Serve,
    Inspect,
    Capabilities,
    Prompt,
    Panel,
    Events,
    Devices,
    Action(&'static str),
    Entry(&'static str),
    Profiles,
    Snapshots,
    Doctor,
    Build,
    Cache(CacheOp, bool),
    Report,
    Trace,
    Compare,
    Plan,
    Reproduce,
    Follow,
    Other,
}

impl View {
    fn for_command(command: &Cmd) -> Self {
        match command {
            Cmd::List => Self::Devices,
            Cmd::Library(op) => Self::library(op),
            Cmd::Snapshot(args) => Self::snapshot(args),
            Cmd::Prepare { .. } => Self::Entry("Snapshot prepared"),
            Cmd::Start(_) => Self::Start,
            Cmd::Serve(_) => Self::Serve,
            Cmd::Device(cmd) => Self::device(cmd),
            Cmd::Build { .. } => Self::Build,
            Cmd::Doctor { .. } => Self::Doctor,
            Cmd::Cache(a) => Self::Cache(a.operation, a.apply),
            Cmd::ShowReport { .. } => Self::Report,
            Cmd::ShowTrace { .. } => Self::Trace,
            Cmd::Compare { .. } => Self::Compare,
            Cmd::Reproduce {
                check_only: true, ..
            } => Self::Plan,
            Cmd::Reproduce { .. } => Self::Reproduce,
            Cmd::Follow { .. } => Self::Follow,
            Cmd::Gui(_) | Cmd::Attach(_) | Cmd::Codegen { .. } => Self::Other,
            #[cfg(target_os = "macos")]
            Cmd::MacImport { .. } => Self::Other,
        }
    }
}

pub(super) struct Output {
    view: View,
    human: bool,
    color: bool,
    diagnostics: bool,
    selector: String,
}

impl Output {
    pub(super) fn new(cli: &Cli) -> Self {
        let human = !cli.json && std::io::stdout().is_terminal();
        let color = human
            && std::env::var_os("NO_COLOR").is_none()
            && std::env::var_os("TERM").is_none_or(|v| v != "dumb")
            && (!cfg!(windows)
                || ["WT_SESSION", "ANSICON", "TERM"]
                    .iter()
                    .any(|name| std::env::var_os(name).is_some()));
        let selector = match &cli.cmd {
            Some(Cmd::Device(
                DeviceCmd::Prompt(a)
                | DeviceCmd::Panel(a)
                | DeviceCmd::Inspect(a)
                | DeviceCmd::Status(a),
            )) => {
                if a.target.control.is_some() {
                    " --control PATH".into()
                } else if let Some(name) = a
                    .target
                    .name
                    .as_ref()
                    .or(a.value.as_ref())
                    .filter(|s| library::valid(s) || library::object_id(s))
                {
                    format!(" --name {name}")
                } else {
                    String::new()
                }
            }
            Some(Cmd::Start(k) | Cmd::Serve(k)) if k.target.control.is_some() => {
                " --control PATH".into()
            }
            _ => String::new(),
        };
        Self {
            selector,
            view: cli.cmd.as_ref().map_or(View::Other, View::for_command),
            human,
            color,
            diagnostics: human && std::io::stderr().is_terminal(),
        }
    }

    pub(super) fn human(&self) -> bool {
        self.human
    }

    pub(super) fn print(&self, row: &Value) {
        if self.human {
            println!("{}", render_for(self.view, row, self.color, &self.selector));
        } else {
            println!("{row}");
        }
    }

    pub(super) fn progress(&self) {
        if !self.diagnostics {
            return;
        }
        let message = match self.view {
            View::Start | View::Serve => "Starting virtual key",
            View::Doctor => "Checking prerequisites",
            View::Build => "Checking device builds",
            View::Reproduce => "Preparing a separate key",
            _ => return,
        };
        eprintln!("{message}…");
    }

    pub(super) fn step(&self, index: usize, total: usize, event: &Value, instruction: &str) {
        eprintln!(
            "Step {index}/{total}  {}\n  {}",
            recordings::event(event),
            clean(instruction)
        );
    }

    pub(super) fn error(&self, error: anyhow::Error) -> anyhow::Error {
        if !self.diagnostics {
            return error;
        }
        if let Some(KeyCount(n)) = error.downcast_ref::<KeyCount>() {
            return if *n == 0 {
                anyhow::anyhow!(
                    "No running keys. Start one with rsk-emu start or open the desktop with rsk-emu gui."
                )
            } else {
                anyhow::anyhow!(
                    "{n} keys are running. Run rsk-emu list and choose one with --name KEY."
                )
            };
        }
        if let Some(rejection) = error.downcast_ref::<ipc::Rejection>() {
            let hint = match rejection.code.as_str() {
                Some("busy") => "Wait for the current operation or controller to finish.",
                Some("unsupported") => "Run rsk-emu capabilities to see what this key supports.",
                Some("gap") => {
                    "Read the latest event number with rsk-emu status, then use events --after SEQ."
                }
                Some("stale") => {
                    "Inspect the current request with rsk-emu inspect before sending input."
                }
                Some("lost" | "uncertain" | "state") => {
                    "Check the key with rsk-emu status before continuing."
                }
                _ => "",
            };
            let mut reason = format!("{} · {}", text(&rejection.code), text(&rejection.message));
            if !hint.is_empty() {
                reason.push_str("\n  ");
                reason.push_str(hint);
            }
            return anyhow::anyhow!(reason);
        }
        let hint = match self.view {
            View::Start | View::Serve => {
                "Check prerequisites with rsk-emu doctor. For a key without local USB, use --export-only."
            }
            View::Build => "Check build tools with rsk-emu doctor --build.",
            View::Status
            | View::Inspect
            | View::Capabilities
            | View::Events
            | View::Panel
            | View::Prompt => {
                "Run rsk-emu list to see keys, then choose a running key with --name."
            }
            View::Action(_) => "Use rsk-emu inspect to see the key and any pending request.",
            View::Report | View::Trace | View::Compare => {
                "Choose a session folder, report.json or trace.zip."
            }
            _ => "",
        };
        let mut message = clean(&format!("{error:#}"));
        if !hint.is_empty() {
            message.push_str("\n  ");
            message.push_str(hint);
        }
        anyhow::anyhow!(message)
    }
}

fn render_for(view: View, row: &Value, color: bool, selector: &str) -> String {
    let mut doc = Document {
        selector: selector.to_owned(),
        lines: Vec::new(),
        color,
    };
    match view {
        View::Status | View::Start | View::Serve | View::Inspect | View::Reproduce => {
            doc.status(view, row)
        }
        View::Capabilities => doc.capabilities(row),
        View::Action(title) => doc.receipt(title, row),
        View::Prompt => doc.prompt(row),
        View::Panel => doc.panel(row),
        View::Devices | View::Snapshots | View::Profiles => doc.list(view, row),
        View::Entry(title) => doc.entry(title, row),
        View::Doctor => doc.doctor(row),
        View::Build => doc.build(row),
        View::Cache(op, apply) => doc.cache(op, apply, row),
        View::Events => doc.events(row),
        View::Report | View::Trace => doc.report(view, row),
        View::Compare => doc.compare(row),
        View::Plan => doc.plan(row),
        View::Follow => {
            doc.heading("Reproduction matched");
            doc.value("Steps", &row["matched"]);
            doc.value("Recording", &row["record"]);
        }
        View::Other => {}
    }
    doc.lines.join("\n")
}

struct Document {
    selector: String,
    lines: Vec<String>,
    color: bool,
}

impl Document {
    fn paint(&self, style: &str, value: &str) -> String {
        let text = clean(value);
        if self.color {
            format!("\x1b[{style}m{text}\x1b[0m")
        } else {
            text
        }
    }
    fn heading(&mut self, text: &str) {
        if !self.lines.is_empty() {
            self.lines.push(String::new())
        }
        self.lines.push(self.paint("1;36", text));
    }
    fn line(&mut self, text: &str) {
        self.lines.push(format!("  {}", clean(text)));
    }
    fn warning(&mut self, text: &str) {
        self.lines.push(format!("  {}", self.paint("33", text)));
    }
    fn field(&mut self, label: &str, value: &str) {
        if !value.is_empty() {
            self.lines.push(format!(
                "  {}  {}",
                self.paint("1", &format!("{label:<15}")),
                clean(value)
            ));
        }
    }
    fn value(&mut self, label: &str, v: &Value) {
        self.field(label, &text(v));
    }
    fn fields(&mut self, row: &Value, fields: &[(&str, &str)]) {
        for &(name, label) in fields {
            self.value(label, &row[name]);
        }
    }
    fn next(&mut self, command: &str) {
        self.field("Next", command);
    }
}

// Event text, archive descriptions and diagnostics can originate outside this machine.
fn clean(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn text(v: &Value) -> String {
    match v {
        Value::Bool(true) => "yes".into(),
        Value::Bool(false) => "no".into(),
        Value::String(s) => clean(s),
        Value::Number(n) => n.to_string(),
        Value::Array(values) => values
            .iter()
            .filter_map(Value::as_str)
            .map(clean)
            .collect::<Vec<_>>()
            .join(", "),
        Value::Null | Value::Object(_) => String::new(),
    }
}

fn rows(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn engine(v: &Value) -> &str {
    match v.as_str() {
        Some("native") => "Native",
        Some("picoem") => "Picoem",
        Some(other) => other,
        None => "—",
    }
}
fn board(v: &Value) -> &str {
    match v.as_str() {
        Some("default") => "RP2350 Button only",
        Some(profile::DISPLAY | "display") => "Touch",
        Some(profile::DISPLAY_V2) => "Touch V2",
        Some(name) => name,
        None => "—",
    }
}
fn transport(row: &Value) -> &str {
    match row["transport"].as_str() {
        Some("usbip") => "USB/IP",
        Some("usbredir") => "USB redirection",
        Some(name) => name,
        None => "—",
    }
}
