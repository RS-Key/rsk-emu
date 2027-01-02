// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;
use rsk_fido::consts as ctap;
use rsk_usb::{
    ccid::{HEADER, MAX_CCID_MSG},
    ctaphid::CTAP_MAX_MESSAGE,
};

pub(super) fn hex(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in data {
        let _ = write!(out, "{b:02X} ");
    }
    out.pop();
    out
}

fn bytes(text: &str, limit: usize) -> Result<Vec<u8>> {
    ensure!(text.len() <= limit * 4 + 32, "Input too long");
    let digits: Vec<_> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    ensure!(
        digits.len().is_multiple_of(2) && digits.len() / 2 <= limit,
        "Enter complete hex bytes within the message limit"
    );
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|d| {
            let s = std::str::from_utf8(d).context("Use ASCII hex")?;
            ensure!(d.iter().all(u8::is_ascii_hexdigit), "Use hex digits only");
            Ok(u8::from_str_radix(s, 16)?)
        })
        .collect()
}

fn vendor(bcd: Option<u16>) -> Result<u8> {
    match bcd {
        None | Some(0) => anyhow::bail!("Read USB bcdDevice before sending a vendor command"),
        Some(1..0x0c1b) => Ok(0x41),
        _ => Ok(ctap::CTAP_VENDOR),
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    #[default]
    Ctap,
    WebAuthn,
    OpenPgp,
    Piv,
    Oath,
    Raw,
}
impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ctap => "CTAP2",
            Self::WebAuthn => "WebAuthn",
            Self::OpenPgp => "OpenPGP",
            Self::Piv => "PIV",
            Self::Oath => "OATH",
            Self::Raw => "Raw",
        }
    }
    fn aid(self) -> Option<&'static [u8]> {
        match self {
            Self::OpenPgp => Some(&[0xd2, 0x76, 0, 1, 0x24, 1]),
            Self::Piv => Some(&[0xa0, 0, 0, 3, 8, 0, 0, 0x10, 0]),
            Self::Oath => Some(&[0xa0, 0, 0, 5, 0x27, 0x21, 1]),
            _ => None,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Ctap {
    #[default]
    Info,
    Make,
    Get,
    Pin,
    Manage,
    Config,
    Vendor,
}
impl Ctap {
    fn label(self) -> &'static str {
        match self {
            Self::Info => "GetInfo",
            Self::Make => "MakeCredential",
            Self::Get => "GetAssertion",
            Self::Pin => "ClientPIN",
            Self::Manage => "Credential Management",
            Self::Config => "Config",
            Self::Vendor => "Vendor",
        }
    }
    fn code(self, bcd: Option<u16>) -> Result<u8> {
        Ok(match self {
            Self::Info => ctap::CTAP_GET_INFO,
            Self::Make => ctap::CTAP_MAKE_CREDENTIAL,
            Self::Get => ctap::CTAP_GET_ASSERTION,
            Self::Pin => ctap::CTAP_CLIENT_PIN,
            Self::Manage => ctap::CTAP_CREDENTIAL_MGMT,
            Self::Config => ctap::CTAP_CONFIG,
            Self::Vendor => vendor(bcd)?,
        })
    }
    fn templates(self) -> &'static [(u64, &'static str)] {
        match self {
            Self::Pin => &[
                (1, "Get PIN retries"),
                (2, "Get key agreement"),
                (3, "Set PIN"),
                (4, "Change PIN"),
                (ctap::CP_GET_PIN_TOKEN, "Get PIN token"),
                (6, "Get token with UV"),
                (7, "Get UV retries"),
                (
                    ctap::CP_GET_PIN_UV_TOKEN_USING_PIN,
                    "Get token with PIN and permissions",
                ),
            ],
            Self::Manage => &[
                (ctap::CM_GET_CREDS_METADATA, "Get credential metadata"),
                (ctap::CM_ENUMERATE_RPS_BEGIN, "Enumerate sites"),
                (ctap::CM_ENUMERATE_RPS_NEXT, "Next site"),
                (ctap::CM_ENUMERATE_CREDS_BEGIN, "Enumerate credentials"),
                (ctap::CM_ENUMERATE_CREDS_NEXT, "Next credential"),
                (ctap::CM_DELETE_CREDENTIAL, "Delete credential"),
                (ctap::CM_UPDATE_USER_INFO, "Update user"),
            ],
            Self::Config => &[
                (ctap::CONFIG_ENABLE_EA, "Enable enterprise attestation"),
                (ctap::CONFIG_TOGGLE_ALWAYS_UV, "Toggle always UV"),
                (ctap::CONFIG_SET_MIN_PIN, "Set minimum PIN length"),
                (ctap::CONFIG_VENDOR, "Vendor configuration"),
            ],
            Self::Vendor => &[
                (ctap::VENDOR_MSE, "MSE"),
                (ctap::VENDOR_BACKUP_EXPORT, "Backup export"),
                (ctap::VENDOR_BACKUP_LOAD, "Backup load"),
                (ctap::VENDOR_BACKUP_FINALIZE, "Backup finalize"),
                (ctap::VENDOR_BACKUP_STATE, "Backup state"),
                (ctap::VENDOR_UNLOCK, "Unlock"),
                (ctap::VENDOR_AUDIT_READ, "Audit read"),
                (ctap::VENDOR_AUDIT_CHECKPOINT, "Audit checkpoint"),
                (ctap::VENDOR_ATT_IMPORT, "Attestation import"),
                (ctap::VENDOR_ATT_CLEAR, "Attestation clear"),
                (ctap::VENDOR_ATT_STATE, "Attestation state"),
                (ctap::VENDOR_CONFIG_WRITE, "Configuration write"),
                (ctap::VENDOR_CONFIG_READ, "Configuration read"),
                (ctap::VENDOR_AUDIT_CONFIG, "Audit configuration"),
                (ctap::VENDOR_CONFIG_COMMANDS, "Configuration commands"),
                // A loaded image may support these even when our host build omits the PQC constants.
                (0x10, "PQ generate · PQC firmware"),
                (0x11, "PQ stage · PQC firmware"),
                (0x12, "PQ install · PQC firmware"),
                (0x13, "PQ clear · PQC firmware"),
                (0x14, "PQ status · PQC firmware"),
            ],
            Self::Info | Self::Make | Self::Get => &[],
        }
    }

    fn template(self, id: u64) -> String {
        match self {
            Self::Info => String::new(),
            Self::Make | Self::Get => "A0".into(),
            Self::Pin => format!("A2 01 02 02 {id:02X}"),
            Self::Config if id == ctap::CONFIG_VENDOR => "A1 01 18 FF".into(),
            Self::Manage | Self::Config | Self::Vendor => format!("A1 01 {id:02X}"),
        }
    }
}

