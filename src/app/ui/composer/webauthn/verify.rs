// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Check signatures on the authenticator's bytes, without re-encoding CBOR.
use super::*;
use minicbor::Decoder;
use rsk_crypto::{
    MLDSA44_PK_LEN, MLDSA44_SIG_LEN, MLDSA65_PK_LEN, MLDSA65_SIG_LEN, MLDSA87_PK_LEN,
    MLDSA87_SIG_LEN, MlDsa44, MlDsa65, MlDsa87, sha512,
};

pub(super) fn supported(alg: i32) -> bool {
    matches!(alg, -7 | -8 | -9 | -19 | -35 | -36 | -58..=-47)
}
pub(super) struct Key {
    pub alg: i32,
    bytes: Vec<u8>,
}

struct Suite {
    pq: i32,
    classical: i32,
    context: &'static [u8],
}

fn suite(alg: i32) -> Option<Suite> {
    let (pq, classical, context): (i32, i32, &[u8]) = match alg {
        -54 => (-48, -7, b"COMPSIG-MLDSA44-ECDSA-P256-SHA256"),
        -55 => (-49, -7, b"COMPSIG-MLDSA65-ECDSA-P256-SHA512"),
        -56 => (-49, -35, b"COMPSIG-MLDSA65-ECDSA-P384-SHA512"),
        -57 => (-50, -35, b"COMPSIG-MLDSA87-ECDSA-P384-SHA512"),
        -58 => (-48, -19, b"COMPSIG-MLDSA44-Ed25519-SHA512"),
        _ => return None,
    };
    Some(Suite {
        pq,
        classical,
        context,
    })
}

fn pq_lengths(alg: i32) -> Result<(usize, usize)> {
    Ok(match alg {
        -48 => (MLDSA44_PK_LEN, MLDSA44_SIG_LEN),
        -49 => (MLDSA65_PK_LEN, MLDSA65_SIG_LEN),
        -50 => (MLDSA87_PK_LEN, MLDSA87_SIG_LEN),
        _ => anyhow::bail!("Unknown ML-DSA algorithm"),
    })
}

fn post_quantum(
    alg: i32,
    key: &[u8],
    message: &[u8],
    context: &[u8],
    signature: &[u8],
) -> Result<()> {
    let valid = match alg {
        -48 => MlDsa44::verify_with_context(key, message, context, signature),
        -49 => MlDsa65::verify_with_context(key, message, context, signature),
        -50 => MlDsa87::verify_with_context(key, message, context, signature),
        _ => false,
    };
    ensure!(valid, "Invalid ML-DSA signature");
    Ok(())
}

fn classical(alg: i32, key: &[u8], signature: Option<(&[u8], &[u8])>) -> Result<()> {
    use p256::ecdsa::signature::Verifier;
    macro_rules! curve {
        ($lib:ident) => {{
            use $lib::ecdsa::{Signature, VerifyingKey};
            ensure!(key.first() == Some(&4), "Expected an uncompressed EC point");
            let point = $lib::Sec1Point::from_bytes(key)
                .map_err(|_| anyhow::anyhow!("Invalid EC point"))?;
            let public = VerifyingKey::from_sec1_point(&point)
                .map_err(|_| anyhow::anyhow!("Invalid EC key"))?;
            if let Some((msg, sig)) = signature {
                let der = Signature::from_der(sig)
                    .map_err(|_| anyhow::anyhow!("Invalid DER signature"))?;
                ensure!(public.verify(msg, &der).is_ok(), "Invalid ECDSA signature");
            }
        }};
    }
    match alg {
        -7 | -9 => curve!(p256),
        -35 | -51 => curve!(p384),
        -36 | -52 => curve!(p521),
        -47 => curve!(k256),
        -8 | -19 => {
            let vk = ed25519_dalek::VerifyingKey::from_bytes(key.try_into()?)
                .map_err(|_| anyhow::anyhow!("Invalid Ed25519 key"))?;
            ensure!(!vk.is_weak(), "Weak Ed25519 key");
            if let Some((msg, sig)) = signature {
                ensure!(
                    vk.verify_strict(msg, &ed25519_dalek::Signature::from_bytes(sig.try_into()?))
                        .is_ok(),
                    "Invalid Ed25519 signature"
                );
            }
        }
        -53 => {
            let vk = cx448::VerifyingKey::from_bytes(key.try_into()?)
                .map_err(|_| anyhow::anyhow!("Invalid Ed448 key"))?;
            if let Some((msg, sig)) = signature {
                ensure!(
                    vk.verify_raw(msg, &cx448::Signature::from_bytes(sig.try_into()?))
                        .is_ok(),
                    "Invalid Ed448 signature"
                );
            }
        }
        _ => anyhow::bail!("Unsupported COSE algorithm {alg}"),
    }
    Ok(())
}

