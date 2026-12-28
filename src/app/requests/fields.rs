// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use rsk_fido::consts::*;

pub(crate) fn algorithm(id: i64) -> String {
    let name = match id {
        ALG_ES256 => "ES256",
        ALG_ES384 => "ES384",
        ALG_ES512 => "ES512",
        ALG_EDDSA => "EdDSA",
        ALG_ES256K => "ES256K",
        ALG_ESP256 => "ESP256",
        ALG_ESP384 => "ESP384",
        ALG_ESP512 => "ESP512",
        ALG_ED25519 => "Ed25519",
        ALG_MLDSA44 => "ML-DSA-44",
        ALG_MLDSA65 => "ML-DSA-65",
        ALG_MLDSA87 => "ML-DSA-87",
        -257 => "RS256",
        _ => return format!("COSE {id}"),
    };
    format!("{name} ({id})")
}

pub(crate) const GET_INFO_FIELDS: &[(u8, &str)] = &[
    (1, "versions"),
    (2, "extensions"),
    (3, "aaguid"),
    (4, "options"),
    (5, "maxMsgSize"),
    (6, "pinUvAuthProtocols"),
    (7, "maxCredentialCountInList"),
    (8, "maxCredentialIdLength"),
    (9, "transports"),
    (10, "algorithms"),
    (11, "maxSerializedLargeBlobArray"),
    (12, "forcePINChange"),
    (13, "minPINLength"),
    (14, "firmwareVersion"),
    (15, "maxCredBlobLength"),
    (16, "maxRPIDsForSetMinPINLength"),
    (0x14, "remainingDiscoverableCredentials"),
    (0x15, "vendorPrototypeConfigCommands"),
    (0x16, "attestationFormats"),
    (0x18, "longTouchForReset"),
    (0x1a, "transportsForReset"),
    (0x1b, "pinComplexityPolicy"),
    (0x1d, "maxPINLength"),
    (0x1f, "authenticatorConfigCommands"),
];

pub(crate) const LIVE_FIELDS: &[&str] = &[
    "raw",
    "decoded",
    "assembled",
    "ctap_command",
    "rp_id",
    "header",
    "channel",
    "command",
    "algorithms",
    "extensions",
    "aid",
    "malformed",
    "slot",
    "object",
    "algorithm",
    "format",
    "nc",
    "ne",
];