#[derive(Default, PartialEq, Clone, Copy)]
enum CardOp {
    #[default]
    Select,
    Read,
    Version,
    List,
    Add,
    Delete,
    Certificate,
    Metadata,
    Public,
}
impl CardOp {
    fn label(self) -> &'static str {
        match self {
            Self::Select => "Select application",
            Self::Read => "Read data object",
            Self::Version => "Get version",
            Self::List => "List accounts",
            Self::Add => "Add test TOTP",
            Self::Delete => "Remove account",
            Self::Certificate => "Read certificate",
            Self::Metadata => "Slot metadata",
            Self::Public => "Read public key",
        }
    }
}

pub(super) struct Draft {
    pub family: Family,
    command: Ctap,
    card: CardOp,
    slot: u8,
    tag: String,
    account: String,
    cbor: String,
    raw: String,
    apdu: bool,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            family: Family::Ctap,
            command: Ctap::Info,
            card: CardOp::Select,
            slot: 0x9a,
            tag: "006E".into(),
            account: "Example:test".into(),
            cbor: String::new(),
            raw: "04".into(),
            apdu: false,
        }
    }
}

pub(super) struct Plan {
    pub apdu: bool,
    pub frames: VecDeque<Vec<u8>>,
    pub confirm: bool,
    pub public: bool,
    pub label: &'static str,
}

