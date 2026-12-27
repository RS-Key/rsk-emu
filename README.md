<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator

`rsk-emu` connects a virtual USB security key to Linux, macOS or Windows.
Register a passkey in a browser, open a PIV session or run your existing
USB tests from your own project directory. Applications use the same
FIDO HID, PC/SC and OTP HID interfaces they use with a physical key.

![RS-Key Emulator in Workbench showing the RP2350-One board and a request to press BOOT in the event log](docs/images/emulator/workspace.png)

You can press the button in the desktop window, answer a request from a
terminal or automate it with the [Python and TypeScript SDK](docs/emulator/sdk.md).
All three can control the same running key.

Follow the [first sign-in](docs/emulator/first-key.md) or go straight
to the [emulator manual](docs/emulator/overview.md),
[SDK guide](docs/emulator/sdk.md) or
[protocol tests](docs/emulator/protocol-tests.md).

**Use test accounts only.** The key's credentials can be copied with its
state. Other applications can see the key. Disconnect physical keys before
running tests that pick the first device they find.

## Get started

Run these commands from the emulator checkout. On Windows x64, use
Developer PowerShell with the MSVC C++ build tools and Windows SDK.
On Linux, install pkg-config and the development headers for libudev
and PC/SC. On macOS, install the Xcode command line tools.

```sh
cargo build --release --locked
cargo run --release --locked -- gui
```

