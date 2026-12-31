// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn configured(port: u16, vid_pid: [u8; 4]) -> impl FnMut(u8, &[u8], u32) -> Vec<u8> {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut import = [0; 40];
    import[..4].copy_from_slice(&[1, 17, 128, 3]);
    import[8..15].copy_from_slice(b"rsk-emu");
    socket.write_all(&import).unwrap();
    let mut device = [0; 320];
    socket.read_exact(&mut device).unwrap();
    assert_eq!(&device[308..312], &vid_pid);

    let mut seq = 0u32;
    let mut transfer = move |ep: u8, out: &[u8], want: u32| {
        seq += 1;
        let mut submit = [0; 48];
        submit[3] = 1;
        submit[4..8].copy_from_slice(&seq.to_be_bytes());
        submit[15] = u8::from(want != 0);
        submit[19] = ep;
        let size = want.max(out.len() as u32);
        submit[24..28].copy_from_slice(&size.to_be_bytes());
        if ep == 0 {
            submit[40..].copy_from_slice(&[0, 9, 1, 0, 0, 0, 0, 0]); // SET_CONFIGURATION
        }
        socket.write_all(&submit).unwrap();
        socket.write_all(out).unwrap();
        let mut ret = [0; 48];
        socket
            .read_exact(&mut ret)
            .unwrap_or_else(|e| panic!("URB {seq} ep{ep} want {want}: {e}"));
        assert_eq!(ret[3], 3);
        assert_eq!(ret[4..8], seq.to_be_bytes());
        assert_eq!(ret[20..24], [0; 4], "URB {seq}");
        let actual = u32::from_be_bytes(ret[24..28].try_into().unwrap());
        assert!(actual <= size);
        if want == 0 {
            assert_eq!(actual, size);
            return Vec::new();
        }
        let mut data = vec![0; actual as usize];
        socket.read_exact(&mut data).unwrap();
        data
    };
    transfer(0, &[], 0);
    transfer
}

#[test]
fn native_auto_button_enforces_the_reset_window() {
    use rsk_fido::{CTAP2_OK, CtapError, consts::CTAP_RESET};
    use rsk_usb::ctaphid::{
        CID_BROADCAST, CTAPHID_CBOR, CTAPHID_INIT, CTAPHID_KEEPALIVE, HID_RPT_SIZE,
    };

    let app = super::Labless::new();
    let row = app.ok(&[
        "start",
        "--name",
        "one",
        "--backend",
        "native",
        "--board",
        "default",
        "--auto",
        "--offline",
        "--export-only",
    ]);
    assert_eq!(row["build"]["presence"], "auto");
    let port = u16::try_from(row["export_port"].as_u64().unwrap()).unwrap();
    let mut transfer = configured(port, [0x12, 0x09, 0xf1, 0xd2]);
    let mut exchange = |channel: [u8; 4], command: u8, payload: &[u8]| {
        let mut frame = [0; HID_RPT_SIZE];
        frame[..4].copy_from_slice(&channel);
        frame[4] = command;
        frame[5..7].copy_from_slice(&(payload.len() as u16).to_be_bytes());
        frame[7..7 + payload.len()].copy_from_slice(payload);
        // The default composite profile has the keyboard on IN 1 and FIDO on OUT 1 / IN 2.
        transfer(1, &frame, 0);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let reply = transfer(2, &[], HID_RPT_SIZE as u32);
            assert_eq!(reply.len(), HID_RPT_SIZE);
            assert_eq!(reply[..4], channel);
            if reply[4] == CTAPHID_KEEPALIVE {
                assert!(Instant::now() < deadline, "still waiting for presence");
                continue;
            }
            assert_eq!(reply[4], command);
            let len = u16::from_be_bytes([reply[5], reply[6]]);
            break reply[7..7 + usize::from(len)].to_vec();
        }
    };
    let nonce = b"reset-up";
    let init = exchange(CID_BROADCAST.to_be_bytes(), CTAPHID_INIT, nonce);
    assert_eq!(&init[..8], nonce);
    let cid = init[8..12].try_into().unwrap();
    assert_eq!(exchange(cid, CTAPHID_CBOR, &[CTAP_RESET]), [CTAP2_OK]);
    std::thread::sleep(Duration::from_secs(13));
    assert_eq!(
        exchange(cid, CTAPHID_CBOR, &[CTAP_RESET]),
        [CtapError::NotAllowed as u8]
    );
}

pub(super) fn picoboot(port: u16) {
    let mut transfer = configured(port, [0x2e, 0x8a, 0, 0x0f]);

    // Write one SRAM page, then read it as requested by libusb and as
    // forwarded by WinUSB through usbip-win2. Both must end after four packets.
    let mut cmd = [0; 32];
    cmd[..4].copy_from_slice(&0x431fd10bu32.to_le_bytes());
    cmd[8] = 0x05;
    cmd[9] = 8;
    cmd[12..16].copy_from_slice(&256u32.to_le_bytes());
    cmd[16..20].copy_from_slice(&0x20081000u32.to_le_bytes());
    cmd[20..24].copy_from_slice(&256u32.to_le_bytes());
    let payload: Vec<u8> = (0..=255).collect();
    transfer(3, &cmd, 0);
    transfer(3, &payload, 0);
    assert!(transfer(4, &[], 512).is_empty());
    cmd[8] = 0x84;
    for want in [256, 512] {
        cmd[4] += 1;
        transfer(3, &cmd, 0);
        assert_eq!(transfer(4, &[], want), payload);
        transfer(3, &[0], 0);
    }
}