fn select(aid: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0, 0xa4, 4, 0, u8::try_from(aid.len())?];
    out.extend(aid);
    out.push(0);
    Ok(out)
}

impl Draft {
    pub fn family(&mut self, f: Family) {
        if self.family != f {
            self.family = f;
            self.card = CardOp::Select;
            self.slot = if f == Family::OpenPgp { 0xb6 } else { 0x9a };
        }
    }
    fn card_bytes(&self) -> Result<Vec<u8>> {
        Ok(match self.card {
            CardOp::Read => {
                let [hi, lo]: [u8; 2] = bytes(&self.tag, 2)?
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("A data tag is two bytes"))?;
                vec![0, 0xca, hi, lo, 0]
            }
            CardOp::Public => vec![0, 0x47, 0x81, 0, 2, self.slot, 0, 0],
            CardOp::Version => vec![0, 0xfd, 0, 0, 0],
            CardOp::Metadata => vec![0, 0xf7, 0, self.slot, 0],
            CardOp::Certificate => {
                let tag = match self.slot {
                    0x9a => 5,
                    0x9c => 10,
                    0x9d => 11,
                    0x9e => 1,
                    _ => anyhow::bail!("Choose a PIV slot"),
                };
                vec![0, 0xcb, 0x3f, 0xff, 5, 0x5c, 3, 0x5f, 0xc1, tag, 0]
            }
            CardOp::List => vec![0, 0xa1, 0, 0, 0],
            CardOp::Add | CardOp::Delete => {
                ensure!(
                    (1..=64).contains(&self.account.len()),
                    "Enter a test account name, up to 64 bytes"
                );
                let put = self.card == CardOp::Add;
                let mut payload = vec![0x71, u8::try_from(self.account.len())?];
                payload.extend(self.account.as_bytes());
                if put {
                    payload.extend([0x73, 22, 0x21, 6]);
                    payload.extend(b"12345678901234567890");
                }
                let mut out = vec![
                    0,
                    if put { 1 } else { 2 },
                    0,
                    0,
                    u8::try_from(payload.len())?,
                ];
                out.extend(payload);
                out
            }
            CardOp::Select => anyhow::bail!("Missing application"),
        })
    }

    pub fn plan(&self, bcd: Option<u16>) -> Result<Plan> {
        let mut frames = VecDeque::new();
        if let Some(aid) = self.family.aid() {
            frames.push_back(select(aid)?);
            if self.card != CardOp::Select {
                frames.push_back(self.card_bytes()?);
            }
            return Ok(Plan {
                apdu: true,
                frames,
                confirm: matches!(self.card, CardOp::Add | CardOp::Delete),
                public: matches!(
                    self.card,
                    CardOp::Version | CardOp::Certificate | CardOp::Public
                ),
                label: self.card.label(),
            });
        }
        let (apdu, data, label) = match self.family {
            Family::Ctap => {
                let mut v = vec![self.command.code(bcd)?];
                if self.command != Ctap::Info {
                    let data = bytes(&self.cbor, CTAP_MAX_MESSAGE - 1)?;
                    let mut d = minicbor::Decoder::new(&data);
                    ensure!(
                        d.datatype()? == minicbor::data::Type::Map,
                        "Expected a CBOR map"
                    );
                    d.skip()?;
                    ensure!(d.position() == data.len(), "Trailing bytes after CBOR map");
                    v.extend(data);
                }
                (false, v, self.command.label())
            }
            Family::Raw => (
                self.apdu,
                bytes(
                    &self.raw,
                    if self.apdu {
                        MAX_CCID_MSG - HEADER
                    } else {
                        CTAP_MAX_MESSAGE
                    },
                )?,
                "Raw",
            ),
            _ => anyhow::bail!("Choose a command"),
        };
        ensure!(data.len() >= if apdu { 4 } else { 1 }, "Incomplete message");
        let public = !apdu
            && matches!(
                data.as_slice(),
                [4] | [6, 0xa2, 1, 1 | 2, 2, 1] | [0x41 | 0x52, 0xa1, 1, 5 | 11 | 15 | 20]
            );
        frames.push_back(data);
        Ok(Plan {
            apdu,
            frames,
            confirm: !public,
            label,
            public,
        })
    }
    pub fn fields(&mut self, ui: &mut Ui) {
        if self.family == Family::Ctap {
            let before = self.command;
            egui::ComboBox::from_label("Command")
                .selected_text(self.command.label())
                .show_ui(ui, |ui| {
                    for op in [
                        Ctap::Info,
                        Ctap::Make,
                        Ctap::Get,
                        Ctap::Pin,
                        Ctap::Manage,
                        Ctap::Config,
                        Ctap::Vendor,
                    ] {
                        ui.selectable_value(&mut self.command, op, op.label());
                    }
                });
            if before != self.command {
                self.cbor = self.command.template(if self.command == Ctap::Vendor {
                    ctap::VENDOR_CONFIG_COMMANDS
                } else {
                    1
                });
            }
            let choices = self.command.templates();
            if !choices.is_empty() {
                let current = choices
                    .iter()
                    .find(|(id, _)| self.command.template(*id) == self.cbor);
                egui::ComboBox::from_label("Subcommand template")
                    .selected_text(current.map_or("Custom CBOR", |(_, name)| *name))
                    .show_ui(ui, |ui| {
                        for &(id, title) in choices {
                            ui.selectable_value(&mut self.cbor, self.command.template(id), title);
                        }
                    });
            }
            if self.command != Ctap::Info {
                ui.label("Parameters · CBOR in hex");
                ui.add(
                    egui::TextEdit::multiline(&mut self.cbor)
                        .font(mono())
                        .char_limit(CTAP_MAX_MESSAGE * 4)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3),
                );
                ui.weak("Include the subcommand and any required PIN/UV authentication. Use Raw for malformed data.");
            }
        } else if self.family == Family::Raw {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.apdu, false, "CTAP");
                ui.selectable_value(&mut self.apdu, true, "APDU");
            });
            ui.label("Complete message · hex");
            ui.add(
                egui::TextEdit::multiline(&mut self.raw)
                    .font(mono())
                    .char_limit(CTAP_MAX_MESSAGE * 4)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
        } else {
            let operations: &[CardOp] = match self.family {
                Family::OpenPgp => &[CardOp::Read, CardOp::Public],
                Family::Piv => &[CardOp::Version, CardOp::Metadata, CardOp::Certificate],
                Family::Oath => &[CardOp::List, CardOp::Add, CardOp::Delete],
                _ => &[],
            };
            egui::ComboBox::from_label("Operation")
                .selected_text(self.card.label())
                .show_ui(ui, |ui| {
                    for &op in std::iter::once(&CardOp::Select).chain(operations) {
                        ui.selectable_value(&mut self.card, op, op.label());
                    }
                });
            match self.card {
                CardOp::Metadata | CardOp::Certificate => {
                    ui.horizontal_wrapped(|ui| {
                        for n in [0x9a, 0x9c, 0x9d, 0x9e] {
                            ui.selectable_value(&mut self.slot, n, format!("{n:02X}"));
                        }
                    });
                }
                CardOp::Read => {
                    ui.label("Tag · hex");
                    ui.text_edit_singleline(&mut self.tag);
                }
                CardOp::Public => {
                    ui.horizontal_wrapped(|ui| {
                        for (n, name) in [(0xb6, "Sign"), (0xb8, "Decrypt"), (0xa4, "Authenticate")]
                        {
                            ui.selectable_value(&mut self.slot, n, name);
                        }
                    });
                }
                CardOp::Add | CardOp::Delete => {
                    ui.label("Account");
                    ui.text_edit_singleline(&mut self.account);
                    ui.weak("Public RFC 6238 test seed. Do not use for a real account.");
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
