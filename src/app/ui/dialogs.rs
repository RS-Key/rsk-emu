// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Folder,
}

pub(super) fn browse(ctx: &egui::Context, kind: Kind) -> Job<Option<String>> {
    Job::spawn(ctx, move || pick(kind))
}
pub(super) fn pick(kind: Kind) -> Result<Option<String>> {
    let output = choose(kind).context("Cannot open a file chooser. Enter the path directly")?;
    if !output.status.success() {
        if output.status.code() == Some(1)
            && (output.stderr.is_empty()
                || String::from_utf8_lossy(&output.stderr).contains("(-128)"))
        {
            return Ok(None);
        }
        bail!("File chooser unavailable. Enter the path directly.")
    }
    let path = String::from_utf8(output.stdout)?;
    Ok(field(path.trim_end_matches(['\n', '\r'])))
}

#[cfg(target_os = "macos")]
fn choose(kind: Kind) -> std::io::Result<std::process::Output> {
    Command::new("/usr/bin/osascript")
        .args([
            "-e",
            match kind {
                Kind::File => "POSIX path of (choose file)",
                Kind::Folder => "POSIX path of (choose folder)",
            },
        ])
        .output()
}
#[cfg(windows)]
fn choose(kind: Kind) -> std::io::Result<std::process::Output> {
    let dialog = match kind {
        Kind::File => {
            "$d=New-Object Windows.Forms.OpenFileDialog; if ($d.ShowDialog() -eq 'OK') { $d.FileName }"
        }
        Kind::Folder => {
            "$d=New-Object Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }"
        }
    };
    crate::child::command("powershell.exe").args(["-NoProfile","-STA","-Command",
        &format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); Add-Type -AssemblyName System.Windows.Forms; {dialog}")]).output()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn choose(kind: Kind) -> std::io::Result<std::process::Output> {
    let mut chooser = Command::new("zenity");
    chooser.arg("--file-selection");
    if kind == Kind::Folder {
        chooser.arg("--directory");
    }
    match chooser.output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Command::new("kdialog")
            .arg(if kind == Kind::File {
                "--getopenfilename"
            } else {
                "--getexistingdirectory"
            })
            .output(),
        result => result,
    }
}
#[derive(Default)]
pub(super) struct Recording {
    file: String,
    browse: Option<Job<Option<String>>>,
    load: Option<Job<inspector::Inspector>>,
    error: String,
    pub closed: bool,
}
impl Recording {
    pub fn from_path(ctx: &egui::Context, path: PathBuf) -> Self {
        let mut dialog = Self {
            file: path.display().to_string(),
            ..Default::default()
        };
        dialog.read(ctx, path);
        dialog
    }

    pub fn dropped(ctx: &egui::Context, files: &[egui::DroppedFile]) -> Self {
        if let [file] = files
            && let Some(path) = &file.path
        {
            return Self::from_path(ctx, path.clone());
        }
        Self {
            error: "Choose one recording file or folder.".into(),
            ..Default::default()
        }
    }

    pub fn read(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.error.clear();
        self.load = Some(Job::spawn(ctx, move || {
            inspector::Inspector::from_report(&path)
        }));
    }

    pub fn poll(&mut self) -> Option<inspector::Inspector> {
        if let Some(result) = Job::take(&mut self.load) {
            match result {
                Ok(report) => return Some(report),
                Err(e) => self.error = e.to_string(),
            }
        }
        None
    }

    pub fn busy(&self) -> bool {
        self.load.is_some() || self.browse.is_some()
    }

    pub fn inline(&mut self, ui: &mut Ui, head: Rect) {
        if let Some(result) = Job::take(&mut self.browse) {
            match result {
                Ok(Some(file)) => {
                    self.read(ui.ctx(), PathBuf::from(&file));
                    self.file = file;
                }
                Ok(None) => (),
                Err(e) => self.error = e.to_string(),
            }
        }
        let r = band(ui, 34.);
        let mut slot = child(ui, "recording-path", head.union(r));
        if self.busy() {
            slot.disable();
        }
        let field = cell(r, 0., r.width() - 98.);
        let response = input(
            &mut slot,
            field,
            &mut self.file,
            "Paste a path to a report folder, JSON file or ZIP archive",
        );
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        for (offset, name, kind) in [
            (0., "Open file…", Kind::File),
            (124., "Open folder…", Kind::Folder),
        ] {
            if button(
                &mut slot,
                cell(head, head.width() - 240. + offset, 116.),
                name,
                Icon::Folder,
            )
            .clicked()
            {
                self.browse = Some(browse(ui.ctx(), kind));
            }
        }
        if self.file.is_empty() {
            slot.disable();
        }
        if (control(&mut slot, tail(r, 90.), "Open", Icon::Arrow, PRIMARY).clicked() || enter)
            && !self.busy()
            && !self.file.is_empty()
        {
            self.read(ui.ctx(), PathBuf::from(&self.file));
        }
        if self.load.is_some() {
            ui.label("Reading recording…");
        } else if !self.error.is_empty() {
            ui.colored_label(tone(ui, BAD), &self.error);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<inspector::Inspector> {
        if let Some(report) = self.poll() {
            return Some(report);
        }
        if let Some(result) = Job::take(&mut self.browse) {
            match result {
                Ok(Some(file)) => self.file = file,
                Ok(None) => (),
                Err(e) => self.error = e.to_string(),
            }
        }
        let modal = dialog(ctx, "open-report").show(ctx, |ui| {
            ui.set_width(490.);
            if modal_title(ui, "Open recording") {
                self.closed = true;
            }
            ui.add_enabled_ui(!self.busy(), |ui| {
                ui.add_space(8.);
                ui.label("Choose a report folder, JSON file or ZIP archive.");
                let field = band(ui, 34.);
                input(ui, field, &mut self.file, "Recording path");
                if !self.error.is_empty() {
                    ui.colored_label(tone(ui, BAD), &self.error);
                }
                ui.add_space(8.);
                let actions = band(ui, 36.);
                for (offset, name, kind) in [
                    (0., "Choose file…", Kind::File),
                    (128., "Choose folder…", Kind::Folder),
                ] {
                    if button(ui, cell(actions, offset, 120.), name, Icon::None).clicked() {
                        self.browse = Some(browse(ctx, kind));
                    }
                }
                if button(
                    ui,
                    cell(actions, actions.width() - 172., 80.),
                    "Cancel",
                    Icon::None,
                )
                .clicked()
                {
                    self.closed = true;
                }
                let open = tail(actions, 84.);
                let mut launch = child(ui, "open", open);
                if self.file.is_empty() {
                    launch.disable();
                }
                if control(&mut launch, open, "Open", Icon::None, PRIMARY).clicked() {
                    self.read(ctx, PathBuf::from(&self.file));
                }
            });
            if self.load.is_some() {
                ui.label("Reading recording…");
            }
        });
        self.closed |= modal.should_close();
        None
    }
}
