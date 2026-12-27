<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Working on RS-Key Emulator

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [architecture](https://docs.rskey.dev/emulator/architecture.html).
Run commands at this root. Keep the desktop build usable from Developer
PowerShell with Rust MSVC. A normal host build must work from a single
checkout with the pinned dependencies.

## Working discipline

- **Define the observable result.** Trace the public entry point to its owner
  and callers. State assumptions that affect the outcome. Resolve ambiguity
  about compatibility, data loss or permissions before changing behavior.
- **Keep the diff surgical.** Check the working tree first. Preserve unrelated
  edits. Separate refactoring from behavior changes. For a shared contract,
  check every reader and writer, including older persisted data.
- **Prove the fix.** Start with the smallest failing case through the affected
  interface. Read the assertion and confirm it fails for the reported reason.
  Keep a regression test that fails if the fix is removed. For a new guard,
  pass a deliberately bad input through the command or CI step that calls it.
- **Report evidence.** Match the relevant CI checks. Give the commands, results
  and untested cases. Distinguish a build from a runtime test. Keep changes
  local unless the maintainer explicitly requests a commit, push or release.

## Code style

- **KISS and YAGNI.** Use the smallest change that covers the whole contract,
  including errors, cancellation and cleanup. Use existing idioms. Add a
  configuration option or abstraction only when a current caller needs it.
- **DRY.** Give each shared rule, limit and status mapping one owner. Use
  domain names and units for constants. Derive expected test values
  from the contract so the same bug cannot change both sides of a test.
- **Model state explicitly.** Use typed values for decisions. Translate them
  into labels and colors at the UI boundary. Test invalid transitions and
  late replies when an operation can be cancelled or retried.
- **Make effects visible.** Keep parsing, validation and formatting free of
  writes and network calls. Name operations that change state. Preserve the
  cause of an error and test any intentional fallback.
- **Keep modules focused.** Put a new command, codec or screen beside its
  peers. Explain a constraint or design decision in at most three lines
  per comment. Move longer explanations into the relevant guide.
- **Justify dependencies.** Check the license, build hooks and lockfile impact.
  Preserve attribution and follow nearby SPDX headers for new source files.

## Contracts to protect

- Keep OS, windowing and network access outside `chip/`. Run its tests
  and boot a display UF2 with `web/test/boot.mjs` after chip changes.
- Preserve the Control API v1 wire format, CLI exit codes and portable
  profiles. Add a compatibility test for a new field or tool.
- Test each change through the public entry point. Keep Rust tests in
  sibling files and use the neighboring SPDX header.
- Treat USB packets, profiles, snapshots, archives and API messages as
  untrusted. Bound reads and lengths, return typed errors and clear secrets
  on failure. Never log PINs, raw secrets, credentials or private paths.
- Change a firmware revision consistently in the workspace, web manifest
  and patches. Compare `cargo metadata` in pinned and local modes. Keep
  the worker, build inputs, tests and packaging metadata consistent.
- Use isolated temporary state and loopback for tests. Never touch physical
  devices, change host security settings, sign, publish or push without
  the maintainer's explicit request. Report what you actually tested.

## Where a change belongs

| Change | Start here | Check the result |
|---|---|---|
| Device lifecycle and ownership | [Engine](src/app/engine.rs) and [control](src/app/control/) | Start, cancel, stop, reconnect and reject stale session IDs |
| Profiles, snapshots and storage | [Profiles](src/app/profile/) and [library](src/app/library/) | Open a saved fixture, edit a copy and reopen it in a fresh process |
| Focus, Workbench and Timeline | [Desktop UI](src/app/ui/) | Test button and display boards, keyboard focus and the selected event |
| Emulated chip or USB | [Chip](chip/src/), [image adapter](src/image/) and [owner tests](tests/owner.rs) | Exercise the affected transport on loopback and confirm cleanup |
| Build inputs and delivery | [Builder](bundle/), [packaging](packaging/) and [CI](.github/workflows/check.yml) | Compare pinned and local sources, then run the installed binary outside the checkout |

## Run the affected checks

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo test --manifest-path bundle/Cargo.toml --locked
cargo test --manifest-path web/Cargo.toml --locked
node --test web/test/*.test.mjs
```

Use `cargo build --release --locked` for the default build. For a build with
both engines, use `cargo emu host` with the matching images and input manifest.
Run `cargo emu local` before testing an adjacent firmware checkout. Check
the resolved graph and the device's response after switching back. Keep the
local lock under `target/local/`. See [the build guide](CONTRIBUTING.md) for
the separate web override and the local firmware test.

Keep all product guides and screenshots in the RS-Key repository under
`docs/emulator/` and `docs/images/emulator/`. Link to docs.rskey.dev here.
For public changes update the [manual](https://docs.rskey.dev/emulator/overview.html) and
[changelog](CHANGELOG.md). Check both SDKs when changing message fields.
Record the OS, engine, board, firmware source and commands used.
