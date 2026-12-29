// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Public CTAP fields. Never render an arbitrary CBOR map as diagnostic text.
use super::fields::GET_INFO_FIELDS as MEMBERS;
use super::*;
use minicbor::decode::Error;
use rsk_fido::consts::*;
use serde_json::Map;

fn count(n: Option<u64>) -> Result<u64, Error> {
    n.filter(|n| *n <= 64)
        .ok_or_else(|| Error::message("invalid collection length"))
}
fn name<'a>(d: &mut Decoder<'a>) -> Result<&'a str, Error> {
    let s = d.str()?;
    if s.len() > 64 || !s.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(Error::message("invalid name"));
    }
    Ok(s)
}
fn algorithms(d: &mut Decoder<'_>) -> Result<Value, Error> {
    let mut list = Vec::new();
    for _ in 0..count(d.array()?)? {
        let mut id = None;
        for _ in 0..count(d.map()?)? {
            match d.str()? {
                "alg" => id = Some(d.i64()?),
                "type" if d.str()? == "public-key" => (),
                _ => return Err(Error::message("unknown algorithm field")),
            }
        }
        list.push(algorithm(
            id.ok_or_else(|| Error::message("missing algorithm"))?,
        ));
    }
    Ok(json!(list))
}

pub(super) fn get_info(
    bytes: &[u8],
    fields: &mut Map<String, Value>,
    hidden: &mut Vec<std::ops::Range<usize>>,
) -> Result<(), Error> {
    let mut d = Decoder::new(bytes);
    for _ in 0..count(d.map()?)? {
        let key = d.u8()?;
        let Some((_, label)) = MEMBERS.iter().find(|(k, _)| *k == key) else {
            // Includes encIdentifier and encCredStoreState on provisioned keys.
            let start = d.position();
            d.skip()?;
            hidden.push(start..d.position());
            continue;
        };
        let value = match key {
            1 | 2 | 9 | 0x16 | 0x1a => {
                let mut values = Vec::new();
                for _ in 0..count(d.array()?)? {
                    values.push(name(&mut d)?);
                }
                json!(values)
            }
            3 => {
                let guid = d.bytes()?;
                if guid.len() != 16 {
                    return Err(Error::message("invalid AAGUID"));
                }
                json!(hex(guid).trim())
            }
            4 => {
                let mut opts = Map::new();
                for _ in 0..count(d.map()?)? {
                    opts.insert(name(&mut d)?.into(), json!(d.bool()?));
                }
                Value::Object(opts)
            }
            6 | 0x15 | 0x1f => {
                let mut values = Vec::new();
                for _ in 0..count(d.array()?)? {
                    values.push(d.u64()?);
                }
                json!(values)
            }
            10 => algorithms(&mut d)?,
            12 | 0x18 | 0x1b => json!(d.bool()?),
            _ => json!(d.u64()?),
        };
        fields.insert((*label).into(), value);
    }
    if d.position() != bytes.len() {
        return Err(Error::message("trailing data"));
    }
    Ok(())
}

pub(super) fn ctap(code: u8, body: &[u8], fields: &mut Map<String, Value>) -> Result<(), Error> {
    let mut d = Decoder::new(body);
    for _ in 0..count(d.map()?)? {
        let key = d.u8()?;
        match (code, key) {
            (CTAP_MAKE_CREDENTIAL, 1) => {
                fields.insert("Attestation".into(), json!(name(&mut d)?));
            }
            (CTAP_MAKE_CREDENTIAL | CTAP_GET_ASSERTION | CTAP_GET_NEXT_ASSERTION, 2) => {
                let data = d.bytes()?;
                if let Some(flags) = data.get(32) {
                    fields.insert("User present".into(), json!(flags & 1 != 0));
                    fields.insert("User verified".into(), json!(flags & 4 != 0));
                }
                if let Some(counter) = data.get(33..).and_then(|b| b.first_chunk()) {
                    fields.insert(
                        "Signature counter".into(),
                        json!(u32::from_be_bytes(*counter)),
                    );
                }
            }
            (CTAP_GET_ASSERTION | CTAP_GET_NEXT_ASSERTION, 3) => {
                fields.insert("Signature bytes".into(), json!(d.bytes()?.len()));
            }
            (CTAP_GET_ASSERTION, 5) => {
                fields.insert("Credentials".into(), json!(d.u64()?));
            }
            (CTAP_CLIENT_PIN, 3) => {
                fields.insert("PIN retries".into(), json!(d.u8()?));
            }
            (CTAP_CLIENT_PIN, 4) => {
                fields.insert("Power cycle required".into(), json!(d.bool()?));
            }
            (CTAP_CLIENT_PIN, 5) => {
                fields.insert("UV retries".into(), json!(d.u8()?));
            }
            (CTAP_CREDENTIAL_MGMT, 1 | 2 | 5 | 9) => {
                fields.insert(
                    match key {
                        1 => "Stored credentials",
                        2 => "Remaining credentials",
                        5 => "Relying parties",
                        _ => "Credentials",
                    }
                    .into(),
                    json!(d.u64()?),
                );
            }
            _ => d.skip()?,
        }
    }
    Ok(())
}
