// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Validate structured edits and JSON through the same schema.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Options {
    pub challenge: String,
    #[serde(default = "timeout")]
    pub timeout: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    #[serde(default)]
    pub extensions: Extensions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rp: Option<Rp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<User>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pub_key_cred_params: Option<Vec<Algorithm>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authenticator_selection: Option<Selection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attestation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_credentials: Option<Vec<Descriptor>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rp_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_verification: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_credentials: Option<Vec<Descriptor>>,
}
pub const fn timeout() -> u64 {
    60_000
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rp {
    pub id: String,
    pub name: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct User {
    pub id: String,
    pub name: String,
    pub display_name: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Algorithm {
    pub r#type: String,
    pub alg: i32,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Descriptor {
    pub r#type: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transports: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Selection {
    #[serde(default = "preferred")]
    pub resident_key: String,
    #[serde(default = "preferred")]
    pub user_verification: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authenticator_attachment: Option<String>,
}
fn preferred() -> String {
    "preferred".into()
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            resident_key: preferred(),
            user_verification: preferred(),
            authenticator_attachment: None,
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Extensions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cred_props: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hmac_create_secret: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cred_blob: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub get_cred_blob: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prf: Option<Prf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub large_blob: Option<LargeBlob>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Prf {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eval: Option<Salts>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Salts {
    pub first: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum LargeBlob {
    Support(String),
    Read(bool),
    Write(String),
}

pub fn decode(text: &str, min: usize, max: usize, label: &str) -> Result<Vec<u8>> {
    ensure!(text.len() <= max * 2, "{label} is too long");
    let bytes = URL_SAFE_NO_PAD
        .decode(text)
        .with_context(|| format!("{label} must use unpadded Base64URL"))?;
    ensure!(
        (min..=max).contains(&bytes.len()),
        "{label} must be {min}–{max} bytes"
    );
    Ok(bytes)
}
fn text(s: &str) -> Result<()> {
    ensure!(
        !s.trim().is_empty() && s.chars().count() <= 256,
        "Names must contain 1–256 characters"
    );
    Ok(())
}
fn policy(value: &str) -> Result<ctap::Verify> {
    match value {
        "preferred" => Ok(ctap::Verify::Preferred),
        "required" => Ok(ctap::Verify::Required),
        "discouraged" => Ok(ctap::Verify::Discouraged),
        _ => anyhow::bail!("Choose preferred, required or discouraged"),
    }
}

impl Extensions {
    fn build(&self, create: bool, count: usize) -> Result<ctap::Extensions> {
        let mut ext = ctap::Extensions::default();
        if create {
            ensure!(
                self.get_cred_blob.is_none(),
                "getCredBlob is for authentication"
            );
            ext.cred = self
                .cred_blob
                .as_deref()
                .map(|s| decode(s, 1, 128, "credBlob"))
                .transpose()?;
            ext.hmac = self.hmac_create_secret == Some(true) || self.prf.is_some();
        } else {
            ensure!(
                self.cred_props.is_none()
                    && self.hmac_create_secret.is_none()
                    && self.cred_blob.is_none(),
                "Use getCredBlob or PRF evaluation on sign-in"
            );
            if self.get_cred_blob == Some(true) {
                ext.cred = Some(Vec::new());
            }
        }
        if let Some(prf) = &self.prf {
            if let Some(values) = &prf.eval {
                for v in std::iter::once(&values.first).chain(values.second.iter()) {
                    let mut input = b"WebAuthn PRF\0".to_vec();
                    input.extend(decode(v, 1, 1024, "PRF input")?);
                    ext.salts.extend(sha256(&input));
                }
            } else {
                ensure!(create, "Enter the first PRF input");
            }
        }
        ext.large = match &self.large_blob {
            Some(LargeBlob::Support(mode)) if create && mode == "required" => ctap::Large::Required,
            Some(LargeBlob::Support(mode)) if create && mode == "preferred" => {
                ctap::Large::Preferred
            }
            Some(LargeBlob::Read(true)) if !create => ctap::Large::Read,
            Some(LargeBlob::Write(input)) if !create => {
                ensure!(
                    count == 1,
                    "Writing a large blob needs exactly one allowed credential"
                );
                let bytes = decode(input, 0, 65536, "largeBlob.write")?;
                let mut stream =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                stream.write_all(&bytes)?;
                ctap::Large::Write {
                    compressed: stream.finish()?,
                    size: u32::try_from(bytes.len())?,
                    nonce: [0; 12],
                }
            }
            Some(_) => {
                anyhow::bail!("Use largeBlob support for creation or read/write for authentication")
            }
            None => ctap::Large::None,
        };
        Ok(ext)
    }
}

pub(super) struct Prepared {
    pub request: ctap::Request,
    pub timeout: Duration,
    pub challenge: [u8; 32],
    pub origin: String,
    pub attestation: bool,
    pub properties: bool,
}

fn validate_origin(origin: &str, rp: &str) -> Result<()> {
    let url = url::Url::parse(origin).context("Enter a test origin")?;
    ensure!(
        url.origin().ascii_serialization() == origin
            && url.domain() == Some(rp)
            && (url.scheme() == "https" || (rp == "localhost" && url.scheme() == "http")),
        "Use an HTTPS origin matching the RP ID exactly, or http://localhost"
    );
    ensure!(
        rp.len() <= 253
            && rp.split('.').all(|label| (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')),
        "Invalid RP ID"
    );
    Ok(())
}

impl Options {
    pub fn prepare(&self, create: bool, origin: &str) -> Result<Prepared> {
        ensure!(
            (1000..=600000).contains(&self.timeout),
            "Timeout must be 1,000–600,000 ms"
        );
        ensure!(
            self.hints.len() <= 3
                && self
                    .hints
                    .iter()
                    .all(|x| matches!(x.as_str(), "security-key" | "hybrid" | "client-device")),
            "Invalid client hint"
        );
        let challenge = sha256(&decode(&self.challenge, 16, 1024, "Challenge")?);
        let (kind, rp, uv, list, attestation) = if create {
            ensure!(
                self.rp_id.is_none()
                    && self.user_verification.is_none()
                    && self.allow_credentials.is_none(),
                "Use creation options only"
            );
            let rp = self.rp.as_ref().context("Set rp.id and rp.name")?;
            let user = self.user.as_ref().context("Add a user")?;
            for s in [&rp.name, &user.name, &user.display_name] {
                text(s)?;
            }
            let selection = self.authenticator_selection.as_ref();
            ensure!(
                matches!(
                    selection.and_then(|s| s.authenticator_attachment.as_deref()),
                    None | Some("cross-platform")
                ),
                "This virtual USB key cannot be a platform authenticator"
            );
            let discoverable = policy(selection.map_or("preferred", |s| &s.resident_key))?
                != ctap::Verify::Discouraged;
            let params = self
                .pub_key_cred_params
                .as_ref()
                .context("Choose at least one COSE algorithm")?;
            ensure!(
                (1..=64).contains(&params.len()) && params.iter().all(|p| p.r#type == "public-key"),
                "Expected 1–64 public-key algorithms"
            );
            let algorithms: Vec<_> = params.iter().map(|p| p.alg).collect();
            ensure!(
                algorithms.iter().any(|a| verify::supported(*a)),
                "No supported signature algorithm in the request"
            );
            let direct = match self.attestation.as_deref() {
                Some("direct" | "indirect") => true,
                Some("none") | None => false,
                _ => anyhow::bail!("Enterprise attestation is unavailable in this client"),
            };
            let user = ctap::User {
                id: decode(&user.id, 1, 64, "User ID")?,
                name: user.name.clone(),
                display_name: user.display_name.clone(),
            };
            (
                ctap::Kind::Create {
                    rp_name: rp.name.clone(),
                    user,
                    algorithms,
                    discoverable,
                },
                &rp.id,
                selection.map_or("preferred", |s| s.user_verification.as_str()),
                &self.exclude_credentials,
                direct,
            )
        } else {
            ensure!(
                self.user.is_none()
                    && self.rp.is_none()
                    && self.authenticator_selection.is_none()
                    && self.attestation.is_none()
                    && self.pub_key_cred_params.is_none()
                    && self.exclude_credentials.is_none(),
                "Use authentication options only"
            );
            (
                ctap::Kind::Get,
                self.rp_id.as_ref().context("Set rpId")?,
                self.user_verification.as_deref().unwrap_or("preferred"),
                &self.allow_credentials,
                false,
            )
        };
        validate_origin(origin, rp)?;
        let list = list.as_deref().unwrap_or_default();
        ensure!(list.len() <= 128, "Maximum 128 credential descriptors");
        let mut credentials = Vec::new();
        for d in list {
            ensure!(
                d.r#type == "public-key"
                    && d.transports.iter().all(|t| matches!(
                        t.as_str(),
                        "usb" | "nfc" | "ble" | "internal" | "hybrid" | "smart-card"
                    )),
                "Invalid credential descriptor"
            );
            ensure!(
                d.transports.is_empty() || d.transports.iter().any(|s| s == "usb"),
                "The selected virtual transport is USB"
            );
            credentials.push(decode(&d.id, 1, 1023, "Credential ID")?);
        }
        let ext = self.extensions.build(create, list.len())?;
        let op = if create {
            "webauthn.create"
        } else {
            "webauthn.get"
        };
        let data = serde_json::to_vec(
            &json!({"type":op,"challenge":self.challenge,"origin":origin,"crossOrigin":false}),
        )?;
        Ok(Prepared {
            request: ctap::Request {
                kind,
                rp_id: rp.to_owned(),
                client_data_hash: sha256(&data),
                credentials,
                verify: policy(uv)?,
                ext,
            },
            timeout: Duration::from_millis(self.timeout),
            challenge,
            origin: origin.into(),
            attestation,
            properties: self.extensions.cred_props == Some(true),
        })
    }
}
