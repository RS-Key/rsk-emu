// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

//! Assemble the same self-contained viewer for a checkpoint and a final archive.
//! Only the fixed script and style sheet receive CSP hashes.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

fn license(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn hash(text: &str) -> String {
    STANDARD.encode(Sha256::digest(text))
}

static TEMPLATE: LazyLock<String> = LazyLock::new(|| {
    // HTML normalizes CRLF before checking CSP, including on Windows.
    let script = include_str!("viewer.js").replace("\r\n", "\n");
    let style = include_str!("viewer.css")
        .replace("\r\n", "\n")
        .replace(
            "FONT_REGULAR",
            &STANDARD.encode(include_bytes!("../ui/assets/Geist.ttf")),
        )
        .replace(
            "FONT_BOLD",
            &STANDARD.encode(include_bytes!("../ui/assets/Geist-SemiBold.ttf")),
        )
        .replace(
            "FONT_MONO",
            &STANDARD.encode(include_bytes!("../ui/assets/GeistMono.ttf")),
        );
    include_str!("../report.html")
        .replace("SCRIPT_HASH", &hash(&script))
        .replace("STYLE_HASH", &hash(&style))
        .replace("VIEWER_SCRIPT", &script)
        .replace("VIEWER_STYLE", &style)
        .replace("RS_KEY_MARK", include_str!("mark.svg"))
        .replace(
            "LICENSE_SANS",
            &license(include_str!("../ui/assets/geist-LICENSE.txt")),
        )
        .replace(
            "LICENSE_MONO",
            &license(include_str!("../ui/assets/geist-mono-LICENSE.txt")),
        )
});

pub(super) fn render(data: &str) -> String {
    TEMPLATE.replacen("REPORT_JSON", &data.replace('<', "\\u003c"), 1)
}
