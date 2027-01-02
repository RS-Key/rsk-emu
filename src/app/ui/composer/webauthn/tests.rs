// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;
use options::Options;

fn options() -> Value {
    json!({
        "rp":{"id":"localhost","name":"RS-Key Playground"},
        "user":{"id":URL_SAFE_NO_PAD.encode([1;32]),"name":"test","displayName":"Example"},
        "challenge":URL_SAFE_NO_PAD.encode([2;32]),
        "authenticatorSelection":{"residentKey":"required","userVerification":"preferred"},
        "pubKeyCredParams":[{"type":"public-key","alg":-7},{"type":"public-key","alg":-257},{"type":"public-key","alg":-8}],
        "extensions":{"credProps":true}
    })
}
fn prepare(v: Value) -> Result<Prepared> {
    serde_json::from_value::<Options>(v)?.prepare(true, "https://localhost")
}
#[test]
fn validate_before_sending() {
    for (field, input) in [
        ("challenge", json!("abcd")),
        ("challenge", json!("+/=")),
        ("rp", json!({"id":"localhost.example","name":"x"})),
        ("rp", json!({"id":"localhost","name":"","extra":true})),
        ("user", json!({"id":"","name":"x","displayName":"y"})),
        (
            "pubKeyCredParams",
            json!([{"type":"public-key","alg":-999}]),
        ),
        ("extensions", json!({"prf":{"eval":{"first":"+"}}})),
        ("extensions", json!({"unknown":true})),
        (
            "authenticatorSelection",
            json!({"authenticatorAttachment":"platform"}),
        ),
        ("timeout", json!(600001)),
        ("timeout", json!(999)),
        ("allowCredentials", json!([])),
        (
            "excludeCredentials",
            json!([{"type":"public-key","id":"AQ","transports":["internal"]}]),
        ),
        ("attestation", json!("enterprise")),
    ] {
        let mut v = options();
        v[field] = input;
        assert!(prepare(v).is_err(), "{field}");
    }
    let draft: Options = serde_json::from_value(options()).unwrap();
    for origin in [
        "https://localhost/path",
        "https://user@localhost",
        "http://example.test",
        "https://example.test",
    ] {
        assert!(draft.prepare(true, origin).is_err());
    }
}

#[test]
fn registration_and_authentication_have_distinct_drafts_and_non_replayable_challenges() {
    let mut state = Playground::default();
    let mut first = state
        .start(prepare(options()).unwrap(), "Create passkey")
        .unwrap();
    assert_eq!(first.plan.frames.front().unwrap(), &[4]);
    assert!(state.receive(&mut first.pending, &[0x2d]).is_err());
    assert!(
        state
            .start(prepare(options()).unwrap(), "Create passkey")
            .is_err()
    );
    let mut v = options();
    v["challenge"] = json!(fresh().unwrap());
    drop(
        state
            .start(prepare(v.clone()).unwrap(), "Create passkey")
            .unwrap(),
    );
    assert!(state.start(prepare(v).unwrap(), "Create passkey").is_err());
    assert!(state.records.is_empty());
    assert!(
        Playground::default()
            .start(prepare(options()).unwrap(), "Create passkey")
            .is_ok()
    );
}

#[test]
fn advertised_composites_only_but_hidden_mldsa_is_still_usable() {
    let mut state = Playground::default();
    let with = |alg: i32| {
        let mut input = options();
        input["pubKeyCredParams"] = json!([{"type":"public-key","alg":alg}]);
        input["challenge"] = json!(fresh().unwrap());
        prepare(input).unwrap()
    };
    let mut op = state.start(with(-54), "create").unwrap();
    assert!(
        state
            .receive(&mut op.pending, &[0, 0xa0])
            .err()
            .unwrap()
            .to_string()
            .contains("composite-pqc")
    );
    let mut e = minicbor::Encoder::new(Vec::new());
    e.map(1)
        .unwrap()
        .u8(10)
        .unwrap()
        .array(1)
        .unwrap()
        .map(2)
        .unwrap()
        .str("alg")
        .unwrap()
        .i32(-54)
        .unwrap()
        .str("type")
        .unwrap()
        .str("public-key")
        .unwrap();
    op.pending.check_info(&e.into_writer()).unwrap();
    state
        .start(with(-48), "create")
        .unwrap()
        .pending
        .check_info(&[0xa0])
        .unwrap();
}

