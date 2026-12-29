<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator changes

## [Unreleased]

- Terminal commands show key readiness, available input, library entries,
  build checks and recording summaries. Use `--json` for full records.
  Pipes and redirected files keep the previous formats and exit codes.
  Each command's help lists the options relevant to that command.

- **Profile updated** compares a library profile with the settings used to
  create a key. Choose **View changes** on a running key or expand its row
  in **Library → Devices**. Existing keys keep their settings.

- Closing the desktop or **Board only** offers one choice for all listed
  temporary keys. Keep them running in the background or stop them and
  delete their credentials. Saved devices and explicit stores keep running.
  The desktop opens at full size when no key is running.
- Desktop and key startup remove abandoned temporary state from this
  version after checking the store locks. Older unmarked folders stay intact.

- Expand a row in **Library** to preview a device, snapshot or profile
  and use its actions. **More** includes rename and delete. Import files
  from the toolbar. Restore a snapshot by selecting a stopped device.

- The Workbench sidebar opens **Key settings**, **Events**, **Tests**,
  **Recordings** and **Library**. Find **Device & build** in **Key settings**.
  Use **Back to board** or **Escape** to return to the key.
  Browse saved recordings or open a file in **Recordings** to play it in
  Timeline, even with no key running.
- The sidebar highlight and tab underlines follow your selection. Hover
  over **Key settings**, **Events** or **Tests** to see which key it opens.
- The profile editor calls the three board options **RP2350 Button only**,
  **Touch** and **Touch V2**. Existing profiles keep the same board IDs.
- **Temporary key** is on by default below **Key name**. Turn it off
  to save a new key in the library. A clock and **Temporary** label
  mark running keys that lose their credentials when stopped. Existing
  storage preferences still apply.
- Choose **Start recording** in Timeline or Workbench to save new events
  from a running key. **Stop recording** opens the result in Timeline
  and leaves the key running. Each recording gets a separate folder in
  the emulator library. Workbench keeps showing live events between runs.
- The desktop enables BOOT gestures by default on button keys with
  manual confirmation. **Click BOOT** and **Hold** use the same layout
  as **Press BOOT** and **Deny**. The CLI still requires `--free-button`.
- In **Board only**, answer requests with the buttons below the board
  or click BOOT on the model. Display keys keep touchscreen input.
- **Board only** remembers your window size, position and pin setting
  across restarts on macOS, Windows and Linux with X11 or XWayland.
  Click the pin to keep the board on top. The full window stays
  unpinned. On Wayland without XWayland, only the size is restored.
- Choose **Board only** or press **B** in Focus or Workbench to shrink
  the window around a running key. The board stays upright and accepts
  touchscreen or BOOT input. Click the expand icon in the **RS-Key
  Emulator** header or press **Escape** to restore the previous view,
  window size and position.
- Open **Workbench** or **Timeline** without a virtual key. Drop a
  session folder, `report.json` or `trace.zip` on the empty Timeline
  to play back events without starting a key or connecting USB.
- The new window theme spreads from the sun or moon when you click it
  or press **T**. Reduced motion keeps the switch instant.
- The desktop starts keys in **Export only** mode when the local USB/IP
  client is unavailable. The new key form and the running key show the mode.
- **Lock** and **Escape** keep the board facing forward until you choose
  **Rotate** or press **R**. The touchscreen and BOOT remain available.
- **New key** and **Library → Profiles → Start temporary copy** build
  missing feature combinations from bundled sources. Both reuse the
  cached build next time. Local emulator builds package the matching
  worker lockfile.
- Drag the board preview in **Focus** or **New virtual key** to inspect
  either side without starting a key. Double-click to return to the front.
- In **Focus**, the highlight and checkmark slide between board choices
  as the new preview appears. Reduced motion makes the switch instant.
- All three desktop boards use the models from rskey.dev. They start
  upright and face you. Drag the case or background to rotate a board.
  It stops when you let go. The touchscreen and BOOT still accept input
  until you enter rotation mode.
- Fix black patches and stray screen pixels on the RP2350-Touch-LCD-2.8
  when you rotate the board or select **Back**.

## [0.1.0]

### Emulator

- Choose **Shortcuts** in the status bar or press **F1** for keyboard
  controls. **Lock** restores the front of the board after rotation.
  Board lighting and shadows follow the components and cutouts.
- Desktop transitions follow the system's reduced motion preference.
  Turn off **Interface animations** in Appearance
  to stop motion without pausing the key or hiding LED changes.
- Open a recording offline to find the first failure, search for a
  request and compare the states before and after each event.
  Missing rows and incomplete recordings are marked separately.
- Reopen a saved Picoem key or snapshot created with an external
  firmware image by passing the same ELF to `start --image`.
- Native and Picoem support Async APDU v1 and CTAP polling over CCID.
  The request inspector distinguishes progress, cancellation and
  response fragments without displaying operation identifiers.

- The status bar and CLI show the version from the Cargo manifest.
- Keep Picoem in BOOTSEL when a timer interrupt coincides with a USB reboot request.
- Recognize prompts and reconstruct recorded tabs in all nine built-in display palettes.
- Use the independent RS-Key firmware source for desktop and browser builds.
  The device build reports the firmware revision separately from the app.

- In the light theme, show a stopped worker as unavailable in Focus, wrap
  recovery instructions and distinguish failed USB/IP checks from warnings.
- Hide recording shortcuts until a key starts. With all keys stopped,
  Focus offers the library only when it contains saved keys.

- Check installed source and worker hashes and license files against the platform SBOM.
- Show local changes and the source and worker hashes in **Device & build**.
- Build the desktop and Native worker with Cargo on Windows, Linux and macOS.
- Run the same RP2350 display model on the desktop and in a browser.
- Compile a device from a local RS-Key checkout using the installed application.
- Allow Windows to clear a damaged cache entry once its last user exits.
- Reopen saved keys from PowerShell 7 on Windows without a false permissions error.
