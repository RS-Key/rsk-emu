<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Developing the emulator

See [build prerequisites](README.md#building-from-source). Run Cargo at the
root of this checkout. Only a build of the board firmware targets ARM.
The standalone browser workspace targets WebAssembly. A normal desktop
build needs neither target.

## Firmware revisions

The Git revision in `Cargo.toml` selects the firmware bundled with this
application. Update the desktop and web manifests and lockfiles together
when you need a new firmware feature or want to ship an updated image.
Verify both graphs with `python3 scripts/check_sources.py` and
`python3 scripts/check_sources.py --web`. Firmware CI independently selects
a compatible emulator and builds the firmware under review. An application
release does not require updating that selection.

## Work with a second checkout

To test the app against edits to the firmware, place `RS-Key` beside
`rsk-emu`. Use Cargo 1.97 or later for the separate lockfile, preferably
Rust 1.99.1. From the emulator directory run the following in a shell or
PowerShell.

```sh
cargo emu local
cargo build --config .cargo/local-rs-key.toml --release --workspace --locked
cargo test --config .cargo/local-rs-key.toml --workspace --locked
```

The first command seeds `target/local/Cargo.lock` with the pinned versions,
redirects the firmware crates and their four patched dependencies, then
rechecks the result with `--locked`. Repeat it when dependencies change.
Cargo still needs the registry and any Git dependencies it has yet to
cache. Keep a copy of the original lockfile when preparing offline builds.

For a different directory layout, copy `.cargo/local-rs-key.toml` to
`.cargo/private.toml`, adjust each checkout path and point `RSK_EMU_CONFIG`
in that file at `.cargo/private.toml`. Copy `Cargo.lock` to
`target/local/Cargo.lock` before the first run. Then run
`cargo metadata --config .cargo/private.toml --format-version 1` once
and use that config for builds. Paths in the config resolve from the
project root. From elsewhere, pass absolute paths for both `--config`
and `--manifest-path`. Set `rust-analyzer.cargo.extraArgs` in your local
editor settings to `["--config", ".cargo/local-rs-key.toml"]` when needed.

To build the browser page with the same checkout, run `cargo emu local web`
and set `RSK_EMU_CONFIG` to the absolute path of `.cargo/local-web.toml`
for the `cargo emu web` process. The web lock lives at
`target/local/web/Cargo.lock`. The two workspaces have different dependency
graphs. Clear the variable after the build.

To switch back, run `cargo build --release --locked` without any overrides.
For firmware-only changes, the [installed client](README.md#test-changes-in-a-local-firmware-checkout)
can compile an isolated worker or a combined image from a directory with
uncommitted edits. Use only a checkout you trust. Source builds execute
Cargo build scripts and the board builder.

## Build the browser desktop

Use Rust with the WebAssembly target, Binaryen (`wasm-opt`) and the
wasm-bindgen CLI version from `web/Cargo.toml`.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.129
cargo emu web-desktop
node web/test/desktop.mjs target/web-desktop
node web/test/boot.mjs target/web-desktop target/web-desktop/display.uf2
python3 -m http.server --bind 127.0.0.1 8000 --directory target/web-desktop
```

Open [localhost:8000](http://localhost:8000/). The desktop builder downloads
the fallback RS-Key v0.5.0 display UF2 with `curl` and verifies its SHA-256 digest.
For a local firmware build or offline packaging, set `RSK_EMU_DISPLAY_UF2`
to a trusted display UF2. CI uses the image built from its pinned sources.
The same local override described above applies to
`web-desktop`. The smaller `cargo emu web` build still goes to `target/web`.

Run `node web/test/button.mjs target/web-desktop target/button.uf2` with
a button firmware image to test the emulated BOOT input. The desktop
worker fetches stable releases through the same flasher API as the
Playground. Hosts with a content security policy must allow worker
connections to `https://rskey.fob.wtf` and `https://rskey-assets.cofob.dev`.

With Playwright, its browsers and network access, run the following tests
against the server in another terminal. They check focus during a tap,
Unicode input, cancellation, registration, sign-in and the automatic UF2
downloads for both board types. Verify the system keyboard on a phone.

```sh
node web/test/mobile.mjs http://localhost:8000/
node web/test/mobile.mjs http://localhost:8000/ webkit
```

The `desktop` feature compiles `src/app/ui.rs` with eframe's WebRunner.
Focus, Workbench, Timeline, board rendering and preferences share the
native Rust sources. The browser adapters handle key creation, UF2 file
selection and the saved device library. The main thread runs egui. A module
worker instantiates the same WASM module and owns Native or Picoem,
IndexedDB and WebAuthn traffic. The Native button key uses the firmware
CTAP dispatcher and the desktop flash implementation. Its user presence
check suspends the final request until the user presses BOOT.

## Check a change

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo test --manifest-path bundle/Cargo.toml --locked
cargo test --manifest-path web/Cargo.toml --locked
node --test web/test/*.test.mjs
```

Test both source modes when changing the build. After changing the chip,
also [build the page](https://docs.rskey.dev/emulator/web.html) and run
`node web/test/boot.mjs target/web path/to/display.uf2` with Node 24.
Use a fresh `RSK_EMU_HOME` and disposable credentials. USB/IP export on
loopback lets the tests exercise the device without attaching a USB driver.

## Check local firmware changes

On Linux or macOS, build both images and the host with `cargo emu images`
and `cargo emu host`. Keep the firmware toolchain on PATH. Then run

```sh
python3 scripts/check_local.py "$(python3 packaging/firmware.py)"
```

The check clones the pinned firmware into a temporary directory. It changes
the USB product string and bcdDevice separately, then reads the actual USB
descriptors through a loopback export. It compares a local desktop build,
a cached Native worker and a freshly linked Picoem image. It also checks
the original build ID and the return to pinned dependencies.

## Submit a change

Start a fix with a failing test that exercises the public behaviour.
Keep private keys, traces, device state and personal paths out of fixtures.
Add the AGPL-3.0-only header to new sources. Include user-facing changes in
the [manual](https://docs.rskey.dev/emulator/overview.html). Document any changes to the Control
API for both SDKs. Give the commands you ran, target OS and any tests that
still need hardware or a particular driver.

## Update the manual

All product documentation lives in [RS-Key](https://github.com/RS-Key/RS-Key).
Edit `docs/emulator/`, `docs/images/emulator/` and `docs/SUMMARY.md` there.
Run `nix develop -c ./scripts/docs.sh check` from the firmware checkout.
Use `serve` to preview the interactive examples. Link to the published
pages and images on [docs.rskey.dev](https://docs.rskey.dev/) from this repository.

## Pre-commit checks

Install [Betterleaks 2.0.3](https://github.com/betterleaks/betterleaks/releases/tag/v2.0.3)
on your PATH and enable the [hook](.githooks/pre-commit) once per clone.

```sh
git config --local core.hooksPath .githooks
git hook run pre-commit
```

The hook scans the staged snapshot for secrets, redacts findings and
checks the diff for whitespace errors. Unstaged edits stay out of the checks.

The hook runs rustfmt, Clippy and the desktop and chip unit tests.
Changes under `bundle/` or `web/` also run that workspace's checks.
The web tests need Node.js. Cargo runs offline, so fetch each workspace's
locked dependencies before the first run.

```sh
cargo fetch --locked
cargo fetch --locked --manifest-path bundle/Cargo.toml
cargo fetch --locked --manifest-path web/Cargo.toml
```
