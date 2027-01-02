// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! Extract one named UF2 in memory, without ever creating paths from a tar header.
use std::io::{Read, Take};
use wasm_bindgen::prelude::*;

const MAX_ARCHIVE: u64 = 100 * 1024 * 1024;
const MAX_IMAGE: usize = 32 * 1024 * 1024;
const BLOCK: usize = 512;

#[wasm_bindgen]
pub fn preview(bytes: &[u8], variant: &str, size: usize) -> Result<Vec<u8>, String> {
    let stream = ruzstd::decoding::StreamingDecoder::new(bytes)
        .map_err(|_| "Invalid preview compression")?;
    member(stream.take(MAX_ARCHIVE), variant, size)
}

fn member(mut tar: Take<impl Read>, variant: &str, size: usize) -> Result<Vec<u8>, String> {
    if !matches!(variant, "display" | "default" | "token2-pico") || !(1..=MAX_IMAGE).contains(&size)
    {
        return Err("Invalid preview selection".into());
    }
    let file = format!("firmware-{variant}.uf2");
    let mut block = [0; BLOCK];
    while tar.read_exact(&mut block).is_ok() && block != [0; BLOCK] {
        let field = |s: &[u8]| {
            std::str::from_utf8(s)
                .ok()
                .and_then(|v| usize::from_str_radix(v.trim_matches([' ', '\0']), 8).ok())
        };
        let Some(len) = field(&block[124..136]).filter(|&n| n <= MAX_IMAGE) else {
            return Err("Invalid preview entry size".into());
        };
        let entry = block[..100].split(|&b| b == 0).next().unwrap_or_default();
        if entry == file.as_bytes() && matches!(block[156], 0 | b'0') && block[345] == 0 {
            if len != size {
                return Err("Preview entry size mismatch".into());
            }
            let mut image = vec![0; len];
            tar.read_exact(&mut image)
                .map_err(|_| "Incomplete preview")?;
            return Ok(image);
        }
        let padded = len.next_multiple_of(BLOCK) as u64;
        if std::io::copy(&mut tar.by_ref().take(padded), &mut std::io::sink()).ok() != Some(padded)
        {
            return Err("Incomplete archive".into());
        }
    }
    Err("No matching board in the preview".into())
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
