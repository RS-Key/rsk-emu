<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Device diagnostics

First run the [driver-free check](../SKILL.md). Use one engine, board
and disposable key at a time. An export without a consumer tests startup.
Testing a browser through the system passkey dialog, PC/SC or picotool
requires an importer. For the built-in client, use [Requests](requests.md). For an external VM follow the [guest guide](https://docs.rskey.dev/emulator/external-usb.html).
Keep physical devices and unrelated sign-in prompts out of this test.

## Separate host setup from device startup

With permission to attach a temporary USB key on the test host, run

```sh
rsk-emu doctor --json
rsk-emu doctor --usb --backend native --json
```

Read the fields even when bare doctor exits successfully. The USB check
attaches and removes its own key. Expect `connection.ok` true and phase
`complete`. Use `--wait-pcsc` for the reader check on a CCID-enabled build.
For firmware-specific behavior repeat with `--backend picoem`.

Start a managed key only after the chosen client and driver are available.
For a combined HID and CCID test use

```sh
rsk-emu start --name alice --backend native --board default --wait-pcsc
rsk-emu status alice --json
```

For HID alone omit `--wait-pcsc`. Stop with `rsk-emu stop alice` on every
exit after a successful start. Release client handles first.

| Observation | Next check |
| --- | --- |
| Missing owner or fault | Check `list`, the private library, startup output and [recovery](https://docs.rskey.dev/emulator/recovery.html). Avoid deleting locks. |
| No listener yet | Check the selected build, boot progress and panel onboarding. Bound the wait. |
| Listener up, `usb` false | On an export check the external importer. On a managed key check the local USB/IP client and driver. |
| Attached, `ready` false | Inspect enabled interfaces. Wait for discovery and compare HID and reader fields separately. |
| Ready, client open fails | Re-read the current paths after reconnect. Check permissions, service state and competing clients. |
| Backend changed during comparison | Check `build`, the selected saved key and its pinned configuration. Start a fresh temporary comparison. |

A managed connection can discover only the interfaces requested at startup.
A missing `reader` without `--wait-pcsc` on a composite key is inconclusive.
On Linux check PC/SC service and CCID support for the exact USB identity.
On Windows record the USB/IP client version and the desktop session where
the system dialog appeared. On macOS check the MacUSBIP client and that
the application reopened its current HID path.

## Test one interface at a time

Use the [manual's clients](https://docs.rskey.dev/emulator/integrations.html)
from a trusted copy in a dedicated Python environment. Pass the same key
name and library to both the CLI and the script. Restrict each client to
the endpoint reported for that virtual key.

1. For FIDO HID use `python get_info.py alice` with python-fido2 2.x.
   Expect supported CTAP versions and the PIN state. A fresh key can
   report Client PIN false. GetInfo alone needs no presence.
2. For WebAuthn use a fresh browser profile, a test origin and a test
   account. Start registration, select **Security key**, verify the
   request on the virtual device and answer it once. Sign in with a
   fresh challenge. Verify the registration and assertion at the relying
   party. Record the requested and selected algorithms and the last
   observed CTAP operation. A browser error before MakeCredential needs
   separate OS and transport evidence.
3. For CCID install the reader prerequisites in the test environment.
   Use `python select_piv.py alice` with pyscard. Expect PIV SELECT
   `9000`. Distinguish an unavailable reader, a card connection error
   and an APDU status word. This check needs no PIN or key change.

For a negative test cancel or deny a separate request where supported.
Check the refusal and the next successful operation in the same session.
See [connections](https://docs.rskey.dev/emulator/connections.html) for
current discovery semantics.

## Inspect the virtual bootloader

Use a disposable Picoem key over managed USB/IP with exclusive access to
an isolated host. Stop if a real board or another BOOTSEL device is present.
The key name scopes emulator commands. **picotool chooses a USB device
independently.** Never use an ambiguous target.

```sh
rsk-emu start --name lab --backend picoem --board default
rsk-emu status lab --json
rsk-emu bootsel lab
rsk-emu status lab --json
```

Wait for the virtual RP2350 in bootloader mode, USB ID `2e8a:000f`.
Confirm exactly one matching virtual device on the importing host before
running `picotool info -a`. Expect a readable RP2350 report. On failure
separate discovery and permission errors from a timeout during a transfer.
Record picotool and driver versions, the active board and the failing phase.

Finish transfers and safely unmount any mounted virtual disk. Return to
firmware with `rsk-emu restart lab`, re-read status, verify the expected
authenticator identity and stop with `rsk-emu stop lab`. For an external
importer follow the [detach sequence](https://docs.rskey.dev/emulator/backends.html#use-picotool-with-picoem).
Check that the test import disappeared.

When a write regression is explicitly in scope use the project's
[isolated readback suite](https://docs.rskey.dev/emulator/protocol-tests.html#picoboot-through-usbip)
on both virtual boards. Verify the intended image, compare saved bytes,
restore the test fixture and confirm normal firmware startup. Keep
writes outside routine diagnosis.
