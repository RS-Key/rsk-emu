<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Desktop window dependency

The desktop uses [winit 0.30.13](https://crates.io/crates/winit/0.30.13)
under [Apache-2.0](winit/LICENSE). The source archive has SHA-256
`a6755fa58a9f8350bd1e472d4c3fcc25f824ec358933bba33306d0b63df5978d`.
The copy contains the library, build script, normalized Cargo manifest,
license and readmes. The manifest omits the examples and integration tests.

The X11 changes in `src/platform_impl/linux/x11` cover an external window
destroy while the close dialog is open, and a lost display connection.

- `window.rs`, `util/geometry.rs` and `event_processor.rs` adapt
  [upstream change 4909](https://github.com/rust-windowing/winit/pull/4909)
  to the 0.30 window API. A closed drawable has no position or size.
- `mod.rs` skips queued redraws after the window disappears and exits
  the loop on XInput connection loss.
- `event_processor.rs` handles input context failures during focus
  changes and window destruction.
- `ime/input_method.rs` checks the returned XIM style list before
  constructing a slice. In `linux/common/xkb/keymap.rs` a missing
  keysym pointer produces the same result as a missing mapping.

When a compatible release includes these fixes, remove the path override,
the bundled copy and the corresponding source checks together. Run
`bash scripts/check_x11.sh` against the release binary on both Linux
architectures and verify that the two keys keep their owners.
