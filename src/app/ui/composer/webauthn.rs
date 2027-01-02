// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! A relying party scoped to the selected virtual key and this UI session.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::ctap;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rsk_crypto::sha256;
#[cfg(target_arch = "wasm32")]
use rsk_emu_web::ctap;
mod form;
mod options;
mod verify;
use form::Editor;
use options::Prepared;

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    #[cfg(target_arch = "wasm32")]
    web_sys::window()
        .context("No browser")?
        .crypto()
        .and_then(|c| c.get_random_values_with_u8_array(&mut bytes))
        .map_err(|_| anyhow::anyhow!("Web Crypto unavailable"))?;
    #[cfg(not(target_arch = "wasm32"))]
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("OS entropy unavailable"))?;
    Ok(bytes)
}
fn fresh() -> Result<String> {
    Ok(URL_SAFE_NO_PAD.encode(random::<32>()?))
}

struct Record {
    id: Vec<u8>,
    rp: String,
    origin: String,
    name: String,
    user: Vec<u8>,
    key: verify::Key,
    count: u32,
}

#[derive(Default)]
pub(super) struct Playground {
    editor: Editor,
    records: Vec<Record>,
    used: std::collections::BTreeSet<[u8; 32]>,
    pub registered: bool,
}

pub(super) struct Pending {
    ceremony: ctap::Ceremony,
    awaiting_info: bool,
    kind: Expected,
    rp: String,
    origin: String,
    hash: [u8; 32],
    uv: bool,
    listed: Vec<Vec<u8>>,
}
enum Expected {
    Registration {
        user: Vec<u8>,
        name: String,
        algorithms: Vec<i32>,
        resident: bool,
        attested: bool,
        properties: bool,
    },
    Login,
}

pub(super) enum Progress {
    Send(Vec<u8>),
    Done(String),
}
pub(super) struct Start {
    pub pending: Pending,
    pub plan: Plan,
    pub timeout: Duration,
}

impl Playground {
    pub fn edit(
        &mut self,
        ui: &mut Ui,
        ready: bool,
        name: &str,
        height: f32,
    ) -> Result<Option<Start>> {
        let prepared = layout::editor(ui, height, ready, ("WebAuthn", self.editor.login), |ui| {
            let prepared = self.editor.show(ui, &self.records)?;
            ensure!(
                !self.used.contains(&prepared.challenge),
                "Challenge already used. Generate a new challenge."
            );
            let label = if self.editor.login {
                "Authenticate"
            } else {
                "Create passkey"
            };
            ui.separator();
            ui.strong(format!("Preview · {label} · {}", prepared.request.rp_id));
            ui.label(format!(
                "{} · {} ms · {} credential IDs",
                prepared.origin,
                prepared.timeout.as_millis(),
                prepared.request.credentials.len()
            ));
            ui.weak("Virtual USB only. Hints are advisory. Browser autofill, platform keys and enterprise attestation are unavailable.");
            if let ctap::Kind::Create { algorithms, .. } = &prepared.request.kind {
                ui.label(format!("COSE order {algorithms:?}"));
                if algorithms.iter().any(|a| matches!(a, -58..=-54)) {
                    ui.weak("Composite signatures require a composite-pqc build. GetInfo checks availability before creation.");
                }
                if algorithms.iter().any(|a| !verify::supported(*a)) {
                    ui.weak("Unsupported alternatives are still offered in order. The selected algorithm must have a verifier.");
                }
            }
            let write = matches!(prepared.request.ext.large, ctap::Large::Write { .. });
            if write && !self.editor.confirm(ui, name) {
                return Ok(None);
            }
            Ok(Some((prepared, label)))
        });
        let Some((prepared, label)) = prepared else {
            return Ok(None);
        };
        self.start(prepared, label).map(Some)
    }
    fn start(&mut self, mut p: Prepared, label: &'static str) -> Result<Start> {
        let kind = match &p.request.kind {
            ctap::Kind::Create {
                user,
                algorithms,
                discoverable,
                ..
            } => Expected::Registration {
                user: user.id.clone(),
                name: user.name.clone(),
                algorithms: algorithms.clone(),
                resident: *discoverable,
                attested: p.attestation,
                properties: p.properties,
            },
            ctap::Kind::Get => Expected::Login,
        };
        let scalar = random()?;
        p.request.ext.iv = random()?;
        if let ctap::Large::Write { nonce, .. } = &mut p.request.ext.large {
            *nonce = random()?;
        }
        ensure!(
            self.used.insert(p.challenge),
            "Challenge has already been used"
        );
        self.editor.rotate()?;
        self.registered = false;
        let rp = p.request.rp_id.clone();
        let hash = p.request.client_data_hash;
        let uv = p.request.verify == ctap::Verify::Required;
        let listed = p.request.credentials.clone();
        let (ceremony, first) = ctap::Ceremony::begin(p.request, scalar);
        Ok(Start {
            pending: Pending {
                ceremony,
                awaiting_info: true,
                kind,
                rp,
                origin: p.origin,
                hash,
                uv,
                listed,
            },
            timeout: p.timeout,
            plan: Plan {
                apdu: false,
                frames: VecDeque::from([first]),
                confirm: false,
                public: false,
                label,
            },
        })
    }
    pub fn login(&mut self) -> Result<()> {
        self.editor.choose(
            self.records
                .last()
                .context("No registration in this session")?,
        )
    }