impl Key {
    pub fn parse(d: &mut Decoder<'_>) -> Result<Self> {
        let n = d.map()?.context("Expected definite COSE key")?;
        ensure!((3..=5).contains(&n), "Wrong number of key parameters");
        let (mut kty, mut alg, mut curve) = (None, None, None);
        let (mut akp, mut x, mut y) = (None, None, None);
        for _ in 0..n {
            match d.i32()? {
                1 if kty.is_none() => kty = Some(d.i32()?),
                3 if alg.is_none() => alg = Some(d.i32()?),
                -1 if curve.is_none() && akp.is_none() => {
                    if d.datatype()? == minicbor::data::Type::Bytes {
                        akp = Some(d.bytes()?)
                    } else {
                        curve = Some(d.i32()?)
                    }
                }
                -2 if x.is_none() => x = Some(d.bytes()?),
                -3 if y.is_none() => y = Some(d.bytes()?),
                _ => anyhow::bail!("Unexpected or repeated COSE parameter"),
            }
        }
        let alg = alg.context("Missing algorithm")?;
        if let Some(pk) = akp {
            ensure!(n == 3 && kty == Some(7), "Invalid AKP key type");
            if let Some(s) = suite(alg) {
                let (width, _) = pq_lengths(s.pq)?;
                classical(
                    s.classical,
                    pk.get(width..).context("Short composite key")?,
                    None,
                )?;
            } else {
                ensure!(pk.len() == pq_lengths(alg)?.0, "Wrong ML-DSA key size");
            }
            return Ok(Self {
                alg,
                bytes: pk.to_vec(),
            });
        }
        let x = x.context("Missing public key")?;
        let (crv, width) = match alg {
            -7 | -9 => (1, 32),
            -35 | -51 => (2, 48),
            -36 | -52 => (3, 66),
            -47 => (8, 32),
            -19 => (6, 32),
            -53 => (7, 57),
            -8 if curve == Some(7) => (7, 57),
            -8 => (6, 32),
            _ => anyhow::bail!("Unknown credential algorithm {alg}"),
        };
        ensure!(
            curve == Some(crv) && x.len() == width,
            "COSE curve or width mismatch"
        );
        let bytes = if matches!(crv, 6 | 7) {
            ensure!(n == 4 && kty == Some(1), "Invalid OKP key");
            x.to_vec()
        } else {
            let y = y.context("Missing EC ordinate")?;
            ensure!(kty == Some(2) && y.len() == width, "Invalid EC2 key");
            [&[4][..], x, y].concat()
        };
        classical(if crv == 7 { -53 } else { alg }, &bytes, None)?;
        Ok(Self { alg, bytes })
    }