The executable is in `target/release`. Add that directory to PATH for the
terminal examples below. A plain build runs Native. To include the two
Picoem images, see [Building from source](#building-from-source). To run a
display key in a browser, follow the [web guide](docs/emulator/web.md).

To connect to local applications, set up the USB/IP client once. Run
`rsk-emu doctor` and look for `"host":true`. If it reports `false`,
check `diagnosis` for the missing prerequisite.

| Host | What you need for a local connection |
| --- | --- |
| Linux | `usbip`, the `vhci_hcd` module and access to the virtual HID devices. Smart cards also need pcscd and libccid. |
| macOS | MacUSBIP in Applications, or `RSK_EMU_MACUSBIP` set to the absolute path of `USBIPMac`. |
| Windows 11 x64 | The usbip-win2 client and its signed driver. |

<details>
<summary>Try the emulator without a USB driver</summary>

```sh
rsk-emu start --name demo --export-only
rsk-emu status demo
rsk-emu stop demo
```

Look for `"listening":true` in the status output. The key waits for a
USB/IP client on loopback. Your browser cannot see it yet. You can still
try the controls and profiles. For a VM on a Unix host, see the
[QEMU example](https://github.com/TheMaxMur/RS-Key/blob/develop/tests/compat/guest/examples/qemu/boot.sh).

</details>

## Desktop

[Focus](docs/emulator/desktop/input.md) opens a key with its
button or touchscreen facing you. **Rotate** unlocks the model for
inspection and suspends board input. Use **Lock** to go back.
**Board view** offers a flat screen or a choice of two button boards.

[Workbench](docs/emulator/desktop/workspace.md) keeps the board
beside the event stream. **Timeline** reviews the same session or a
[saved recording](docs/emulator/recordings.md). Playback never
submits USB traffic. Use **Return to live** before answering a prompt.

Open **Settings → USB/IP diagnostics** to check the local client.
[Profiles](docs/emulator/profiles.md) autosaves named, valid
configurations with secret references. Export TOML to share a setup.
Literal credentials require an explicit file export.

## Register and sign in

1. Choose **New key → Native → Start key**. Wait for **Connected**.
2. Open **Workbench → Events**. In your test application, register a security key.
   Choose the USB security key if the browser offers several options.
3. When **User presence requested** appears, click **Press BOOT**. Sign out,
   then sign in with the same key and confirm again.
4. Select **MakeCredential** for registration or **GetAssertion** for
   sign-in. Each request opens alongside its response. Compare the site ID,
   verification options and result. **Raw · hex** and **Response · hex**
   show the bytes with sensitive fields masked or omitted.
5. Choose **Actions → Stop** when finished. Closing the window leaves
   the key running. Stopping this temporary key discards its credentials.

Search **Events** for **GetInfo** to see which algorithms the key
advertised. For a smart card, filter by **CCID** and select an APDU to
see the command and status word.

### When to use Picoem

**Native** runs the firmware's Rust applets on your CPU. Start here for
application tests. **Picoem** boots the combined firmware ELF on an
emulated RP2350. Use it to investigate startup, USB handling or a change
to the firmware. Both support a button or a touchscreen.

To try the firmware display, select **Picoem** and **Touchscreen board**
under **New key**. Finish any setup prompts on the display before waiting
for USB.

![Applications use the OS USB stack. The desktop, CLI and SDK share a private control channel to the same virtual key.](docs/images/emulator.svg)

## Work from a terminal

Run `rsk-emu start` for a temporary button key. When the application
asks for a touch, run `rsk-emu touch`. Use `rsk-emu stop` to finish.
For unattended tests, `rsk-emu start --auto` approves button requests
automatically. Your test runner still starts the application and checks
the result.

### Repeat a test with the same registration

Create a saved key in the local library. A name lets you target it even
when several keys are running.

```sh
rsk-emu create alice
rsk-emu start alice
rsk-emu status alice
```

Wait for `"ready":true`. To watch the exchange, open `rsk-emu gui alice`
in another terminal. Start registration in your application and run
`rsk-emu touch alice` when it asks for a touch. Once registration succeeds,
stop the key and save its state.

```sh
rsk-emu stop alice
rsk-emu snapshot create alice enrolled
rsk-emu start --snapshot enrolled --name trial
```

Sign in with the same test account. Run `rsk-emu touch trial` to approve,
or `rsk-emu deny trial` to test refusal on the native button key. Run
`rsk-emu stop trial` and repeat the last `start` command for a fresh attempt.
The original key and the snapshot stay unchanged. Save the application's
test data separately if you need to reset both sides.

### Automate a touch

Start a fresh `trial` from the snapshot above. Run either snippet, then
initiate sign-in. The SDK approves one button request and leaves the key
running. Finish with `rsk-emu stop trial`.

[Python](https://github.com/RS-Key/python-rs-key-sdk)

```python
from rs_key import Emulator

with Emulator.attach(name="trial") as key:
    key.presence().touch()
```

[TypeScript and Node.js](https://github.com/RS-Key/typescript-rs-key-sdk)

```js
import { Emulator } from "@rs-key/sdk"

const session = await Emulator.attach({ name: "trial" })
try {
  await session.device.presence().touch()
} finally {
  await session.close()
}
```

The SDK includes optional pytest and Playwright fixtures. For other
languages see the [Control API schema](https://github.com/RS-Key/python-rs-key-sdk/blob/main/contracts/v1.schema.json)
and a [Unix socket example](https://github.com/TheMaxMur/RS-Key/blob/develop/tests/compat/guest/examples/control/monitor.py).
To investigate a failure, start the key with `--record reports`.

### Start with a PIN

A profile sets the initial state of a new key. Save this test profile as
`pin.toml`.

```toml
version = 1

[fido]
pin = "04829071"
always_uv = true
```

Run `rsk-emu start --profile pin.toml` and enter the test PIN when
your application requests verification. Stop with `rsk-emu stop`.
To test the same profile against the firmware, repeat with
`rsk-emu start --backend picoem --profile pin.toml`. Each start creates
a fresh key. Use a snapshot to reuse an enrolled credential.

## Building from source

Use Rust 1.99.1 to match the tested toolchain. Cargo targets the host by
default. The desktop, headless runner and Native worker share a workspace.
The browser page and packaging helper each have their own lockfile.

| Command | Result |
| --- | --- |
| `cargo build --release --locked --workspace` | Desktop, CLI, Native worker and shared board model |
| `cargo emu doctor` | Check the ARM development tools |
| `cargo emu images` | Build both combined firmware images in `target/rsk-emu/images` |
| `cargo emu host` | Verify the images and package them with the boot ROM in `target/rsk-emu/rsk-emu` (or `.exe`) |
| `cargo emu` | Build the images and application together |
| `cargo emu web` | Build the browser page in `target/web` |

For the ARM build install the Rust target `thumbv8m.main-none-eabihf`,
Arm GNU Toolchain (including GCC and binutils), flip-link, rust-lld and
picotool. Keep these tools on PATH. You can instead copy the complete
`target/rsk-emu/images` directory from another host that built the same
revision and run `cargo emu host`. This checks the version and hashes before
embedding the files. For manual Cargo builds set absolute paths before compiling.

| Variable | File |
| --- | --- |
| `RSK_EMU_ELF` | Combined Secure and Non-secure ELF for the button board |
| `RSK_EMU_DISPLAY_ELF` | Combined ELF for the touchscreen board |
| `RSK_EMU_ROM` | `roms/rp2350/bootrom-combined.bin` from the picoem revision in [Cargo.toml](Cargo.toml) |

To try another revision or Cargo feature set, run `rsk-emu build --help`.
Use `rsk-emu doctor --build --backend both` to check the build tools.

### Test changes in a local firmware checkout

An existing client can build the device without recompiling the GUI.
Select your checkout in the profile editor or use the following commands.

```sh
rsk-emu doctor --build --backend native --source ../RS-Key
rsk-emu build --backend native --source ../RS-Key
rsk-emu start --build-id BUILD_ID --export-only
```

Replace `BUILD_ID` with the identifier printed by `build`. Use a trusted
checkout. Building a device executes code from that checkout. To develop
the emulator and firmware together, see [Contributing](CONTRIBUTING.md).

## Protocol and firmware tests

`rsk-emu raw` serves CTAPHID and CCID over local TCP sockets. With it
running, open a second terminal in the firmware checkout and run
`nix develop -c python tests/emu.py tests/10_fido_getinfo.py`.
See [the test wrapper](https://github.com/TheMaxMur/RS-Key/blob/develop/tests/emu.py) for suite selection and
`rsk-emu raw --help` for transport options.

### Image laboratory

Run `nix develop -c ./scripts/testing/image-suites.sh` in the firmware checkout to exercise the
combined ELF. The [image runner](https://github.com/TheMaxMur/RS-Key/blob/develop/scripts/emu/scripts/image_assurance.py) covers stack
measurements and simulated power cuts. The [display runner](https://github.com/TheMaxMur/RS-Key/blob/develop/scripts/emu/scripts/image_display.py)
drives the touchscreen.

### PICOBOOT through USB/IP

Choose **Actions → Enter BOOTSEL** or run `rsk-emu bootsel NAME` on
a Picoem key. See [Use picotool with Picoem](docs/emulator/backends.md#use-picotool-with-picoem)
for local and external USB/IP clients.

The [ROM and USB tests](https://github.com/TheMaxMur/RS-Key/blob/develop/scripts/testing/usbip-suites.sh)
use a disposable Linux guest to exercise the emulated bootloader with
`picotool` and test mass storage.
