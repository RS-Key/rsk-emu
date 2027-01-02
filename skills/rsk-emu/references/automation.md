<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Automation and evidence

Use the [CLI](https://docs.rskey.dev/emulator/reference/cli.html) for a
single action, the [SDKs](https://docs.rskey.dev/emulator/sdk.html) for
discovery and lease renewal, and [Control API v1](https://docs.rskey.dev/emulator/api.html)
to inspect framing or implement another client. Control messages observe
and operate the emulator. Send the actual FIDO or card operation through
its own client.

## Correlate one action

From an isolated running key named `probe` collect just the fields needed
by the test. Treat raw output as private.

```sh
rsk-emu status probe --json
rsk-emu capabilities probe --json
rsk-emu step probe --json
rsk-emu events probe --after 0 --timeout 1 --json
```

1. Check `session`, `attachment`, `actions` and the last event sequence.
   If a name was reused the session may differ. Reacquire the current
   interfaces after a new attachment.
2. Match the marker's step number to the event sequence in this session.
   Fetch additional pages using the last observed sequence as `--after`.
   Keep an overall deadline. An empty page means no event arrived in
   that interval.
3. For input inspect `prompt` immediately before answering. Restrict
   semantic answers to the session and request you checked. For example,
   replace SESSION and TOKEN in
   `rsk-emu touch probe --session SESSION --request TOKEN` only after
   checking the disposable test prompt. Never log the substituted line.
4. If exclusive input is needed, use `rsk-emu claim probe`. Keep the lease
   private. Include `--lease TOKEN` on writes, renew before the 15-second
   lease expires and release it with `rsk-emu yield probe --lease TOKEN`
   in cleanup. A busy owner can still be observed. Avoid taking over.
5. Check the client response and the next event. Delivery alone establishes
   that the emulator received input. For a timeout capture where progress
   stopped before retrying.

## Check a direct client

Use the endpoint in `status.control` from the trusted owner. On Unix
connect to the private Unix socket. On Windows read the discovery file
and validate the local named pipe as described in the API guide. The
USB/IP listener on `export_port` speaks another protocol.

Send one UTF-8 JSON object and LF per connection. Read until LF, enforcing
a deadline and 65,536 bytes including LF in each direction. Close the
connection on every path. On an idle manual button key, start with

```json
{"v":1,"id":1,"action":"prompt"}
```

Expect version 1, the same integer ID and exactly one of `result` or
`error`. A null prompt result is valid. Allocate a fresh ID for every
call. Reusing an ID can execute an action again. Before writing, fetch
status, check session and available actions, and send the current
session and attachment. The manual's cross-platform `control_v1.py`
example checks this with `python control_v1.py probe --mark`.

## Keep a useful failure record

- Give every experiment a private directory. Use `rsk-emu inspect probe`
  for a snapshot of recent activity. For startup failures keep status,
  the exit code and sanitized stderr. On Windows, if a process wrapper
  waits for output after background startup, redirect stdout and stderr
  to private files and check the owner from a second shell using the
  same library. Always stop the temporary owner in cleanup.
- If a trace is needed, use `rsk-emu record reports --name probe` in the
  private directory. Trigger one operation, then run
  `rsk-emu stop-recording probe`. Use `show-report` and `show-trace` with
  the paths supplied by the recording. Compare the first differing event
  even if `compare` exited successfully.
- Share only a summary of versions, feature names, timing, event kinds,
  status words and verified outcomes. Omit local paths, account names,
  IDs, control handles, request tokens, credential bytes and raw traffic.
  Keep fixture stores, snapshots, recordings and logs out of commits.
- Close clients, release leases and detach any external import you created
  before stopping the owner. Check the inventory in the same library.
  Preserve evidence of a cleanup failure.

## Choose a regression test

Start with a failure that exercises the reported operation. Read the
checkout's AGENTS.md and CONTRIBUTING.md before editing. Check the
failure reason, apply the change and run the same case again.

| Change | Evidence to collect |
| --- | --- |
| CLI parsing, library or owner behavior | A command-level test, fresh and saved state, negative input and cleanup. Inspect `tests/cli.rs` and `tests/owner.rs`. |
| Control protocol or prompts | A public action through the owner, stale request and lease cases, compatibility fixtures and both SDKs. |
| USB/IP or bootloader | Repeat with an actual importer and client. Compare both boards and record OS, driver and reconnect behavior. |
| Display or desktop | Verify the actual hit target, keyboard path, both themes, locked view and error state. Separate owner state from visible UI. |
| Packaging or sources | Test the installed executable outside the checkout, a clean profile and an upgrade from a synthetic previous library. Verify artifact identity. |
| Chip model or web | Exercise board boot plus the affected firmware operation in the desktop and browser builds. |

Run affected checks from the emulator checkout. Check each exit status.
The bundle and browser have independent workspaces.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo test --manifest-path bundle/Cargo.toml --locked
cargo test --manifest-path web/Cargo.toml --locked
node --test web/test/*.test.mjs
```

A passing host test covers only its path. Report missing drivers, unavailable
packages, skipped platforms and manual checks separately. Keep product
guides in the [RS-Key manual](https://docs.rskey.dev/emulator/overview.html).