#[test]
fn extensions_and_selection_survive_json_round_trip() {
    let mut v = options();
    v["extensions"] = json!({"prf":{"eval":{"first":"AQ","second":"Ag"}},"credBlob":"Bw","largeBlob":{"support":"preferred"}});
    v["excludeCredentials"] = json!([{"id":"BQ","type":"public-key","transports":["usb"]}]);
    let opts: Options = serde_json::from_value(v).unwrap();
    let p = prepare(serde_json::to_value(opts).unwrap()).unwrap();
    assert_eq!(p.request.ext.cred, Some(vec![7]));
    assert_eq!(p.request.ext.salts.len(), 64);
    assert_eq!(p.request.credentials, vec![vec![5]]);
    assert!(matches!(p.request.ext.large, ctap::Large::Preferred));
    assert!(matches!(
        p.request.kind,
        ctap::Kind::Create {
            discoverable: true,
            ..
        }
    ));
}

#[test]
fn forged_assertions_do_not_replace_good_records() {
    use p256::ecdsa::{Signature, SigningKey, signature::Signer};
    let signing = SigningKey::from_slice(&[42; 32]).unwrap();
    let bytes = signing.verifying_key().to_sec1_point(false);
    let mut cose = minicbor::Encoder::new(Vec::new());
    let point = bytes.as_bytes();
    cose.map(5)
        .unwrap()
        .i8(1)
        .unwrap()
        .i8(2)
        .unwrap()
        .i8(3)
        .unwrap()
        .i8(-7)
        .unwrap()
        .i8(-1)
        .unwrap()
        .i8(1)
        .unwrap()
        .i8(-2)
        .unwrap()
        .bytes(&point[1..33])
        .unwrap()
        .i8(-3)
        .unwrap()
        .bytes(&point[33..])
        .unwrap();
    let key = verify::Key::parse(&mut minicbor::Decoder::new(&cose.into_writer())).unwrap();
    let mut state = Playground::default();
    state.records.push(Record {
        id: vec![7],
        rp: "localhost".into(),
        origin: "https://localhost".into(),
        key,
        name: "test".into(),
        user: vec![1],
        count: 1,
    });
    for (rp, user, flags, count, tamper) in [
        ("other", 1, 5, 2u32, false),
        ("localhost", 2, 5, 2, false),
        ("localhost", 1, 4, 2, false),
        ("localhost", 1, 5, 1, false),
        ("localhost", 1, 5, 2, true),
        ("localhost", 1, 5, 2, false),
    ] {
        let opts: Options = serde_json::from_value(
            json!({"rpId":"localhost","challenge":fresh().unwrap(),"userVerification":"discouraged"}),
        )
        .unwrap();
        let p = opts.prepare(false, "https://localhost").unwrap();
        let mut op = state.start(p, "get").unwrap();
        let mut auth = sha256(rp.as_bytes()).to_vec();
        auth.push(flags);
        auth.extend(count.to_be_bytes());
        let sig: Signature = signing.sign(&op.pending.message(&auth));
        let mut der = sig.to_der().as_bytes().to_vec();
        if tamper {
            der[6] ^= 1;
        }
        let mut e = minicbor::Encoder::new(vec![0]);
        e.map(4)
            .unwrap()
            .u8(1)
            .unwrap()
            .map(1)
            .unwrap()
            .str("id")
            .unwrap()
            .bytes(&[7])
            .unwrap()
            .u8(2)
            .unwrap()
            .bytes(&auth)
            .unwrap()
            .u8(3)
            .unwrap()
            .bytes(&der)
            .unwrap()
            .u8(4)
            .unwrap()
            .map(1)
            .unwrap()
            .str("id")
            .unwrap()
            .bytes(&[user])
            .unwrap();
        let info = [0, 0xa0];
        assert!(matches!(
            state.receive(&mut op.pending, &info),
            Ok(Progress::Send(ref frame)) if frame.first()==Some(&2)
        ));
        let expected = rp == "localhost" && user == 1 && count == 2 && !tamper && flags == 5;
        let result = state.receive(&mut op.pending, &e.into_writer());
        assert_eq!(
            matches!(result, Ok(Progress::Done(_))),
            expected,
            "{:?}",
            result.err()
        );
        assert_eq!(state.records[0].count, if expected { 2 } else { 1 });
    }
}

#[test]
fn required_verification_never_downgrades_to_presence() {
    let v = json!({"rpId":"localhost","challenge":fresh().unwrap(),"userVerification":"required"});
    let options: Options = serde_json::from_value(v).unwrap();
    let mut state = Playground::default();
    let mut op = state
        .start(options.prepare(false, "https://localhost").unwrap(), "get")
        .unwrap();
    let mut data = sha256(b"localhost").to_vec();
    data.extend([1, 0, 0, 0, 0]);
    assert!(op.pending.header(&data, false).is_err());
    assert!(
        state
            .receive(&mut op.pending, &[0, 0xa0])
            .err()
            .unwrap()
            .to_string()
            .contains("Verification unavailable")
    );
}