    pub fn check(&self, msg: &[u8], sig: &[u8]) -> Result<()> {
        if let Some(s) = suite(self.alg) {
            let (pk_len, sig_len) = pq_lengths(s.pq)?;
            let (pk, point) = self
                .bytes
                .split_at_checked(pk_len)
                .context("Truncated composite key")?;
            let (first, second) = sig
                .split_at_checked(sig_len)
                .context("Truncated composite signature")?;
            let mut input = b"CompositeAlgorithmSignatures2025".to_vec();
            input.extend(s.context);
            input.push(0);
            if self.alg == -54 {
                input.extend(sha256(msg))
            } else {
                input.extend(sha512(msg))
            }
            post_quantum(s.pq, pk, &input, s.context, first)?;
            classical(s.classical, point, Some((&input, second)))
        } else if matches!(self.alg, -50..=-48) {
            post_quantum(self.alg, &self.bytes, msg, &[], sig)
        } else {
            let alg = if self.alg == -8 && self.bytes.len() == 57 {
                -53
            } else {
                self.alg
            };
            classical(alg, &self.bytes, Some((msg, sig)))
        }
    }
}

// Inspect only the signed statement's key. No CA trust is inferred from x5c.
fn leaf(cert: &[u8]) -> Result<Key> {
    use der::{
        Decode, Reader,
        asn1::{AnyRef, BitStringRef},
    };
    let mut outer =
        der::SliceReader::new(cert).map_err(|_| anyhow::anyhow!("Invalid certificate"))?;
    let spki = outer
        .sequence(|r| -> der::Result<AnyRef<'_>> {
            let tbs = AnyRef::decode(r)?;
            let _algorithm = AnyRef::decode(r)?;
            let _signature = BitStringRef::decode(r)?;
            let mut fields = der::SliceReader::new(tbs.value())?;
            if tbs.value().first() == Some(&0xa0) {
                AnyRef::decode(&mut fields)?;
            }
            for _ in 0..5 {
                AnyRef::decode(&mut fields)?;
            }
            AnyRef::decode(&mut fields)
        })
        .map_err(|_| anyhow::anyhow!("Missing leaf SPKI"))?;
    ensure!(outer.finish().is_ok(), "Trailing certificate data");
    let mut fields =
        der::SliceReader::new(spki.value()).map_err(|_| anyhow::anyhow!("Invalid SPKI"))?;
    let algorithm =
        AnyRef::decode(&mut fields).map_err(|_| anyhow::anyhow!("Missing SPKI algorithm"))?;
    ensure!(
        algorithm.value()
            == [
                6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8, 42, 134, 72, 206, 61, 3, 1, 7
            ],
        "Expected EC P-256 attestation key"
    );
    let bits =
        BitStringRef::decode(&mut fields).map_err(|_| anyhow::anyhow!("Invalid SPKI point"))?;
    ensure!(fields.finish().is_ok(), "Trailing SPKI data");
    Ok(Key {
        alg: -7,
        bytes: bits.as_bytes().context("Unaligned SPKI")?.to_vec(),
    })
}

pub(super) fn attestation(created: &ctap::Created, key: &Key, msg: &[u8]) -> Result<&'static str> {
    if created.format == "none" && created.statement == [0xa0] {
        return Ok("None · no attestation signature");
    }
    ensure!(created.format == "packed", "Unsupported attestation format");
    let mut d = Decoder::new(&created.statement);
    let mut alg = None;
    let mut sig = None;
    let mut cert = None;
    for _ in 0..d.map()?.context("Invalid packed statement")? {
        match d.str()? {
            "sig" if sig.is_none() => sig = Some(d.bytes()?),
            "alg" if alg.is_none() => alg = Some(d.i32()?),
            "x5c" if cert.is_none() => {
                let count = d.array()?.context("Invalid certificate chain")?;
                ensure!((1..=16).contains(&count), "Invalid certificate count");
                cert = Some(leaf(d.bytes()?)?);
                for _ in 1..count {
                    d.bytes()?;
                }
            }
            _ => anyhow::bail!("Invalid packed field"),
        }
    }
    ensure!(
        d.position() == created.statement.len(),
        "Trailing packed attestation data"
    );
    let signing = cert.as_ref().unwrap_or(key);
    ensure!(alg == Some(signing.alg), "Attestation algorithm mismatch");
    signing.check(msg, sig.context("Missing attestation signature")?)?;
    Ok(if cert.is_some() {
        "Leaf signature verified · chain untrusted"
    } else {
        "Self signature verified · no issuer trust"
    })
}