    pub fn receive(&mut self, p: &mut Pending, reply: &[u8]) -> Result<Progress> {
        if std::mem::take(&mut p.awaiting_info)
            && let [0, info @ ..] = reply
        {
            p.check_info(info)?;
        }
        let answer = match p.ceremony.reply(reply).map_err(failure)? {
            ctap::Step::Send(frame) => return Ok(Progress::Send(frame)),
            ctap::Step::Done(a) => a,
        };
        let detail = match (&p.kind, answer) {
            (
                Expected::Registration {
                    user,
                    name,
                    algorithms,
                    resident,
                    attested,
                    properties,
                },
                ctap::Answer::Created(created),
            ) => {
                let (count, flags) = p.header(&created.auth_data, true)?;
                let credential = created.credential().map_err(failure)?;
                ensure!(
                    (1..=1023).contains(&credential.id.len()),
                    "Invalid credential ID size"
                );
                ensure!(
                    !p.listed.contains(&credential.id),
                    "Credential was excluded"
                );
                let tail = created
                    .auth_data
                    .get(55 + credential.id.len()..)
                    .context("Truncated credential")?;
                let mut d = minicbor::Decoder::new(tail);
                let key = verify::Key::parse(&mut d)?;
                ensure!(
                    algorithms.contains(&key.alg) && key.alg == credential.algorithm,
                    "Unrequested COSE algorithm"
                );
                let ext = extension_summary(&mut d, flags)?;
                let trust = verify::attestation(&created, &key, &p.message(&created.auth_data))?;
                ensure!(
                    !self
                        .records
                        .iter()
                        .any(|r| r.rp == p.rp && r.id == credential.id),
                    "Credential ID already registered"
                );
                let disclosure = if *attested {
                    "Packed statement requested"
                } else {
                    "Attestation omitted from RP output"
                };
                let props = if *properties {
                    format!(" · credProps.rk {resident}")
                } else {
                    String::new()
                };
                let detail = format!(
                    "RP and presence verified · flags 0x{flags:02X}\nCOSE {} · counter {count}{props}\n{trust}\n{disclosure}{ext}",
                    key.alg
                );
                self.records.push(Record {
                    key,
                    count,
                    id: credential.id,
                    rp: p.rp.clone(),
                    origin: p.origin.clone(),
                    name: name.clone(),
                    user: user.clone(),
                });
                self.registered = true;
                detail
            }
            (Expected::Login, ctap::Answer::Assertions(assertions)) => {
                ensure!(!assertions.is_empty(), "No assertion returned");
                let mut updates = BTreeMap::new();
                let mut summary = Vec::new();
                for a in assertions {
                    let (count, flags) = p.header(&a.auth_data, false)?;
                    let ext = extension_summary(
                        &mut minicbor::Decoder::new(a.auth_data.get(37..).context("Missing data")?),
                        flags,
                    )?;
                    ensure!(
                        p.listed.is_empty() || p.listed.contains(&a.credential),
                        "Unlisted credential"
                    );
                    let (index, record) = self
                        .records
                        .iter()
                        .enumerate()
                        .find(|(_, r)| r.id == a.credential && r.rp == p.rp && r.origin == p.origin)
                        .context("No matching registration in this virtual session")?;
                    ensure!(
                        a.user
                            .as_ref()
                            .map_or(!p.listed.is_empty(), |id| id == &record.user),
                        "Incorrect or missing user handle"
                    );
                    record.key.check(&p.message(&a.auth_data), &a.signature)?;
                    ensure!(
                        count > record.count || count == 0 && record.count == 0,
                        "Signature counter did not advance"
                    );
                    ensure!(
                        updates.insert(index, count).is_none(),
                        "Duplicate assertion"
                    );
                    let blob = match a.blob {
                        ctap::Blob::Absent => String::new(),
                        ctap::Blob::Written(ok) => format!(" · largeBlob written {ok}"),
                        ctap::Blob::Data(_, n) => format!(" · largeBlob {n} bytes"),
                    };
                    summary.push(format!("Signature, RP and user verified · flags 0x{flags:02X}\nCOSE {} · counter {} → {count}{blob}{ext}",record.key.alg,record.count));
                }
                for (index, count) in updates {
                    if let Some(r) = self.records.get_mut(index) {
                        r.count = count;
                    }
                }
                summary.join("\n")
            }
            _ => anyhow::bail!("Unexpected ceremony result"),
        };
        Ok(Progress::Done(detail))
    }
}
fn failure(e: ctap::Failure) -> anyhow::Error {
    match e {
        ctap::Failure::Status(code) => anyhow::anyhow!("Device rejected · CTAP 0x{code:02X}"),
        ctap::Failure::NoVerification => {
            anyhow::anyhow!("Verification unavailable. Set up verification on the virtual key.")
        }
        ctap::Failure::TooLarge => {
            anyhow::anyhow!("Operation exceeds the virtual key's message limit")
        }
        ctap::Failure::Malformed(_) => anyhow::anyhow!("Invalid response from the virtual key"),
    }
}
fn extension_summary(d: &mut minicbor::Decoder<'_>, flags: u8) -> Result<String> {
    let mut fields = Vec::new();
    if flags & rsk_fido::consts::FLAG_ED != 0 {
        for _ in 0..d.map()?.context("Invalid extension data")? {
            let name = match d.str()? {
                "hmac-secret" | "hmac-secret-mc" => "PRF / hmac-secret",
                "credBlob" => "credBlob",
                "largeBlob" => "largeBlob",
                "credProtect" => "credProtect",
                _ => "Other extension",
            };
            fields.push(name);
            d.skip()?;
        }
    }
    ensure!(
        d.position() == d.input().len(),
        "Trailing authenticator data"
    );
    Ok(if fields.is_empty() {
        String::new()
    } else {
        format!("\nExtensions · {}", fields.join(", "))
    })
}
impl Pending {
    // RS-Key advertises every composite suite, but can deliberately omit
    // individual EdDSA and ML-DSA algorithms for legacy clients.
    fn check_info(&self, bytes: &[u8]) -> Result<()> {
        let Expected::Registration { algorithms, .. } = &self.kind else {
            return Ok(());
        };
        if !algorithms
            .iter()
            .filter(|id| verify::supported(**id))
            .all(|id| matches!(*id, -58..=-54))
        {
            return Ok(());
        }
        let mut d = minicbor::Decoder::new(bytes);
        for _ in 0..d.map()?.context("Invalid getInfo")? {
            if d.u32()? != 10 {
                d.skip()?;
                continue;
            }
            for _ in 0..d.array()?.context("Invalid algorithm list")? {
                let (mut id, mut public) = (None, false);
                for _ in 0..d.map()?.context("Invalid algorithm")? {
                    match d.str()? {
                        "alg" => id = Some(d.i32()?),
                        "type" => public = d.str()? == "public-key",
                        _ => {
                            d.skip()?;
                        }
                    }
                }
                if public && id.is_some_and(|n| matches!(n, -58..=-54) && algorithms.contains(&n)) {
                    return Ok(());
                }
            }
        }
        anyhow::bail!(
            "This firmware does not offer the requested composite suite. Use a composite-pqc image."
        )
    }
    fn header(&self, data: &[u8], create: bool) -> Result<(u32, u8)> {
        use rsk_fido::consts::{FLAG_AT, FLAG_UP, FLAG_UV};
        ensure!(
            data.get(..32) == Some(sha256(self.rp.as_bytes()).as_slice()),
            "Wrong RP ID hash"
        );
        let flags = *data.get(32).context("Missing flags")?;
        ensure!(
            flags & FLAG_UP != 0 && (!self.uv || flags & FLAG_UV != 0),
            "Presence or verification missing"
        );
        ensure!(
            (flags & FLAG_AT != 0) == create && (flags & 0x10 == 0 || flags & 8 != 0),
            "Invalid authenticator flags"
        );
        Ok((
            u32::from_be_bytes(
                data.get(33..37)
                    .context("Missing signature counter")?
                    .try_into()?,
            ),
            flags,
        ))
    }
    fn message(&self, data: &[u8]) -> Vec<u8> {
        [data, &self.hash].concat()
    }
}

#[cfg(test)]
mod tests;
