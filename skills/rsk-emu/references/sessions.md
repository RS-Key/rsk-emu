<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Sessions and input

Start with the private library in [SKILL.md](../SKILL.md). Use one shell
or pass the same absolute `RSK_EMU_HOME` to each client. Run each line
separately. Check success before continuing. Choose unused names.

## A saved key and a disposable copy

```sh
rsk-emu create sample
rsk-emu start sample --export-only
rsk-emu status sample --json
rsk-emu step sample --json
rsk-emu stop sample
rsk-emu start sample --export-only
rsk-emu status sample --json
rsk-emu stop sample
rsk-emu snapshot create sample clean
rsk-emu start --snapshot clean --name trial --export-only
rsk-emu inspect trial --json
rsk-emu stop trial
```

- `create` leaves a stopped device. `start sample` reopens it. Expect
  the same device ID and a new session. A marker belongs to one session.
- `start --name sample` requests a new temporary instance. Use a distinct
  name to prevent confusion. Stopping a temporary copy discards its changes.
- A snapshot preserves credentials and USB identity. Keep only one copy
  attached. For a sign-in test, enroll a test account before taking the
  snapshot and retain the matching server record. Reopen with a fresh
  challenge and check the response at the relying party.

Clean up only if both creation commands succeeded here, the library is
still the fresh test directory and the keys are stopped.

```sh
rsk-emu snapshot show clean
rsk-emu snapshot delete clean --yes
rsk-emu delete sample --yes
rsk-emu list --json
```

Expect an empty inventory. Keep any unrelated entry untouched. Close the
test shell when finished. An environment variable going out of scope
leaves files behind. Remove only the private scratch directory you created
after checking for running owners and retaining necessary sanitized evidence.

## Exercise both boards

Use the first check in SKILL.md once per combination. Substitute the engine
and board in `doctor` and `start`. Stop each probe before reusing its name.

| Backend | Board | What to observe |
| --- | --- | --- |
| native | default | Manual BOOT confirmation or supported denial |
| native | display | Host-rendered screen and prompt decisions |
| picoem | default | RP2350 firmware boot, button timing and USB handoff |
| picoem | display | Firmware boot, panel initialization and input readiness |

For a touchscreen example run

```sh
rsk-emu doctor --backend picoem --board display --export-only --json
rsk-emu start --name screen --backend picoem --board display --export-only
rsk-emu status screen --json
rsk-emu panel screen --json
rsk-emu prompt screen --json
```

Expect a panel. The display alias can expand to
`waveshare-rp2350-touch-lcd-2.8` in `build.board`. Check for a fault and
poll within a deadline for the screen or USB listener. A fresh key can
need onboarding first. Wait for input readiness. On this disposable key
only, if the current selection has purpose `onboarding` and offers
`skip`, choose it once with `rsk-emu select skip --name screen`.
Read the next prompt. Finish with `rsk-emu stop screen`.

## Answer the request you started

On a managed test key named `probe`, initiate a known client operation.
Read `rsk-emu capabilities probe --json` and `rsk-emu prompt probe --json`.
Verify the operation, relying party and intended account. A missing prompt
can mean that the application has yet to send anything. Check events and
client errors before retrying.

- For a button prompt, run `rsk-emu touch probe`. To test refusal use
  `rsk-emu deny probe` only if offered. On a Picoem button key, cancel
  in the client or wait for the deadline.
- For a display, prefer a supported semantic action such as `select` or
  `approve`. Use `rsk-emu wake probe` for a sleeping screen. For layout
  tests derive pixel coordinates from the current panel and use
  `press --x X --y Y --duration MS --name probe`. Avoid blind taps.
  Supply test PINs through a private file only when the test requires
  them. Keep values out of the command line, terminal history and reports.
- In scripts, bind each answer to the current session and prompt token.
  A stale request requires another read. On a busy lease, wait for the
  owner. See [automation](automation.md) for correlation and cleanup.
- Use `--auto` only for unattended button tests in isolation. Keep manual
  confirmation when testing presence, refusal or deadlines. Delivery of
  input still needs a result from the calling application.

## Desktop comparison

Launch `rsk-emu gui` from the test shell to inherit the same library.
Check the selected key, backend, board and connection before starting
an operation. Use **Focus** for input, **Workbench** to inspect the
exchange and **Timeline** to correlate the request with its result.
Unlock rotation to inspect the model. Lock it again or press Escape
to return to the front. During a button request try **Press BOOT** or
Space with the board in focus. For a touchscreen use the displayed action.

For a visual change compare the same state and scale in both themes,
locked and rotated, with motion enabled and disabled. Check focus outlines,
shortcuts, clipped labels and pointer targets. Capture only the test window.
Verify stopped keys with `list` after closing it. A closed window alone
does not establish that the owner exited.

[Library](https://docs.rskey.dev/emulator/library.html) · [Snapshots](https://docs.rskey.dev/emulator/snapshots.html) · [Desktop input](https://docs.rskey.dev/emulator/desktop/input.html)
