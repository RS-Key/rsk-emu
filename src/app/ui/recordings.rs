// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

use std::{fs, io::ErrorKind, time::SystemTime};

struct Entry {
    path: PathBuf,
    modified: SystemTime,
    bytes: u64,
}

fn list(root: &Path) -> Result<Vec<Entry>> {
    let folders = match fs::read_dir(root) {
        Ok(folders) => folders,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut entries = Vec::new();
    for folder in folders {
        let folder = folder?;
        if !folder.file_type()?.is_dir() {
            continue;
        }
        let path = folder.path().join("report.json");
        let meta = match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => meta,
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        entries.push(Entry {
            path,
            modified: meta.modified()?,
            bytes: meta.len(),
        });
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.modified));
    Ok(entries)
}

pub(super) fn age(time: SystemTime) -> String {
    let seconds = time.elapsed().unwrap_or_default().as_secs();
    match seconds {
        0..60 => "Just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        86400..172800 => "1 day ago".into(),
        _ => format!("{} days ago", seconds / 86400),
    }
}

#[derive(Default)]
pub(super) struct Browser {
    entries: Vec<Entry>,
    scan: Option<Job<Vec<Entry>>>,
    error: String,
    open: dialogs::Recording,
    scanned: bool,
}

impl Browser {
    #[cfg(test)]
    pub(super) fn fixture(root: &Path) -> Self {
        Self {
            entries: list(root).unwrap(),
            scanned: true,
            ..Default::default()
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        devices: &BTreeMap<PathBuf, Device>,
    ) -> Option<inspector::Inspector> {
        if let Some(report) = self.open.poll() {
            return Some(report);
        }
        if let Some(result) = Job::take(&mut self.scan) {
            match result {
                Ok(entries) => self.entries = entries,
                Err(e) => self.error = format!("Could not list recordings: {e}"),
            }
        }
        sections::panel(ui, "Open recording", |ui, head| self.open.inline(ui, head));
        let mut saved = self
            .entries
            .iter()
            .filter(|entry| {
                !devices.values().any(|d| {
                    d.recording()
                        && d.status["record"].as_str().map(Path::new) == entry.path.parent()
                })
            })
            .peekable();
        sections::panel(ui, "Saved recordings", |ui, head| {
            let refresh = button(ui, tail(head, 106.), "Refresh", Icon::Refresh);
            if self.scan.is_none() && (!self.scanned || refresh.clicked()) {
                self.scanned = true;
                self.error.clear();
                self.scan = Some(Job::spawn(ui.ctx(), || list(&capture::output(None)?)));
            }
            if !self.error.is_empty() {
                ui.colored_label(tone(ui, BAD), &self.error);
            } else if self.scan.is_some() {
                ui.label("Looking for recordings…");
            } else if saved.peek().is_none() {
                let r = band(ui, 32.);
                label(
                    ui,
                    r,
                    "No recordings yet. Start one in Tests or Timeline with a running key.",
                    body(),
                    SUB,
                );
            }
            for entry in saved {
                let r = band(ui, 56.);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let mut slot = child(ui, &entry.path, r);
                if self.open.busy() {
                    slot.disable();
                }
                let name = entry
                    .path
                    .parent()
                    .and_then(Path::file_name)
                    .unwrap_or_default()
                    .to_string_lossy();
                icon(ui, r.left_center() + vec2(8., 0.), Icon::Clock, SUB);
                let text = cell(r, 32., r.width() - 212.);
                label(
                    ui,
                    row(text, 4., 24.),
                    format!(
                        "{}   ·   {} KiB",
                        age(entry.modified),
                        entry.bytes.div_ceil(1024)
                    ),
                    strong(14.),
                    INK,
                );
                label(ui, row(text, 27., 22.), name, mono(), SUB);
                if button(
                    &mut slot,
                    tail(row(r, 11., 34.), 166.),
                    "Open in Timeline",
                    Icon::Timeline,
                )
                .clicked()
                {
                    self.open.read(ui.ctx(), entry.path.clone());
                }
            }
        });
        None
    }
}
