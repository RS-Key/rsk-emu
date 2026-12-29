<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator

**RS-Key Emulator** gives your browser, SSH client or test suite a virtual
USB security key on Linux, macOS or Windows. Register a passkey, refuse a
sign-in, then try again with the same key. You can press the button in the
desktop app or let a test answer the request.

**[Try the demo](https://demo.rskey.dev/)** · [Build](#building-from-source) · [Set up USB](#get-started) · [Run existing tests](https://docs.rskey.dev/emulator/existing-tests.html) · [SDKs](https://docs.rskey.dev/emulator/sdk.html) · [Manual](https://docs.rskey.dev/emulator/overview.html)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/emulator/focus-button-dark.webp">
  <img src="docs/images/emulator/focus-button-light.webp" width="100%" alt="Focus highlights BOOT on the RP2350-One while a MakeCredential request waits for approval.">
</picture>

> **Use test accounts only.** Anyone who copies the virtual key's state
> can use its credentials. Disconnect physical keys before running tests
> that pick the first device they find.

## Run the desktop UI in a browser

Download the **rsk-emu-web-desktop** artifact from a successful Linux
[check run](https://github.com/RS-Key/rsk-emu/actions/workflows/check.yml).
Extract the archive, run `python3 -m http.server --bind 127.0.0.1 8000`
in that directory and open [localhost:8000](http://localhost:8000/).
The page needs HTTPS or localhost, WebGL and Web Locks. Serve WASM files
as `application/wasm`. The UI and virtual key run in the browser.

1. Choose **RP2350-One**, **Token2 Pico** or **Touch LCD**. Picoem fetches
   the latest compatible stable UF2 from the [web flasher](https://flash.rskey.dev/)
   when you create the key. For a local display image, select **Change**.
   On button boards you can also select **Native** to run the built-in applet.
2. Select **New virtual key**, give it a name and select **Start key**.
   Enable **Keep in library** before starting to retain the key across reloads.
3. Use **Focus** to interact with the board, **Workbench** to inspect
   requests and **Timeline** to review events from this session.
4. Open **Demo** and choose **Register passkey**. Press **BOOT** on a
   button board. On Touch LCD, finish initial setup and tap **Save**.
   Choose **Sign in with a passkey** and confirm again. The demo checks
   the signature against the public key from registration.

**Focus** shows the running firmware. The worker verifies the size and
SHA-256 against the release catalogue. If a release has no Token2 image,
the virtual Token2 uses the standard button image. If the service is
unreachable, the emulator reports the fallback to Native for buttons
or the bundled UF2 for Touch LCD. Saved keys reopen with their original
firmware. Create a new key to try a more recent release.

On a phone, tap **New key** and then **Key name** to open the on-screen
keyboard. Scroll down in **Focus** for key controls. Pan across the wider
**Workbench** and **Timeline** views to reach their other panels.

**Use disposable test accounts.** The browser stores saved keys unencrypted
in IndexedDB. Clearing site data removes them. Temporary keys disappear
when stopped or when the page closes. One tab manages one active key.
The WebAuthn demo handles requests on this page only. Its test accounts
and public keys stay in local storage for this origin.

Use the installed application for USB/IP, PC/SC, the Control API,
profiles, snapshots, recordings and host-side tests.

For a source build, see [browser builds](CONTRIBUTING.md#build-the-browser-desktop).

## Get started

Open the [WebAuthn Playground](https://demo.rskey.dev/) and select the
virtual touchscreen. Choose **Create passkey**, then **Authenticate**.
You can also [load your own display firmware](https://docs.rskey.dev/emulator/web.html) from
a UF2 file. In both cases only the test page can use the virtual key.

For **your own application**, [build the desktop app](#building-from-source)
and set up USB/IP on the same machine. The USB/IP client connects over
loopback. Your application uses its usual USB interfaces and needs no SDK.

| Setup guide | USB/IP client | On the host |
| --- | --- | --- |
| [Linux](https://docs.rskey.dev/emulator/install/linux.html#set-up-usbip) | `usbip` for [Debian](https://packages.debian.org/stable/usbip), [Ubuntu 24.04](https://packages.ubuntu.com/noble-updates/linux-tools-common), [Fedora](https://packages.fedoraproject.org/pkgs/usbip/usbip/) or [Arch Linux](https://archlinux.org/packages/extra/x86_64/usbip/) | Install the tools for your kernel, load `vhci_hcd` and grant access to HID devices. |
| [macOS](https://docs.rskey.dev/emulator/install/macos.html#install-macusbip) | [MacUSBIP](https://github.com/tarekwasfy01/MacUSBIP/releases/latest) | Install the signed `.pkg` and leave **Sharing** off. |
| [Windows 11 x64](https://docs.rskey.dev/emulator/install/windows.html#install-usbip-win2) | [usbip-win2](https://github.com/vadimgrn/usbip-win2/releases) | Run the x64 installer and install its signed driver. |

For [smart cards on Linux](https://docs.rskey.dev/emulator/install/linux.html#use-smart-cards),
install the [PC/SC service](https://pcsclite.apdu.fr/) and a
[CCID driver](https://ccid.apdu.fr/).

Open **Settings → USB/IP → Open** or run `rsk-emu doctor` to check the
setup. If your application runs in a VM, [connect the key to the guest](https://docs.rskey.dev/emulator/external-usb.html).

<details>
<summary>Try the CLI without a USB/IP driver</summary>

```sh
rsk-emu start --name demo --export-only
rsk-emu status demo
rsk-emu step demo
rsk-emu stop demo
```

Look for `"listening":true` and a positive sequence number from `step`. The control
channel works even while the key waits for a USB client. Until a client
connects, your browser cannot see the key.

</details>

## Register and sign in

1. Run `rsk-emu gui`. Click **New key**, then select **RP2350-One** and
   **Native**. Leave **Confirm presence automatically** and **Export only**
   off. Click **Start key** and wait for **Ready for requests** in **Focus**.
2. On the [local sample site](https://docs.rskey.dev/emulator/first-key.html) or in your app,
   register a passkey. Choose the USB security key in the browser.
   Click **Press BOOT** in Focus to finish registration.
3. Sign in with the same key. Choose **Deny** and check that the account
   stays signed out. Try again, press **BOOT** and check who signed in.

If you chose a [touchscreen board](https://docs.rskey.dev/emulator/desktop/input.html), check
the site and account on its screen. Press and hold the blue button to approve.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/emulator/focus-screen-dark.webp">
  <img src="docs/images/emulator/focus-screen-light.webp" width="100%" alt="The virtual touchscreen shows a sign-in request for localhost with Deny and Hold to approve.">
</picture>

## Inspect a request

Open [Workbench](https://docs.rskey.dev/emulator/desktop/workspace.html) to watch the board
and the event log together. Find the `GetAssertion` request just before
you chose **Deny**. Compare its reply with the one from the successful retry.

| Interface | What to look for |
| --- | --- |
| FIDO HID | Find `MakeCredential` for registration or `GetAssertion` for sign-in. Open **CTAPHID log** to inspect CBOR and HID frames. |
| CCID via PC/SC | Follow a PIV, OpenPGP or OATH command from the APDU to its status word. |
| OTP HID | Check the feature reports exchanged during OTP configuration. |

[Timeline](https://docs.rskey.dev/emulator/desktop/events.html) lines up USB traffic with
button presses and screen events. Open a [recording](https://docs.rskey.dev/emulator/recordings.html)
to review the exchange without sending it again. The [packet guide](https://docs.rskey.dev/emulator/desktop/exchanges.html)
explains which bytes the inspector masks.

Closing the window leaves the key running. Choose **… → Stop** when
you're done. Stopping a temporary key discards its credentials.
To [keep a key](https://docs.rskey.dev/emulator/library.html), turn on **Keep in library**
when you create it.

## Work from a terminal

Start a temporary Native key in one terminal.

```sh
rsk-emu start --name alice
rsk-emu status alice
```

When `ready` is true, run your usual test command in a second terminal.
Answer a prompt with `rsk-emu touch alice` or `rsk-emu deny alice`.
Open `rsk-emu gui alice` to inspect the same session.

To see what the host detects, run [`rsk status`](https://github.com/RS-Key/rsk-cli)
or [`rsk-tui --once`](https://github.com/RS-Key/rsk-tui) with only the test
key connected. You can also [query HID and PC/SC directly](https://docs.rskey.dev/emulator/integrations.html).
Run `rsk-emu stop alice` when you finish testing.

### Automate a touch

Keep the manual button key `alice` running. Start either helper, then
request a passkey registration or sign-in within 30 seconds. The helper
approves one prompt and leaves the key running. Check the result in your app.

[Python](https://github.com/RS-Key/python-rs-key-sdk) · [Setup and examples](https://docs.rskey.dev/emulator/sdk/python.html)

```python
from rs_key import Emulator

with Emulator.attach(name="alice") as key:
    key.presence().touch(timeout=30)
```

[TypeScript and Node.js](https://github.com/RS-Key/typescript-rs-key-sdk) · [Setup and examples](https://docs.rskey.dev/emulator/sdk/node.html)

```js
import { Emulator } from "@rs-key/sdk"

const client = await Emulator.attach({ name: "alice" })
try {
  await client.device.presence().touch({ timeout: 30_000 })
} finally {
  await client.close()
}
```

For a test suite, use the [pytest](https://docs.rskey.dev/emulator/sdk/pytest.html) or
[Playwright](https://docs.rskey.dev/emulator/sdk/playwright.html) fixtures. The [CI guide](https://docs.rskey.dev/emulator/ci.html)
covers automatic confirmation, recording and cleanup on a dedicated runner.
Other languages can use the [local Control API](https://docs.rskey.dev/emulator/api.html).

### Repeat a test with the same registration

A [profile](https://docs.rskey.dev/emulator/profiles.html) sets up a new key with a test PIN,
USB identity and applets. A [snapshot](https://docs.rskey.dev/emulator/snapshots.html) keeps
the credentials you already registered.

<details>
<summary>Register once and start each test from a fresh copy</summary>

```sh
rsk-emu create saved-key
rsk-emu start saved-key
```

Register the key in your app and run `rsk-emu touch saved-key` when prompted.
Once registration succeeds, stop the saved key and take a snapshot.

```sh
rsk-emu stop saved-key
rsk-emu snapshot create saved-key enrolled
rsk-emu start --snapshot enrolled --name trial
```

Sign in with `trial`. Run `rsk-emu stop trial` and repeat the last
`start` command for another attempt. The snapshot restores only the key.
[Reset the application's test data separately](https://docs.rskey.dev/emulator/reproduction.html).

</details>

## Building from source

Install Git, Rust and the [host build tools](https://docs.rskey.dev/emulator/install/source.html#prepare-the-checkout).
Run these commands from the repository root.

```sh
cargo build --release --locked
cargo run --release --locked -- gui
```

Add `target/release` to PATH for the CLI and SDK examples. This build runs
**Native**, which executes the Rust applets from [RS-Key](https://github.com/RS-Key/RS-Key)
on your CPU. Both button and touchscreen boards work in Native.

### When to use Picoem

[**Picoem**](https://github.com/RS-Key/picoem) boots the firmware ELF on
an emulated RP2350. Use it to test startup, USB handling or
[BOOTSEL with picotool](https://docs.rskey.dev/emulator/backends.html#use-picotool-with-picoem).
Install the [ARM tools](https://docs.rskey.dev/emulator/install/source.html#include-picoem),
then run `cargo emu doctor` and `cargo emu`. The executable in
`target/rsk-emu` includes both backends and both board images.

<details>
<summary>Build the images and host separately or supply custom images</summary>

Run `cargo emu images` to build both TrustZone images. Copy the complete
`target/rsk-emu/images` directory to a checkout with the same firmware
revision and run `cargo emu host` there. The builder checks the input
hashes and loads the matching boot ROM.

For a manual Cargo build, set these variables to absolute paths before
compiling.

| Variable | File |
| --- | --- |
| `RSK_EMU_ELF` | Combined Secure and Non-secure ELF for the button board |
| `RSK_EMU_DISPLAY_ELF` | Combined ELF for the touchscreen board |
| `RSK_EMU_ROM` | `roms/rp2350/bootrom-combined.bin` from the Picoem revision in [Cargo.toml](Cargo.toml) |

</details>

### Test changes in a local firmware checkout

Build a device from a trusted checkout without rebuilding the desktop app.
Replace `BUILD_ID` with the ID printed by the second command.

```sh
rsk-emu doctor --build --backend native --source ../RS-Key
rsk-emu build --backend native --source ../RS-Key
rsk-emu start --build-id BUILD_ID --export-only
```

[Compare Native and Picoem](https://docs.rskey.dev/emulator/firmware-tests.html), [run protocol tests over TCP](https://docs.rskey.dev/emulator/protocol-tests.html)
or [select a firmware revision and Cargo features](https://docs.rskey.dev/emulator/builds.html).

[Online manual](https://docs.rskey.dev/emulator/overview.html) · [Architecture](https://docs.rskey.dev/emulator/architecture.html) · [Compatibility](https://docs.rskey.dev/emulator/compatibility.html) · [Limitations](https://docs.rskey.dev/emulator/limits.html) · [Contributing](CONTRIBUTING.md) · [License](LICENSE) · [Notices](NOTICE)
