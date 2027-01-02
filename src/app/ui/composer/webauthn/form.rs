// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;
use options::*;

#[derive(Default)]
pub(super) struct Editor {
    create: DraftForm,
    get: DraftForm,
    pub login: bool,
    confirmed: Option<[u8; 32]>,
}
#[derive(Default)]
struct DraftForm {
    origin: String,
    options: Options,
    preset: usize,
    json: Option<String>,
    order: Option<String>,
}

const PRESETS: &[&str] = &[
    "Standard passkey",
    "Hardware security key",
    "Passwordless authentication",
    "Discoverable credential",
    "User verification required",
    "Attestation testing",
    "Post-quantum credential",
    "Composite ML-DSA (draft)",
];
const POLICY: &[&str] = &["preferred", "required", "discouraged"];

fn algorithm(alg: i32) -> Algorithm {
    Algorithm {
        r#type: "public-key".into(),
        alg,
    }
}
fn descriptor(id: String) -> Descriptor {
    Descriptor {
        r#type: "public-key".into(),
        id,
        transports: vec!["usb".into()],
    }
}
fn field(ui: &mut Ui, name: &str, value: &mut String) {
    layout::text(ui, name, value, true);
}

fn choice(ui: &mut Ui, name: &str, value: &mut String, choices: &[&str]) {
    layout::select(ui, name, &value.clone(), |ui| {
        for &s in choices {
            ui.selectable_value(value, s.to_owned(), s);
        }
    });
}
fn check<T>(ui: &mut Ui, label: &str, slot: &mut Option<T>, init: impl FnOnce() -> T) {
    let mut on = slot.is_some();
    if ui.checkbox(&mut on, label).changed() {
        *slot = on.then(init);
    }
}

