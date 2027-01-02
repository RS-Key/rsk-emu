---
name: rsk-emu
description: Run, build and diagnose RS-Key Emulator (rsk-emu) virtual USB security keys. Use for Native or Picoem on the button and touchscreen boards, FIDO2 or WebAuthn, CCID and PC/SC, USB/IP, virtual BOOTSEL, custom firmware ELF images, the Control API, CLI automation, the browser emulator, Requests, desktop problems and regression tests.
---

<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator

Start with the narrowest experiment that can answer the question. Use test
identities and a fresh library. A copied key or snapshot can authenticate
to the same accounts. Keep the library, recordings, control endpoints,
PINs and device identifiers private.

## Choose a path

| Task | Read first |
| --- | --- |
| Install a package, choose a board, build the executable or compare a local firmware checkout | [Setup and sources](references/setup.md) |
| Use the CLI or desktop, keep a key across runs, take a snapshot, handle a prompt or stop a session | [Sessions and input](references/sessions.md) |
| Try a browser board, build the WASM site or send WebAuthn, CTAP2 or APDU traffic in Requests | [Requests and the browser](references/requests.md) |
| Diagnose startup, USB/IP, WebAuthn, a missing reader or picotool in BOOTSEL | [Device diagnostics](references/devices.md) |
| Drive the Control API, collect a minimal trace or choose regression tests | [Automation and evidence](references/automation.md) |

Use Native for quick applet behavior. Use Picoem for the RP2350, firmware
boot, peripheral timing, virtual flash and boot ROM. Choose `default` for
a BOOT button and `display` for touch. Reproduce the reported combination
before comparing another one. Keep the firmware source, features and input
policy fixed when comparing engines.

## First desktop check without a USB driver

Use a fresh shell. Select exactly one block. If the temporary path cannot
be created or set, stop. On Windows let the emulator create the library
with its own permissions.

**macOS or Linux**

```sh
umask 077
lab=$(mktemp -d) && export RSK_EMU_HOME="$lab"
```

**Windows PowerShell**

```powershell
$env:RSK_EMU_HOME = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
```

Keep this environment for every command in the experiment. Check the
executable and inventory before starting. Unexpected keys mean the
isolation check failed.

```sh
rsk-emu --version
rsk-emu list --json
rsk-emu doctor --backend native --export-only --json
```

Expect an empty inventory and successful Native prerequisites. If the
binary is missing, use [setup](references/setup.md). Stop at a failed
step and inspect the specific failure. Once start succeeds, always run
the matching stop, including after an assertion fails.

```sh
rsk-emu start --name probe --backend native --board default --export-only
rsk-emu status probe --json
rsk-emu step probe --json
rsk-emu events probe --after 0 --timeout 1 --json
rsk-emu stop probe
rsk-emu list --json
```

Wait for `process` and `listening` with `fault` false. With no importer,
`usb` and `ready` can stay false. Match the marker's `step` to an event
with the same session and sequence. Expect an empty inventory again.
This checks the owner and event stream. A WebAuthn or smart card claim
needs a separate client operation.

## Boundaries

- Keep exports on loopback. Attach to the OS only for a test that requires
  it, with permission. Check for other devices before using a client that
  chooses its own target. Stop on ambiguous identification.
- Preserve the user's library and running sessions. Only stop, restore
  or delete disposable state created for this experiment. Stop a saved
  device before copying it. Keep the working shell until cleanup finishes.
- Do not change drivers, elevate, clear quarantine, disable OS protections,
  flash a physical device or program OTP as part of this workflow.
- Treat profiles, firmware checkouts and executable build inputs as code.
  Verify their source. Use `rsk-emu COMMAND --help` for the installed
  version and follow the repository's contribution rules for edits.

Report OS and architecture, executable version, engine, board, firmware
identity, input mode, transport, expected and observed behavior, cleanup
and any untested layer. Link to the [manual](https://docs.rskey.dev/emulator/overview.html)
for user instructions. The files here travel together with this skill.
