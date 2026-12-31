<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Setup and sources

Match the user's platform, revision and architecture. Use a single absolute
executable path throughout a comparison. Check local overrides with
`command -v rsk-emu` on Unix or `Get-Command rsk-emu -All` on Windows.
Check `rsk-emu --version` and the selected command's help. Read the
[installation guides](https://docs.rskey.dev/emulator/overview.html) for
current package names. Verify the [release package](https://docs.rskey.dev/emulator/install/source.html#verify-a-release-package)
before using it. Ask before changing installed applications or drivers.

## Pick an installation

| Platform | Executable | For a managed USB connection |
| --- | --- | --- |
| [macOS](https://docs.rskey.dev/emulator/install/macos.html) | Copy the app from the DMG to Applications. Use the binary in the installed bundle. | MacUSBIP |
| [Windows](https://docs.rskey.dev/emulator/install/windows.html) | Use the x64 MSI or expand the ZIP into a private directory. Keep both executables together. Run `rsk-emu.exe` for CLI and `RS-Key Emulator.exe` for the desktop launcher. | usbip-win2 |
| [Linux](https://docs.rskey.dev/emulator/install/linux.html) | Match `uname -m` to the archive on a glibc system, or use the distribution package. Check execute permission and shared libraries. | USB/IP client, matching kernel tools and VHCI |

Scope PATH edits to the test shell. On macOS, with the default installation,

```sh
export PATH="/Applications/RS-Key Emulator.app/Contents/MacOS:$PATH"
codesign --verify --strict --verbose=2 "/Applications/RS-Key Emulator.app"
```

Record a launch refusal separately from signature integrity. An ad hoc
signature provides no Developer ID notarization. Compare a Finder launch
with the CLI under the same account. If custom builds alone fail, run
`rsk-emu doctor --build --backend native --json` and compare the reported
compiler with `rustc -V` and `cargo -V` in the shell.

On Windows, from the extracted directory,

```powershell
$env:Path = "$($PWD.Path);$env:Path"
Get-Command rsk-emu.exe
rsk-emu.exe --version
```

On Linux, after extracting a verified archive into a fresh private directory,

```sh
export PATH="$PWD:$PATH"
command -v rsk-emu
rsk-emu --version
```

## Build the executable

From a trusted rsk-emu checkout use Git and the Rust toolchain required
by the checkout. Linux needs a C toolchain, pkg-config, udev and PC/SC
development headers. macOS needs Xcode Command Line Tools. On Windows
use Developer PowerShell with x64 MSVC, the C++ workload and Windows SDK.

```sh
cargo build --release --locked
```

Use the executable under `target/release` (or the configured target
directory). This gives a Native test path. Check available artifacts with
`rsk-emu doctor --backend native --export-only --json`. A probe of both
engines can fail when only one engine is available.

For an executable with both board images, check the cross toolchain in
the [source guide](https://docs.rskey.dev/emulator/install/source.html).
From the same revision run

```sh
cargo emu doctor
cargo emu images
cargo emu host
```

Use the executable under `target/rsk-emu`. Keep the image input manifest
with the images. When splitting image and host builds, transfer the entire
`target/rsk-emu/images` directory between matching checkouts. Check each
backend with its own `doctor --backend ENGINE --board BOARD --export-only`.
Investigate a hash or revision mismatch before starting a key.

## Select the firmware

1. **Stock.** Omit revision, feature and image options. Capture the selected
   `build` fields from `status --json`. Distinguish the application version
   from the firmware revision.
2. **Local source.** Keep the installed executable. Substitute the trusted
   checkout path and resulting ID in this sequence. A working directory can
   include uncommitted changes. Record the tree state as well as HEAD.

   ```sh
   rsk-emu doctor --build --backend native --source ../RS-Key
   rsk-emu build --backend native --source ../RS-Key
   rsk-emu cache info BUILD_ID
   rsk-emu start --name local --build-id BUILD_ID --export-only
   rsk-emu status local --json
   rsk-emu stop local
   ```

   Use `build --revision REVISION` for a permitted fetch. Use `--offline`
   for a local-only build. Check the requested and resolved revisions,
   features and source hash. Never substitute the bundled build on failure.
3. **Combined ELF.** Start a new temporary Picoem key, matching the board.
   Use an ELF containing both TrustZone halves. A UF2 targets a different
   loading path. Supply the correct profile for a custom USB identity.
   Omit revision and feature overrides for a supplied image.

   ```sh
   rsk-emu start --name image --backend picoem --board default --image combined.elf --export-only
   rsk-emu status image --json
   rsk-emu stop image
   ```

   Keep the file digest. On an unexpected USB ID compare the image's VID
   and PID with the [profile](https://docs.rskey.dev/emulator/reference/profile.html#check-the-usb-id-of-a-supplied-elf).
   Recheck the board and ROM before changing anything.
4. **Develop both repositories.** For adjacent checkouts, from rsk-emu run

   ```sh
   cargo emu local
   cargo build --config .cargo/local-rs-key.toml --release --workspace --locked
   cargo test --config .cargo/local-rs-key.toml --workspace --locked
   ```

   Check that the local lock stays under `target/local`. Compare Cargo
   metadata and the live device response in local and pinned mode. For web
   use `cargo emu local web` and its separate config as described in
   [CONTRIBUTING.md](https://github.com/RS-Key/rsk-emu/blob/main/CONTRIBUTING.md).
   Clear process overrides and repeat the original locked build afterward.
