<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Copyright (C) 2026 RS-Key contributors -->

# Verify an emulator download

Check the repository and tag on the download page. For a file from
[RS-Key firmware releases](https://github.com/TheMaxMur/RS-Key/releases),
open `docs/supply-chain.md` at that firmware tag and use its original
manifest and signing identity. For example, [v0.5.0](https://github.com/TheMaxMur/RS-Key/releases/tag/v0.5.0)
ships firmware and verification files only. Its [verification guide](https://github.com/TheMaxMur/RS-Key/blob/v0.5.0/docs/supply-chain.md)
also covers the older signature filename.

The steps below apply to [standalone emulator packages](https://github.com/RS-Key/rsk-emu/releases).

Download the package, `SHA256SUMS`, `SHA256SUMS.sigstore.json` and
`rsk-emu-vX.Y.Z.intoto.jsonl` from the same release. Put them together
in a new directory. Check out the corresponding emulator tag, verify the
tag against a trusted maintainer key, and record its full commit ID.

With Python 3.11 or newer, cosign and the GitHub CLI on PATH, run the
following from that trusted checkout. Substitute the numeric version, the
full emulator commit and the path to your package.

```sh
python3 packaging/release.py --version X.Y.Z --revision COMMIT verify-download PATH
```

The verifier checks the signing identity, repository and tag, checks the
file against the signed inventory, and verifies its provenance against the
commit and reusable workflow. Keep the firmware commit separate. The
CycloneDX file for your platform identifies the emulator, firmware and
Picoem commits. It includes SHA-256 digests for the executable, both images,
boot ROM and the license files. Compare `rs-key:source_sha256` and
`rs-key:worker_sha256` with `source_hash` and `worker_hash` from
`rsk-emu doctor --json --export-only` on that platform. These are hashes of
the archives embedded in the installed application. Archive metadata can
differ across platforms even when the source files match.

The [build workflow](../.github/workflows/release-build.yml) verifies the tag
and dispatches the [package jobs](../.github/workflows/release-packages.yml).
A separate job validates the complete unsigned set before signing it.
The publication job checks the signed set and tag again before creating a
single release. A failed platform stops publication.
