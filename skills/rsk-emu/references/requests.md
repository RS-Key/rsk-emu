<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2027 RS-Key contributors -->

# Requests and the browser emulator

## Choose the client

- Use [the browser emulator](https://emu.rskey.dev/) for a virtual
  Picoem board inside one tab. Its **Requests** panel talks directly
  to the virtual USB interfaces. An RP ID entered here identifies a
  simulated relying party. Other sites and system apps cannot use the key.
- Use desktop **Requests** to compare Native and Picoem. Create an
  **Export only** key, select it and use **Connect to virtual USB**.
  If another client owns the bus, stop here. Avoid detaching another
  session or switching devices to make the request succeed.
- Use [system USB/IP](devices.md) to test an actual system passkey
  dialog, browser origin checks or PC/SC discovery. Release virtual
  USB in Requests before trying another client on the same key.

## Exercise one exchange

1. Use a disposable key. Check its name, board, engine and firmware.
   On an LCD, complete or skip the device menu setup. The menu PIN
   and the FIDO PIN have different roles.
2. Open **Requests**, select **CTAP2 → GetInfo** and send once.
   Expect CTAP status 0x00. Inspect the response and check that
   the same exchange appears in Timeline. Record capabilities relevant
   to the case before choosing an algorithm or UV policy.
3. For a passkey, select **WebAuthn** and review the form or JSON.
   Create a test passkey, approve on the selected board, then use
   **Authenticate** in the result. Check the RP, flags, signature
   and counter. Evaluate attestation trust separately. Use a fresh
   challenge after cancellation, timeout or failure.
4. For smart cards, choose OpenPGP, PIV or OATH. Start with **Select
   application** and check for SW1/SW2 9000. An operation that follows
   SELECT can return its own error. Check both events. Use only a
   disposable account for the public TOTP test seed.
5. For a negative test, cancel a waiting request and check that the
   next GetInfo works on the same session. Avoid replaying an operation
   to collect an event that already exists.

Structured CTAP templates supply starting parameters. Include required
PIN/UV authorization when the operation calls for it. Vendor requests
select the command from USB bcdDevice. Raw sends the entered bytes
as CTAP or APDU. Keep raw inputs, credentials, responses and screenshots
containing them private. Prefer the operation, duration, status and
event numbers for a report.

## Separate website and firmware failures

Use an isolated browser profile. A temporary board disappears on stop
or reload. A saved key belongs to one browser profile and origin.
Open it from the library. Close the owning tab before trying another
tab. Preserve the existing profile and its data when debugging storage.

For a local build, check the wasm32 target, the exact wasm-bindgen-cli
version in web/Cargo.toml, and wasm-opt from Binaryen. Run `cargo emu web`
at the emulator root and serve `target/web` on loopback or HTTPS.
Check that both WASM modules, the worker and boot ROM load. If the
release catalog lags, supply the matching, verified UF2 files in
`RSK_EMU_WEB_FIRMWARE` at build time. The builder checks their digests.
Select the right board for a local UF2. An image for another board
should fail before a saved key changes.

Record the browser, site or build revision, board and firmware source.
Distinguish a worker boot, a completed transfer and a verified assertion.
See [browser setup](https://docs.rskey.dev/emulator/web.html) for the
current build commands.
