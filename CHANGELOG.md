<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator changes

## [Unreleased]

## [0.1.3]

### Shared interface

- Open Requests on desktop or in a browser to send WebAuthn, CTAP2,
  OpenPGP, PIV, OATH and raw messages to the selected virtual key.
  Edit passkey options as a form or JSON. Inspect signatures and counters
  separately from attestation trust. Desktop uses an export-only USB/IP key.
- Use the desktop Focus, Workbench, Timeline and Board only controls in
  the browser. Each virtual board has its own Picoem worker. Saved keys
  stay in this browser, and only one tab can write a key at a time.
- Press BOOT or Space in Lock mode to confirm a request on RP2350-One
  and Token2 Pico in the browser. The LCD button wakes the screen.
- Open RP2350-One, Token2 Pico and Touch LCD images from a release,
  a preview or a local UF2. Check the board before updating a saved key.

### Picoem

- Apply RP2350 page and key permissions to the mounted OTP model. Fresh
  virtual devices include factory page locks. Saved OTP files load unchanged.
  The serial [experiment API](chip/EXPERIMENTS.md#otp-programming-experiments)
  exposes command completion, in-memory faults and watchdog selection.
  Burn records now contain the cycle and changed row index only.
- The desktop and web builds use the Picoem fix for threaded bus handoff
  when the serial observer is active.
- Add [in-memory chip experiments](chip/EXPERIMENTS.md) for reset
  domains, A4 watchdog selection, per-core observation and interrupted
  sector repair. Mounted SHA256 now responds to reset line 17 and
  Non-secure OTP accesses use their own lock fields.
- The RP2350 OTP model exposes the BOOTDIS latch transition for a
  simulated core power down. Callers must supply the event explicitly.
  Saved device formats and ordinary restart behavior are unchanged.

### Emulator

- `cargo emu web` checks for the pinned wasm-bindgen CLI and Binaryen
  before compiling. If a tool is missing, the error names it and gives
  installation instructions. Missing assets now include the file path.

- Native reads the reported firmware version from each key at startup,
  on a virtual replug and on a warm reboot. CTAPHID, USB/IP and the
  applets share that version. Diagnostics retain the firmware release.

- Add a [portable agent skill](skills/rsk-emu/SKILL.md) for running
  isolated virtual keys and diagnosing device connections.

- When loading a custom Picoem ELF over USB/IP, set `usb.vid` and
  `usb.pid` in the profile to match the board. The emulator checks
  the pair against the firmware without writing it to the key.
  This supports the Token2 Pico image in RS-Key 0.5.3.

- Native button keys started with `--auto` now reject a CTAP reset
  more than ten seconds after startup. A timer used to count as a
  person reading a confirmation.

- In BOOTSEL on Windows, `picotool info -a` and readback after a write
  could time out when WinUSB requested a larger buffer than the ROM
  response. Picoem now uses the length in the PICOBOOT command.

- On Linux, losing the X11 window or its display can close the desktop.
  Reopen it to reconnect to the running keys. The desktop now handles
  failed geometry and input requests during shutdown.

- On Windows, open **RS-Key Emulator** from Start or run
  `RS-Key Emulator.exe` from the ZIP. Both launch the desktop without a
  console window. Use `rsk-emu.exe` for terminal commands.

- macOS uses the same RS-Key icon in Finder and in the running app.
  The package now seals the icon and licenses with an ad hoc signature.
  Apple has not notarized the app.

- The build check and the compiler now look for Rust in Cargo's bin
  directories and, on macOS, in Homebrew's standard locations. The
  Windows app also looks for the MSVC linker installed with Visual Studio.

- The built-in Native engine opens button and touchscreen keys saved by
  the 0.1.2 release. It checks the original executable, source archive
  and firmware revision. Custom builds still need their matching worker.

## [0.1.2]

### Emulator

- On Windows, the emulator creates key libraries and temporary storage
  with access limited to the current user from the start. It checks
  existing directories without changing their permissions.
- Windows checks the owner and permissions of existing key directories
  without loading the PowerShell security module. A failed permissions
  lookup and a shared directory now produce separate errors.
- Native and Picoem support Async APDU v1 and CTAP polling over CCID.
  The request inspector distinguishes progress, cancellation and response
  fragments without displaying operation identifiers.
- **Restart** and `rsk-emu restart` boot a running Picoem key from its
  current virtual flash on the same USB/IP port. This keeps the firmware
  you loaded in BOOTSEL across repeated restarts. Detach an external
  importer first. Thanks to @lockedmutex for [#4](https://github.com/RS-Key/rsk-emu/pull/4).
- A USB reboot request keeps Picoem in BOOTSEL even when a timer interrupt
  arrives at the same time.
- Reopen a saved Picoem key or snapshot created with an external firmware
  image by passing the same ELF to `start --image`.
- The desktop starts keys in **Export only** mode when the local USB/IP
  client is unavailable. The new key form and the running key show the mode.
- The desktop and browser share the RP2350 display model. The emulator
  recognizes prompts and reconstructs recorded tabs in all nine built-in
  display palettes.

### Board and controls

- The three board models from rskey.dev start upright and face you.
  Lighting and shadows follow the components and cutouts. Drag the case
  or background to rotate the board. It stops when you let go.
- Choose **Rotate** or press **R** to drag from anywhere on the board.
  This pauses BOOT and touchscreen input. **Lock** or **Escape** restores
  the front and resumes input. The board stays fixed until you choose
  **Rotate** again.
- Inspect either side of a board in **Focus** or **New virtual key** before
  starting a key. Double-click the preview to return to the front.
  Rotating the RP2350-Touch-LCD-2.8 or selecting **Back** no longer leaves
  black patches or stray screen pixels.
- Choose **Board only** or press **B** in Focus or Workbench to fit the
  window around a running key. Answer requests below the board, click BOOT
  on the model or use the touchscreen. The expand icon or **Escape** brings
  back the previous view, window size and position.
- Pin **Board only** to keep it on top. The full window stays unpinned.
  The board window remembers its size, position and pin setting across
  restarts on macOS, Windows and Linux with X11 or XWayland. On Wayland
  without XWayland, only the size is restored.
- Button keys with manual confirmation now accept BOOT gestures by default
  on the desktop. **Click BOOT** and **Hold** use the same layout as
  **Press BOOT** and **Deny**. The CLI still requires `--free-button`.
- Choose **Shortcuts** in the status bar or press **F1** for keyboard
  controls. Press **T** or click the sun or moon to switch themes.
  The new theme spreads from the icon. The board selector, sidebar
  highlight and tab underlines follow your selection.
- Desktop transitions respect the system's reduced motion preference.
  Turn off **Interface animations** in Appearance to switch views and
  themes instantly. The key keeps running and LED changes remain visible.

### Workbench and library

- Open **Key settings**, **Events**, **Tests**, **Recordings** and **Library**
  from the Workbench sidebar. Hover over the first three to see which key
  they open. Find **Device & build** in **Key settings**. Use **Back to board**
  or **Escape** to return to the key.
- Expand a library row to preview a device, snapshot or profile and use
  its actions. **More** includes rename and delete. Import files from the
  toolbar. Select a stopped device to restore a snapshot.
- **Profile updated** compares a profile with the settings used to create
  a key. Choose **View changes** on a running key or expand its row in
  **Library → Devices**. Existing keys keep their settings.
- The profile editor calls the three board options **RP2350 Button only**,
  **Touch** and **Touch V2**. Existing profiles keep the same board IDs.
- **Temporary key** is on by default below **Key name**. Turn it off to
  save a key in the library. Existing storage preferences still apply.
  A clock and **Temporary** label mark keys that lose their credentials
  when stopped.
- When you close the desktop or **Board only**, choose whether to keep
  all listed temporary keys running in the background or stop them and
  delete their credentials. Saved devices and explicit stores keep running.
  The desktop opens at full size when no key is running.
- Desktop and key startup remove abandoned temporary state from this
  version after checking store locks. Older unmarked folders stay intact.
- In the light theme, Focus marks stopped workers as unavailable, wraps
  recovery instructions and distinguishes failed USB/IP checks from warnings.
  With all keys stopped, Focus offers the library only if it has saved keys.

### Recordings and reports

- Choose **Start recording** in Timeline or Workbench to save new events
  from a running key. **Stop recording** opens the result in Timeline and
  leaves the key running. Each recording gets a separate library folder.
  Workbench keeps showing live events between runs. Recording shortcuts
  appear when a key starts.
- Open Workbench or Timeline without a running key. Browse saved recordings
  or open a file in **Recordings**. Drop a session folder, `report.json`
  or `trace.zip` on the empty Timeline to play events without connecting USB.
- Open a report offline to find the first failure, search for a request
  and compare the states before and after each event. Missing rows and
  incomplete recordings are marked separately.

### Terminal and builds

- Terminal commands summarize key readiness, available input, library
  entries, build checks and recordings. Use `--json` for full records.
  Pipes and redirected files keep their previous formats and exit codes.
  Each command's help lists the options relevant to that command.
- The status bar and CLI show the version from the Cargo manifest.
  The device build reports the firmware revision separately.
- Desktop and browser builds use the independent RS-Key firmware source.
  Build the desktop and Native worker with Cargo on Windows, Linux and
  macOS, or compile a device from a local RS-Key checkout using the
  installed application.
- **New key** and **Library → Profiles → Start temporary copy** build
  missing feature combinations from bundled sources and reuse the cached
  build next time. Local emulator builds package the matching worker lockfile.
- Check installed source and worker hashes and license files against the
  platform SBOM. **Device & build** shows local changes and both hashes.
- Windows clears a damaged cache entry once its last user exits.
  PowerShell 7 can reopen saved keys without a false permissions error.

## [0.1.1]

The Windows installation check failed when reopening the library.
The tag remains available without release packages.

## [0.1.0]

The tag remains available. No packages were published. The Windows
installation check failed when opening a second virtual key.
