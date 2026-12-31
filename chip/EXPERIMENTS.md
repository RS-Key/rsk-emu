<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# RP2350 in-memory experiments

These APIs operate on a serial `Chip`. Existing profile files and the normal
`power_up` constructor have no new fields. No file or device is required.
The caller supplies a virtual flash, synthetic OTP rows and a seed.

## Reset before the first instruction

`restart::Cause` and `Retention` select an experiment. Start a new ledger
after each reconstructed chip. The ROM and flash come from the old bus.
No ELF segments are reapplied. Call `sync_flash` to compare the entire
backing after a restart. Use memory-backed flash for these experiments.
Panel attachment, active USB transfers, wall-clock time, probes, logs and
callbacks do not transfer across reconstructed chips. CPU-only experiments
keep the bus in place.

The [RP2350 datasheet](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf)
defines chip-level resets in Table 560, PSM WDSEL in Table 564, watchdog
reason in Table 1361 and OTP locks in Table 1452 (DS-3 numbering).
The pinned Picoem crate documents each domain in `RESET.md`.

- `restart_rom_watchdog` requires a mounted timer or forced reset and the
  A4 ROM selection `0x01fffffe`. That mask includes OTP and BOOTRAM.
  The former reloads software locks from rows. BOOTLOCK and WRITE_ONCE
  start clear. Choose the ten SRAM banks and BOOTRAM data separately.
  The A4 source sets this mask in `src/main/arm/varm_apis.c`. Unsupported
  selections return an error. Read back the selection before restart.
- `restart` can also inject a counterfactual reset. The caller's retention
  choices only resolve unknowns. Preserving volatile OTP restrictions
  across a reset that actually selects OTP can stop ROM on a guarded
  read. Never treat this variant as the observed selection.
- Core 1 is held until the end of one host step on release. Observe the
  next step as well. A retained scratch word does not identify a fresh
  boot. Check a new instruction fetch and a new write independently.

## Mounted devices

| Device | Modeled behavior and limit |
| --- | --- |
| Watchdog | Picoem register semantics and a 1 MHz accumulator. Debug pause timing is outside this model. |
| PSM | 25 implemented bits, immediate DONE except forced-off blocks and explicit PROC1 release. No analog startup or general PSM sequencer. |
| BOOTRAM | 1 KiB RAM, set-only bits and eight claimable locks. The bare Picoem byte array does not provide these register effects. |
| OTP | The [serial OTP model](#otp-programming-experiments) checks locks, key presentation and raw programming at device dispatch and completion. |
| SHA256 | RESETS bit 17 gates the mounted engine and clears its state. This mount implements the byte stream and byte swap used by ROM. The built-in engine has a different interface and timing model. |
| QMI, XIP and USB | Command and sector effects, protocol transfers and modeled clocks. No physical flash latency, electrical behavior or complete remapping proof. |

`reboot_entries` returns the two addresses resolved from the loaded
ROM. The normal intercept stops the chip with the reboot flags in R0.
`execute_reboot_entry` removes one intercept on both cores before
stepping. Compare the resulting guest behavior as well as the PCs.
An unvisited entry supplies no evidence of equivalence.

## Replay

`experiment::Action` expresses link events, whole UF2 sectors, a cut,
power-on and observation of the next decision. The send callback drives a
real virtual host. Each range is checked against the supplied archive.
The observer must classify the first boot decision, including failures.
A disconnect only changes the link. A power cycle replaces volatile state.
A cut must be reached, stop the transfer and be followed by a power cycle.
A callback error without a cut fails the experiment. Keep separate
controls for transport errors.

Erase and program cuts use cumulative byte counts of their own operation
type. Zero means before the first byte. Equality includes the last byte.
The NOR model uses address order on erase and the page-program order on
write. It cannot predict physical cells at power loss. Chip stepping is
quantized. The cut freezes further array operations, not the exact CPU
cycle of power loss.

`start_observing` reports serial instruction, exception, access, DMA and
backing events without payloads. Validate monotonic sequence numbers,
`stop_observing` counts and the security and address annotations. A
callback that discards an event must return false. A finite trace leaves
unobserved schedules open. Results from a generic A4 ROM do not qualify
RP2354 silicon.

## OTP programming experiments

The serial mount implements the A4 ROM's raw-mode setup from
[`varm_otp.c`](https://github.com/raspberrypi/pico-bootrom-rp2350/blob/master/src/main/arm/varm_otp.c).
DS-3 sections 13.1, 13.3, 13.5 and 13.9 define the apertures, lock shim
and register interface. This is a functional subset of SBPI.

- A fresh `factory_rows` includes the five default LOCK1 values from
  section 13.5.5. Loading an existing file preserves its rows, including
  any earlier all-zero lock words. No migration adds irreversible bits.
- The lock shim checks Secure write authority at START and again at
  commit. It also checks each data read, including the second ECC row.
  Secure and Non-secure fields tighten independently. Encoding 2 denies
  access. Bootloader permissions are promoted by the ROM. They are
  outside the hardware shim.
- Key selectors and the six ECC keys load on OTP reset. A presented key
  changes only the additional restriction. The zero presentation clears
  access. A selected missing key, index 7 or a key with uncorrectable
  ECC cannot match. A valid key's rows are inaccessible. RP2350-E28
  selects key restrictions for lock words by containing page. The
  individual lock word still selects its own Secure write permission.
  This experiment excludes SWD authentication and physical key leakage.
- `USR.DCTRL` separates the read interface and programming bridge.
  Non-secure SBPI and interrupt accesses fault before register side
  effects. Other Non-secure control writes outside SW_LOCK are refused.
  RDATA clears on read. MISS, DONE, RDATA_VLD and failure interrupts
  have explicit clear paths. Masked interrupts assert NVIC line 38.
- A bridge instruction takes 16 synthetic system clocks. A raw program
  takes another 512 clocks. The mount advances at quantum boundaries.
  Overlap sets MISS. Unsupported modes and out-of-range commands cannot
  change rows. Model choices include the raw setup whitelist, completion
  flag polarity, early STOP cancellation and the behavior of invalid
  transactions. Neither the delays nor interrupted pulse outcomes are
  silicon measurements.
- `restart_selected_watchdog` uses the mounted request and WDSEL bit 1
  to retain the controller, sampled locks, presentation and pending work
  together, or reload from durable rows. Other retention choices remain
  explicit. A CPU-only reset leaves the controller running. Rebuilding
  a chip starts a fresh observation epoch. Drain events before rebuilding.
- `arm_otp_fault` selects one permitted row operation. Choose a dropped
  write, a subset mask, a guarded read failure after programming or a
  stuck busy flag. A full OTP reset discards unfinished work. An actual
  power loss can yield other electrical outcomes.
- `drain_otp_events` returns up to 4096 records with a cycle, master,
  row and phase, plus a count of lost records. A lock event names the
  page's first row. The burn list records only cycles and changed row
  indices. Register data and key bytes stay out of these traces. The bus
  observer records completed MMIO transactions separately. A device
  denial can complete a command with a failed status instead of a bus
  error. Check both ledgers for lost records. Cycles are local to the
  reconstructed chip and instruction issue is quantized.
- `cargo test --locked -p rsk-emu-chip --lib` covers the key and lock
  matrix, reset selection, interrupted operations and DMA to OTP and
  QMI with both allowed and denied bus policies. XIP reads on both
  cores see accepted changes. This does not imply flash immutability,
  exhaustive interleaving coverage or a guarantee about physical caches.
