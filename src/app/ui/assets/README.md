<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Desktop assets

The desktop loads these files from the executable. It needs no web
server, system font installation or network connection.

- Geist (450 and 600) and Geist Mono (450) are static TrueType
  instances of the RS-Key landing page's variable WOFF2 fonts. Use
  FontTools to instantiate the `wght` axis and clear the web font
  flavor. Keep both upstream SIL OFL 1.1 notices with the fonts.
- `mark.rgba` is the 128 × 128 RGBA rendering of the RS-Key SVG mark.
- `app.png` is the desktop icon for macOS and Windows. Regenerate it with
  the ICNS and ICO files from the repository root on macOS using
  `swift packaging/icons.swift`. The source is `packaging/rsk-emu.svg`.
- `boards.zip` contains the three meshes and five print textures from
  the [RS-Key landing page](https://github.com/RS-Key/landing/tree/8297bd9b5c4674bbda818b981b7c740845e4f7a3/public/assets)
  (© 2026 RS-Key contributors, AGPL-3.0-only). The Token2 Pico is an
  [original illustration](https://github.com/RS-Key/landing/blob/8297bd9b5c4674bbda818b981b7c740845e4f7a3/README.md#license-and-credits).

## Refresh the boards

From the repository root, run
`python3 scripts/import_boards.py ../rskey-landing/public/assets`.
Only this step needs `dwebp` from libwebp. The script unpacks the
gzip meshes and decodes the WebP files to RGBA without changing the
material channels.

The [renderer](../board/model.rs) reads the landing page's
[mesh format](https://github.com/RS-Key/landing/blob/8297bd9b5c4674bbda818b981b7c740845e4f7a3/design/export.py).
It uses an upright orthographic view so BOOT, the LED and touch input
share the same projection. Texture alpha encodes metallic reflectance.
The LCD has no front print. Its marked triangles carry the live RGB565
frame. The archive contains no recorded session or device data.
