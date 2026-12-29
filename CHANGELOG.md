<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RS-Key Emulator changes

## [Unreleased]

- Build the desktop GUI for the browser with `cargo emu web-desktop`.
  Run Focus, Workbench and Timeline with a Native button key or Picoem
  display UF2. Saved keys stay in the browser's local library.
- Load the latest compatible stable UF2 for new browser keys through
  the web flasher. Keep the original firmware when reopening saved keys.
  Use **Demo** to register a passkey and verify a sign-in on either backend.
- Make the 3D board follow vertical drags and flicks.
- Fit Focus and key creation to phone screens. Tap a text field to
  request the on-screen keyboard.

## [0.1.0]

### Emulator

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
