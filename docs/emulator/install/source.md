<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Build from source

<a id="build-the-application"></a>Build `rsk-emu` once for your computer.
The same executable opens the desktop with no arguments and runs CLI
commands from a terminal. A plain Cargo build runs **Native** with
either a button or a touchscreen.

Already have the emulator and want to try a different firmware revision
or Cargo feature? [Build the device from a profile](../builds.md).
`rsk-emu build` puts the variant in the device cache and leaves the
installed application in place.

## Choose what to include

| What you want to run | What to prepare before the host build |
| --- | --- |
| Native only | [Host tools](#prepare-the-checkout), then [Cargo](#build-with-cargo) |
| Native and Picoem with a button | [Boot ROM](#get-the-matching-boot-rom) and [button ELF](#build-the-board-images) |
| Native and Picoem with both boards | [Boot ROM and both firmware images](#include-picoem) |

[![RS-Key sources and optional Picoem inputs flow through the host Cargo build into one emulator executable](../../images/emulator/compile.svg)](../../images/emulator/compile.svg)

Native runs the Rust applets on your computer. Picoem boots the firmware
on a simulated RP2350. Both use the same desktop and CLI.
[Compare the two backends](../backends.md) or
[build the full package with Nix](#build-with-nix) on Linux or macOS.

## Prepare the checkout

Install Git and [current stable Rust](https://rust-lang.org/tools/install/).
Choose the tools for the machine that will run the emulator.

| Host | Build tools |
| --- | --- |
| [Linux](linux.md#build-from-source) | C compiler and linker, pkg-config, udev and PC/SC development headers |
| [macOS](macos.md#build-from-source) | Xcode Command Line Tools. Run `xcode-select --install` if needed |
| [Windows x64](windows.md#build-from-source) | Visual Studio **Desktop development with C++**, x64 MSVC tools and Windows SDK. Use Developer PowerShell |

On Debian and Ubuntu, install the host dependencies with this command.

```sh
sudo apt install git build-essential pkg-config libudev-dev libpcsclite-dev
```

If you already have the repository, open its root directory. Otherwise
clone it and select the revision that contains this guide.

```sh
git clone https://github.com/RS-Key/rsk-emu.git
cd rsk-emu
```

The emulator fetches a pinned firmware revision and packages the device
sources for later builds. Cargo fetches dependencies on the
first build. You can compile and [test the executable](#test-away-from-the-checkout)
before installing a USB/IP client.

## Build with Cargo

For Picoem, [set the image paths](#include-picoem) first and return here
in the same terminal. For Native alone, start in a fresh terminal without
those variables.

Cargo builds for the host by default. An explicit target also works.
The commands below name it to make the output directory predictable.

### Linux and macOS

```sh
host=$(rustc --print host-tuple)
cargo build --release --locked --target "$host"
export PATH="$PWD/target/$host/release:$PATH"
command -v rsk-emu
rsk-emu --version
```

### Windows x64

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
$env:Path = "$PWD\target\x86_64-pc-windows-msvc\release;$env:Path"
Get-Command rsk-emu
rsk-emu --version
```

Check that the reported path points into the release directory you just
built. If you set `CARGO_TARGET_DIR`, use it in place of `target`.
The PATH change lasts for this terminal session. Continue to
[test the executable](#test-away-from-the-checkout).

## Include Picoem

The builder uses a single pinned firmware revision to build both board images.
It checks the boot ROM from the pinned Picoem checkout, and records the
application revision, firmware revision and hashes in `target/rsk-emu/build.json`.

### Get the matching boot ROM

`cargo emu host` reads the ROM from the locked Picoem source. No separate
download is needed. The license and ROM checksum travel with the build.

### Build the board images

Install the Rust `thumbv8m.main-none-eabihf` target, Arm GNU Toolchain
with GCC, objcopy and nm, flip-link, rust-lld and picotool. Keep them on PATH.
Use Rust 1.99.1 to match the board layout checks.

```sh
cargo emu doctor
cargo emu images
```

The button board and display board both use combined TrustZone images.
If you are building only the desktop, copy the complete `target/rsk-emu/images`
directory from a machine that ran these commands with the same firmware pin.
It must contain `button.elf`, `display.elf` and `inputs.json`.

### Embed the files

```sh
cargo emu host
```

Run `target/rsk-emu/rsk-emu` (or `.exe` on Windows). Run `doctor --export-only`
to check the embedded resources. To build everything in one go, run `cargo emu`.
For a custom image see the [manual variables](../../../README.md#building-from-source).
To test a checkout with uncommitted changes see [local development](../../../CONTRIBUTING.md#work-with-a-second-checkout).

## Build with Nix

From a compatible **firmware checkout**, `nix build .#rsk-emu` combines
its current firmware with the emulator pinned by that checkout. The resulting
executable references the Nix store. Keep the result on the build machine.

## Package the executable

**Linux.** For a portable archive, set all three image variables in a
shell with the distribution's Rust toolchain, binutils and the host
dependencies above. Build outside the Nix shell on the oldest glibc
version you intend to support.

```sh
bash scripts/package_linux.sh
```

The script builds for Linux x86-64 or ARM64, checks the executable with
`readelf` and `ldd`, and rejects missing libraries and Nix store paths.
It prints the SHA-256 of the archive. By default the archive lands in
`target/linux-package/` as `rsk-emu-<host>.tar.gz`. If you set
`CARGO_TARGET_DIR`, look there instead. The archive contains `rsk-emu`
and `LICENSE`. The target system still needs the
[Linux runtime libraries](linux.md#set-up-usbip).

**macOS.** Use the Cargo release executable for a Mac with the same
architecture. [Install it on PATH](macos.md#build-from-source). Cargo
produces a command-line executable that also opens the desktop.

**Windows x64.** Copy the release `rsk-emu.exe` to a new folder. With
Python 3 you can stage that folder from the checkout using the helper.

```powershell
$release = "target\x86_64-pc-windows-msvc\release"
python scripts\package_windows.py $release .\rsk-emu-windows
```

The destination must be new. The helper copies the executable as built.
It does not add firmware or install the USB driver.

## Test away from the checkout

Use a fresh terminal for the test if you already have active keys.
Put the executable you want to check first on PATH. For an archive,
extract it and select the extracted directory. Change to a temporary
directory and give the test its own key library.

**Linux and macOS**

```sh
cd "$(mktemp -d)"
export RSK_EMU_HOME="$PWD/keys"
command -v rsk-emu
```

**Windows PowerShell**

```powershell
$probe = Join-Path $env:TEMP (New-Guid)
New-Item -ItemType Directory -Path $probe | Out-Null
Set-Location $probe
$env:RSK_EMU_HOME = "$PWD\keys"
Get-Command rsk-emu
```

The remaining commands work in either shell. Check the build first.

```sh
rsk-emu --version
rsk-emu doctor
```

In the JSON, expect `native` to be true. `picoem` and `display_image`
report which ELFs are embedded. `bootrom` can also be true when the
original Picoem dependency checkout is still on disk. To test portability,
repeat on a machine without the build tree or its Cargo cache.

**Native.** Start a temporary key without importing it into the OS.

```sh
rsk-emu doctor --backend native --export-only
rsk-emu start --backend native --export-only --name probe
rsk-emu status probe
rsk-emu stop probe
```

**Picoem button.** Repeat with the embedded button firmware.

```sh
rsk-emu doctor --backend picoem --export-only
rsk-emu start --backend picoem --export-only --name probe
rsk-emu status probe
rsk-emu stop probe
```

For either button key, look for `"listening":true` in the status.
With no USB consumer, `"usb":false` and `"ready":false` are expected.

**Picoem touchscreen.** Check the panel before stopping the key.

```sh
rsk-emu start --backend picoem --board display --export-only --name probe
rsk-emu panel probe
```

The firmware can still be starting when the command returns. Repeat
`rsk-emu panel probe` until `input_ready` is true. The fresh key waits
for [onboarding](../desktop/input.md#touchscreen).

```sh
rsk-emu stop probe
rsk-emu list
```

The test library should now report `[]`. Close the test terminal to
restore your usual library. To connect a key to applications, follow
the host instructions for [Linux](linux.md), [macOS](macos.md) or
[Windows](windows.md).

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Cargo targets `thumbv8m` or requests TrustZone link inputs | Run the [host build](#build-with-cargo) with both `--manifest-path` and `--target`. |
| `read firmware resource` during compilation | Check that each exported path is absolute and points to a readable file. Unset unused variables. An empty string still counts as a path. |
| `no bundled firmware` | Check which executable runs, then check the ELF for the selected board. The touchscreen needs its own image. |
| A board starts with `--export-only` but local attachment fails | Check `host` in `doctor` and the USB/IP client and permissions for your OS. |
| The Linux packaging script prints a Nix store path | Build again with a system toolchain in a new `CARGO_TARGET_DIR` outside the Nix shell. |