impl DraftForm {
    fn init(&mut self, login: bool) -> Result<()> {
        if !self.origin.is_empty() {
            return Ok(());
        }
        let mut data = Options {
            challenge: fresh()?,
            timeout: timeout(),
            ..Default::default()
        };
        if login {
            data.rp_id = Some("localhost".into());
            data.user_verification = Some("preferred".into());
        } else {
            data.rp = Some(Rp {
                id: "localhost".into(),
                name: "RS-Key Playground".into(),
            });
            data.user = Some(User {
                id: fresh()?,
                name: "alex".into(),
                display_name: "Alex".into(),
            });
            data.extensions.cred_props = Some(true);
        }
        self.options = data;
        self.origin = "https://localhost".into();
        if !login {
            self.apply_preset();
        }
        Ok(())
    }
    fn apply_preset(&mut self) {
        let mut selection = Selection::default();
        let mut algs = vec![-7, -257, -8];
        self.options.hints.clear();
        if matches!(self.preset, 1 | 5 | 6 | 7) {
            selection.authenticator_attachment = Some("cross-platform".into());
        }
        match self.preset {
            1 => {
                selection.resident_key = "discouraged".into();
                self.options.hints.push("security-key".into());
            }
            2 => {
                selection.resident_key = "required".into();
                selection.user_verification = "required".into();
            }
            3 => selection.resident_key = "required".into(),
            4 => selection.user_verification = "required".into(),
            6 => algs = vec![-48, -49, -50],
            7 => algs = vec![-54, -55, -56, -57, -58],
            _ => {}
        }
        self.options.pub_key_cred_params = Some(algs.into_iter().map(algorithm).collect());
        self.options.attestation = Some(if self.preset == 5 { "direct" } else { "none" }.into());
        self.options.authenticator_selection = Some(selection);
        self.order = None;
    }
    fn fields(&mut self, ui: &mut Ui, login: bool, records: &[Record]) -> Result<()> {
        let mut valid = true;
        if login {
            layout::text(ui, "Test origin", &mut self.origin, false);
            if let (Some(rp), Some(uv)) =
                (&mut self.options.rp_id, &mut self.options.user_verification)
            {
                layout::pair(
                    ui,
                    "site",
                    |ui| layout::text(ui, "RP ID", rp, false),
                    |ui| choice(ui, "User verification", uv, POLICY),
                );
            } else if let Some(rp) = &mut self.options.rp_id {
                layout::text(ui, "RP ID", rp, false);
            } else if let Some(uv) = &mut self.options.user_verification {
                choice(ui, "User verification", uv, POLICY);
            }
        } else {
            let old = self.preset;
            layout::pair(
                ui,
                "defaults",
                |ui| {
                    layout::select(
                        ui,
                        "Preset",
                        PRESETS.get(old).copied().unwrap_or("Custom"),
                        |ui| {
                            for (n, title) in PRESETS.iter().enumerate() {
                                ui.selectable_value(&mut self.preset, n, *title);
                            }
                        },
                    );
                },
                |ui| layout::text(ui, "Test origin", &mut self.origin, false),
            );
            if self.preset != old {
                self.apply_preset();
            }
            ui.add_space(4.);
            if let Some(rp) = &mut self.options.rp {
                layout::pair(
                    ui,
                    "relying party",
                    |ui| layout::text(ui, "RP ID", &mut rp.id, false),
                    |ui| layout::text(ui, "RP name", &mut rp.name, false),
                );
            }
            if let Some(user) = &mut self.options.user {
                layout::section(ui, "Account", Icon::Key);
                layout::pair(
                    ui,
                    "user",
                    |ui| layout::text(ui, "Username", &mut user.name, false),
                    |ui| layout::text(ui, "Display name", &mut user.display_name, false),
                );
                ui.add_space(4.);
                if layout::generated(ui, "User ID · Base64URL", &mut user.id, "New user ID") {
                    user.id = fresh()?;
                }
            }
            layout::section(ui, "Authenticator", Icon::Chip);
            if let Some(algs) = &mut self.options.pub_key_cred_params {
                let entry = self.order.get_or_insert_with(|| {
                    algs.iter()
                        .map(|a| a.alg.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                let before = entry.clone();
                field(ui, "COSE algorithms · in order", entry);
                match entry
                    .split(',')
                    .map(|s| s.trim().parse::<i32>().map(algorithm))
                    .collect::<std::result::Result<Vec<_>, _>>()
                {
                    Ok(params) if before != *entry => {
                        *algs = params;
                        self.preset = PRESETS.len();
                    }
                    Ok(_) => {}
                    Err(_) => valid = false,
                }
            }
            if let Some(s) = &mut self.options.authenticator_selection {
                layout::pair(
                    ui,
                    "policy",
                    |ui| choice(ui, "Resident key", &mut s.resident_key, POLICY),
                    |ui| choice(ui, "User verification", &mut s.user_verification, POLICY),
                );
                check(
                    ui,
                    "Cross-platform attachment",
                    &mut s.authenticator_attachment,
                    || "cross-platform".into(),
                );
            }
            if let Some(a) = &mut self.options.attestation {
                choice(ui, "Attestation", a, &["none", "direct", "indirect"]);
            }
        }
        layout::section(ui, "Request options", Icon::Settings);
        let list = if login {
            &mut self.options.allow_credentials
        } else {
            &mut self.options.exclude_credentials
        };
        ui.collapsing(
            if login {
                "Allow credentials · empty for account selection"
            } else {
                "Exclude credentials"
            },
            |ui| {
                let list = list.get_or_insert_with(Vec::new);
                if ui.button("Clear list").clicked() {
                    list.clear();
                }
                for r in records.iter().filter(|r| r.origin == self.origin) {
                    let id = URL_SAFE_NO_PAD.encode(&r.id);
                    let mut selected = list.iter().any(|d| d.id == id);
                    if ui
                        .checkbox(&mut selected, format!("{} · COSE {}", r.name, r.key.alg))
                        .changed()
                    {
                        list.retain(|d| d.id != id);
                        if selected {
                            list.push(descriptor(id));
                        }
                    }
                }
                for item in list.iter_mut() {
                    field(ui, "Credential ID · Base64URL", &mut item.id);
                    let mut transports = item.transports.join(",");
                    field(ui, "Transports · comma separated", &mut transports);
                    item.transports = csv(&transports);
                }
                if list.len() < 128 && ui.button("Add ID").clicked() {
                    list.push(descriptor(String::new()));
                }
            },
        );
        let mut hints = self.options.hints.join(",");
        field(ui, "Client hints · comma separated", &mut hints);
        self.options.hints = csv(&hints);
        if layout::generated(
            ui,
            "Challenge · Base64URL",
            &mut self.options.challenge,
            "New challenge",
        ) {
            self.options.challenge = fresh()?;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Timeout in ms");
            ui.add(egui::DragValue::new(&mut self.options.timeout));
        });
        ui.collapsing("Extensions", |ui| {
            extensions(ui, &mut self.options.extensions, login)
        });
        ensure!(valid, "Enter COSE IDs separated by commas");
        Ok(())
    }
}
fn csv(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn extensions(ui: &mut Ui, ext: &mut Extensions, login: bool) {
    if login {
        ui.checkbox(ext.get_cred_blob.get_or_insert(false), "getCredBlob");
    } else {
        ui.checkbox(ext.cred_props.get_or_insert(false), "credProps");
        ui.checkbox(
            ext.hmac_create_secret.get_or_insert(false),
            "hmacCreateSecret",
        );
        check(ui, "credBlob", &mut ext.cred_blob, String::new);
        if let Some(blob) = &mut ext.cred_blob {
            field(ui, "Blob · Base64URL", blob);
        }
    }
    check(ui, "PRF", &mut ext.prf, Prf::default);
    if let Some(prf) = &mut ext.prf {
        check(ui, "Evaluate", &mut prf.eval, Salts::default);
        if let Some(s) = &mut prf.eval {
            field(ui, "First input · Base64URL", &mut s.first);
            check(ui, "Use second input", &mut s.second, String::new);
            if let Some(v) = &mut s.second {
                field(ui, "Second input · Base64URL", v);
            }
        }
    }
    check(ui, "largeBlob", &mut ext.large_blob, || {
        if login {
            LargeBlob::Read(true)
        } else {
            LargeBlob::Support("preferred".into())
        }
    });
    if let Some(blob) = &mut ext.large_blob {
        if login {
            let mut write = matches!(blob, LargeBlob::Write(_));
            if ui.checkbox(&mut write, "Write").changed() {
                *blob = if write {
                    LargeBlob::Write(String::new())
                } else {
                    LargeBlob::Read(true)
                };
            }
            if let LargeBlob::Write(data) = blob {
                ui.label("Data · Base64URL");
                ui.add(
                    egui::TextEdit::multiline(data)
                        .char_limit(90_000)
                        .desired_rows(2),
                );
            }
        } else if let LargeBlob::Support(mode) = blob {
            choice(ui, "Support", mode, &["preferred", "required"]);
        }
    }
}

impl Editor {
    fn active(&mut self) -> &mut DraftForm {
        if self.login {
            &mut self.get
        } else {
            &mut self.create
        }
    }
    pub fn choose(&mut self, record: &Record) -> Result<()> {
        self.login = true;
        if self.get.origin.is_empty() {
            self.get.options.challenge = fresh()?;
        }
        self.get.origin = record.origin.clone();
        self.get.options.rp_id = Some(record.rp.clone());
        if self.get.options.timeout == 0 {
            self.get.options.timeout = timeout();
        }
        self.get.options.allow_credentials =
            Some(vec![descriptor(URL_SAFE_NO_PAD.encode(&record.id))]);
        self.get
            .options
            .user_verification
            .get_or_insert_with(|| "preferred".into());
        self.get.json = None;
        self.confirmed = None;
        Ok(())
    }
    pub fn rotate(&mut self) -> Result<()> {
        let draft = self.active();
        draft.options.challenge = fresh()?;
        draft.json = None;
        self.confirmed = None;
        Ok(())
    }
    pub fn confirm(&mut self, ui: &mut Ui, name: &str) -> bool {
        let draft = self.active();
        let Ok(data) = serde_json::to_vec(&(&draft.options, &draft.origin, name)) else {
            return false;
        };
        let identity = sha256(&data);
        let mut confirm = self.confirmed == Some(identity);
        ui.checkbox(&mut confirm, format!("Replace the large blob on {name}"));
        self.confirmed = confirm.then_some(identity);
        confirm
    }
    pub fn show(&mut self, ui: &mut Ui, records: &[Record]) -> Result<Prepared> {
        let was = self.login;
        let json = self.active().json.is_some();
        let wide = ui.available_width() >= 380.;
        let r = band(ui, if wide { 36. } else { 80. });
        let action = if wide {
            cell(r, 0., (r.width() - 16.) * 0.5)
        } else {
            row(r, 0., 36.)
        };
        let edit = if wide { tail(r, 108.) } else { footer(r, 36.) };
        let variants = [(false, "Create passkey"), (true, "Authenticate")];
        dropdown(
            ui,
            action,
            "operation",
            if was { variants[1].1 } else { variants[0].1 },
            |ui| {
                for (v, name) in variants {
                    ui.selectable_value(&mut self.login, v, name);
                }
            },
        );
        let switch = button(
            ui,
            edit,
            if json { "Show form" } else { "Edit JSON" },
            Icon::None,
        )
        .clicked();
        ui.add_space(8.);
        if was != self.login {
            self.confirmed = None;
        }
        let login = self.login;
        let draft = self.active();
        draft.init(login)?;

        let opened = switch && draft.json.is_none();
        if opened {
            draft.json = Some(serde_json::to_string_pretty(&draft.options)?);
        }
        if let Some(text) = &mut draft.json {
            layout::text(ui, "Test origin", &mut draft.origin, false);
            layout::caption(ui, "Public key options · JSON");
            ui.add(
                egui::TextEdit::multiline(text)
                    .code_editor()
                    .desired_rows(12)
                    .desired_width(f32::INFINITY)
                    .char_limit(524288),
            );
            draft.options = serde_json::from_str(text).map_err(|e| {
                anyhow::anyhow!(
                    "Check fields and types near line {}, column {}",
                    e.line(),
                    e.column()
                )
            })?;
            draft.preset = PRESETS.len();
            draft.order = None;
            if switch && !opened {
                draft.json = None;
            }
        } else {
            draft.fields(ui, login, records)?;
            ui.collapsing("Preview JSON", |ui| {
                if let Ok(data) = serde_json::to_string_pretty(&draft.options) {
                    ui.add(egui::Label::new(egui::RichText::new(data).font(mono())).wrap());
                }
            });
        }
        draft.options.prepare(!login, &draft.origin)
    }
}
