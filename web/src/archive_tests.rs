// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;

#[test]
fn selects_a_regular_file_with_the_requested_board_and_size() {
    let mut data = vec![0; BLOCK * 4];
    for (header, name) in data.chunks_mut(2 * BLOCK).zip(["default", "display"]) {
        let file = format!("firmware-{name}.uf2");
        header[..file.len()].copy_from_slice(file.as_bytes());
        header[124..136].copy_from_slice(b"00000000003\0");
    }
    data[3 * BLOCK..3 * BLOCK + 3].copy_from_slice(b"lcd");
    let extract = |bytes: &[u8], size| member(bytes.take(MAX_ARCHIVE), "display", size);
    assert_eq!(extract(&data, 3).unwrap(), b"lcd");
    assert!(extract(&data, 4).is_err());
    assert!(extract(&data[..3 * BLOCK + 2], 3).is_err());
    assert!(member(data.as_slice().take(BLOCK as u64), "display", 3).is_err());
    data[2 * BLOCK + 156] = b'2';
    assert!(extract(&data, 3).is_err());
}
