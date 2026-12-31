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
| OTP | Read-only experiments check voting, ECC and guarded reads, key validity flags and independent Secure and Non-secure lock fields. NS writes outside the lock range fault in this model. Key presentation, full access attribution and all possible reset orderings remain unqualified. |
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
