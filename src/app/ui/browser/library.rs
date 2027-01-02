// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

#[derive(Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Firmware {
    #[default]
    Builtin,
    Release,
    Preview,
    Local,
    Resume,
}

#[derive(Deserialize)]
pub(super) struct Profile {
    name: String,
    board: String,
    firmware: String,
}

impl Device {
    pub(super) fn browser_settings(&mut self, ui: &mut Ui, r: Rect) {
        let mut area = child(ui, "device-build", inset(r, 16.));
        egui::ScrollArea::vertical().show(&mut area, |ui| {
            ui.heading(self.name());
            ui.label(
                "The virtual USB bus stays in this tab. System USB/IP is available on desktop.",
            );
            ui.add_space(12.);
            metadata::device_and_build(ui, &self.status);
            ui.add_space(12.);
            if self.status["panel"] == false && ui.button("LED settings").clicked() {
                self.board.edit_led()
            }
            let actions = band(ui, 38.);
            workspace::actions(ui, self, actions, View::Workbench);
        });
        if let Some(item) = self.confirm {
            item.confirm(self, ui.ctx())
        }
        board::led_dialog(ui.ctx(), self, false);
    }
}

impl Desktop {
    pub(in super::super) fn reset_form(&mut self) {
        self.update = false;
        self.name.clear();
        self.kind = None;
        self.source = Firmware::Builtin;
        self.reference.clear();
        self.keep = self.prefs.keep;
    }
    pub(super) fn create(&mut self, ui: &mut Ui, r: Rect) {
        let kind = self.kind.unwrap_or(board::Kind::Display);
        let width = if r.width() > 760. {
            (r.width() * 0.49).clamp(380., 580.)
        } else {
            r.width()
        };
        if r.width() > width {
            self.preview.form(
                ui,
                rest(r, width),
                kind == board::Kind::Display,
                kind == board::Kind::Pico,
                "Picoem",
            );
        }
        let mut area = child(ui, "new", inset(below(cell(r, 0., width), 24.), 20.));
        egui::ScrollArea::vertical().show(&mut area,|ui|{
            ui.heading(if self.update{"Update firmware"}else{"New virtual key"});
            ui.add_space(14.);
            ui.label("Key name");
            let mut board=kind;
            ui.add_enabled_ui(!self.update,|ui|{
                ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(48).desired_width(f32::INFINITY).hint_text("workbench"));
                ui.add_space(10.);
                ui.label("Board");
                for (k,name,_) in board::CHOICES{ui.radio_value(&mut board,k,name);}
                let a=band(ui,38.);
                temporary_switch(ui,a,&mut self.keep);
            });
            self.kind=Some(board);
            ui.weak(if self.update{"The selected image replaces the firmware on the saved key. Back up any data you need first."}
            else if self.keep{"Saved in this browser on this site."}else{"This key disappears when stopped or closed."});
            ui.add_space(14.);
            ui.label("Firmware");
            for (source,name) in [(Firmware::Builtin,"RS-Key 0.5.3"),(Firmware::Release,"Release"),(Firmware::Preview,"Preview"),(Firmware::Local,"Local UF2…")]{
                if ui.radio_value(&mut self.source,source,name).clicked(){self.reference.clear();}
            }
            if matches!(self.source,Firmware::Release|Firmware::Preview){
                let preview=self.source==Firmware::Preview;
                ui.label(if preview{"Preview run and attempt"}else{"Release tag"});
                ui.add(egui::TextEdit::singleline(&mut self.reference).char_limit(48).hint_text(if preview{"12345:1"}else{"v0.5.3"}));
            }
            let name=self.name.trim().to_owned();
            let valid=!name.is_empty() && name.chars().all(|c|c.is_alphanumeric()||matches!(c,'-'|'_'));
            if !valid && !name.is_empty(){ui.colored_label(tone(ui,BAD),"Use letters, digits, hyphens or underscores.");}
            ui.add_space(14.);
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(valid,egui::Button::new(if self.update{"Replace firmware"}else if self.source==Firmware::Local{"Choose UF2…"}else{"Start key"})).clicked(){
                    self.start(&name,board,self.keep,self.source,self.update);
                }
                if ui.button("Library").clicked(){self.page=Page::Library;}
            });
        });
    }

    pub(super) fn library_rows(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Saved keys");
        if self.saved.is_empty() {
            ui.weak("Turn off Temporary key when creating a key to keep it here.");
        }
        let mut next = None;
        for profile in &self.saved {
            let path = PathBuf::from(&profile.name);
            let active = self.devices.get(&path).is_some_and(Device::active);
            let kind = match profile.board.as_str() {
                "display" => board::Kind::Display,
                "token2-pico" => board::Kind::Pico,
                "default" => board::Kind::One,
                _ => continue,
            };
            ui.separator();
            ui.strong(&profile.name);
            ui.weak(&profile.firmware);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Open").clicked() {
                    next = Some((path.clone(), kind, false));
                }
                if ui
                    .add_enabled(!active, egui::Button::new("Update firmware…"))
                    .clicked()
                {
                    next = Some((path, kind, true));
                }
            });
        }
        if let Some((path, kind, update)) = next {
            let name = path.to_string_lossy().into_owned();
            if update {
                self.reset_form();
                self.update = true;
                self.name = name;
                self.keep = true;
                self.kind = Some(kind);
                self.page = Page::New;
            } else if self
                .devices
                .get(&path)
                .is_some_and(|d| d.active() && !d.temporary())
            {
                self.select(path);
            } else {
                self.start(&name, kind, true, Firmware::Resume, false);
            }
            return true;
        }
        ui.add_space(16.);
        ui.heading("This session");
        self.key_list(ui);
        false
    }

    pub(super) fn library_page(&mut self, ui: &mut Ui, r: Rect) {
        let mut body = child(ui, "library", inset(below(r, 22.), 18.));
        egui::ScrollArea::vertical().show(&mut body, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(matches!(self.page, Page::Library), "Library")
                    .clicked()
                {
                    self.page = Page::Library;
                }
                if ui
                    .selectable_label(matches!(self.page, Page::Recordings), "Recordings")
                    .clicked()
                {
                    self.page = Page::Recordings;
                }
            });
            ui.separator();
            if matches!(self.page, Page::Recordings) {
                ui.weak("Recordings in this tab");
                let mut next = None;
                for (path, d) in &self.devices {
                    for (n, item) in d.finished.iter().enumerate() {
                        if ui
                            .button(format!("{} · #{} · {} events", d.name(), n + 1, item.len()))
                            .clicked()
                        {
                            next = Some((path.clone(), n))
                        }
                    }
                }
                if let Some((path, n)) = next {
                    self.select(path.clone());
                    if let Some(d) = self.devices.get_mut(&path) {
                        d.playback = Some(n);
                        d.tab = Tab::Tests;
                    }
                }
            } else {
                self.library_rows(ui);
            }
        });
    }
}
