// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

//! USB/IP client for a specific local export. Never enumerate host devices.
use super::*;
use crate::app::card_wire::{Card, Step};
use crate::usbip::*;
use rsk_emu_chip::desc;
use rsk_usb::{ccid::MAX_CCID_MSG, ctaphid::*};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};

pub(super) struct Bus {
    socket: TcpStream,
    sequence: u32,
    pub bcd: u16,
    hid: Option<(u8, u8)>,
    ccid: Option<(u8, u8)>,
    cid: Option<u32>,
    card: Card,
}

pub(super) struct Cancel(TcpStream);
impl Cancel {
    pub fn abort(self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Bus {
    pub fn connect(path: &Path, session: &str, port: u16) -> Result<Self> {
        let check = || -> Result<Value> {
            let s = ipc::request(path, json!({"action":"status"}))?;
            ensure!(
                s["session"] == session
                    && s["process"] == true
                    && s["host"] == false
                    && s["transport"] == "usbip"
                    && s["export_port"] == port
                    && s["bootloader"] != true,
                "The selected virtual USB device changed"
            );
            Ok(s)
        };
        ensure!(check()?["usb"] == false, "Another USB client is connected");
        let socket =
            TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2))?;
        let mut bus = Self {
            socket,
            sequence: 0,
            bcd: 0,
            hid: None,
            ccid: None,
            cid: None,
            card: Card::default(),
        };
        bus.socket.set_nodelay(true)?;
        let transfer_timeout = Some(Duration::from_secs(3));
        bus.socket.set_read_timeout(transfer_timeout)?;
        bus.socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        let import = OpHeader {
            version: VERSION,
            code: OP_REQ_IMPORT,
            status: 0,
        }
        .encode();
        let mut id = [0; BUSID_LEN];
        id[..BUSID.len()].copy_from_slice(BUSID.as_bytes());
        bus.socket.write_all(&import)?;
        bus.socket.write_all(&id)?;
        let mut head = [0; OP_HEADER_LEN];
        bus.socket
            .read_exact(&mut head)
            .context("The USB export is busy or closed")?;
        ensure!(
            OpHeader::parse(&head)
                == Some(OpHeader {
                    version: VERSION,
                    code: OP_REP_IMPORT,
                    status: 0
                }),
            "USB import refused"
        );
        let mut info = [0; USB_DEVICE_LEN];
        bus.socket.read_exact(&mut info)?;
        ensure!(
            info[DEV_PATH_LEN..DEV_PATH_LEN + BUSID_LEN] == id,
            "Wrong USB bus"
        );
        // Picoem acknowledges import before the cold firmware has started USB.
        bus.socket.set_read_timeout(Some(Duration::from_secs(30)))?;
        let descriptor = bus
            .descriptor(0x80, 1, 0, 18)
            .context("Read the USB device descriptor after startup")?;
        bus.socket.set_read_timeout(transfer_timeout)?;
        let config = bus.descriptor(0x80, 2, 0, 9)?;
        let len = u16::from_le_bytes(
            config
                .get(2..4)
                .context("Missing configuration")?
                .try_into()?,
        );
        ensure!(
            (9..=4096).contains(&len),
            "Invalid USB configuration length"
        );
        let config = bus.descriptor(0x80, 2, 0, len)?;
        let device = desc::Device::new(descriptor, config).map_err(anyhow::Error::msg)?;
        bus.bcd = device.bcd();
        bus.ccid = device.ccid();
        for iface in &device.interfaces {
            if let Some(size) = iface.report_len.filter(|n| *n > 0 && *n <= 4096) {
                let report = bus.descriptor(0x81, 0x22, iface.number, size)?;
                if desc::is_fido_report(&report) {
                    bus.hid = iface.interrupt_pair();
                    break;
                }
            }
        }
        bus.transfer(
            0,
            [0, 9, device.configuration_value(), 0, 0, 0, 0, 0],
            &[],
            0,
        )?;
        let until = Instant::now() + Duration::from_secs(2);
        while check()?["usb"] != true {
            ensure!(
                Instant::now() < until,
                "USB attachment was not confirmed by the selected owner"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(bus)
    }
    pub fn cancellation(&self) -> Result<Cancel> {
        Ok(Cancel(self.socket.try_clone()?))
    }
    fn descriptor(&mut self, recipient: u8, kind: u8, index: u8, len: u16) -> Result<Vec<u8>> {
        let [lo, hi] = len.to_le_bytes();
        self.transfer(
            0,
            [recipient, 6, 0, kind, index, 0, lo, hi],
            &[],
            usize::from(len),
        )
    }
    fn transfer(&mut self, ep: u8, setup: [u8; 8], out: &[u8], want: usize) -> Result<Vec<u8>> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .context("USB sequence exhausted")?;
        let len = want.max(out.len());
        let mut header = [0; CMD_HEADER_LEN];
        header[..4].copy_from_slice(&CMD_SUBMIT.to_be_bytes());
        header[4..8].copy_from_slice(&self.sequence.to_be_bytes());
        header[15] = u8::from(want > 0);
        header[19] = ep;
        header[24..28].copy_from_slice(&u32::try_from(len)?.to_be_bytes());
        header[40..].copy_from_slice(&setup);
        self.socket.write_all(&header)?;
        self.socket.write_all(out)?;
        let mut reply = [0; CMD_HEADER_LEN];
        self.socket.read_exact(&mut reply)?;
        ensure!(
            reply[..4] == RET_SUBMIT.to_be_bytes() && reply[4..8] == header[4..8],
            "Wrong USB transfer"
        );
        ensure!(reply[20..24] == [0; 4], "Virtual USB transfer failed");
        let actual = u32::from_be_bytes(reply[24..28].try_into()?) as usize;
        ensure!(
            actual <= len && (want > 0 || actual == len),
            "Wrong USB transfer length"
        );
        let mut data = vec![0; actual.min(want)];
        self.socket.read_exact(&mut data)?;
        Ok(data)
    }

    fn hid(&mut self, cid: u32, command: u8, data: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            data.len() <= CTAP_MAX_MESSAGE,
            "CTAP message exceeds the channel limit"
        );
        let (input, output) = self.hid.context("No FIDO HID interface")?;
        for report in TxFrames::new(cid, command, data) {
            self.transfer(output, [0; 8], &report, 0)?;
        }
        let mut rx = Box::<Reassembler>::default();
        loop {
            let frame = self.transfer(input, [0; 8], &[], HID_RPT_SIZE)?;
            match rx.feed(frame.as_slice().try_into()?) {
                Outcome::None => {}
                Outcome::Error(_, status) => anyhow::bail!("HID framing error {status:02X}"),
                Outcome::Message(channel, op) => {
                    ensure!(channel == cid, "Unexpected HID channel");
                    if op == CTAPHID_KEEPALIVE {
                        continue;
                    }
                    if op == CTAPHID_ERROR {
                        anyhow::bail!(
                            "CTAPHID error {:02X}",
                            rx.message().first().context("missing HID error")?
                        )
                    }
                    ensure!(op == command, "Wrong CTAPHID response");
                    return Ok(rx.message().to_vec());
                }
            }
        }
    }

    fn apdu(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let (out, input) = self.ccid.context("No CCID interface")?;
        let mut command = Some(self.card.start(data).map_err(anyhow::Error::msg)?);
        loop {
            if let Some(mut frame) = command.take() {
                self.transfer(out, [0; 8], &rsk_secret::WipeGuard::new(&mut frame), 0)?;
            }
            let message = self.transfer(input, [0; 8], &[], MAX_CCID_MSG)?;
            match self.card.receive(&message).map_err(anyhow::Error::msg)? {
                Step::Send(next) => command = Some(next),
                Step::Wait => {}
                Step::Done(bytes) => return Ok(bytes),
            }
        }
    }
    pub fn exchange(&mut self, card: bool, bytes: &[u8], timeout: Duration) -> Result<Vec<u8>> {
        self.socket.set_read_timeout(Some(timeout))?;
        if card {
            return self.apdu(bytes);
        }
        let cid = if let Some(cid) = self.cid {
            cid
        } else {
            let mut nonce = [0u8; 8];
            getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("No OS entropy"))?;
            let reply = self.hid(CID_BROADCAST, CTAPHID_INIT, &nonce)?;
            ensure!(reply.starts_with(&nonce), "CTAPHID channel nonce mismatch");
            let cid =
                u32::from_le_bytes(reply.get(8..12).context("No CTAPHID channel")?.try_into()?);
            ensure!(cid != 0 && cid != CID_BROADCAST, "Invalid channel");
            self.cid = Some(cid);
            cid
        };
        self.hid(cid, CTAPHID_CBOR, bytes)
    }
}

#[cfg(test)]
#[path = "usb_tests.rs"]
mod tests;
