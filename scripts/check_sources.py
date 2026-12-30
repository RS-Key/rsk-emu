#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Check source identity for both workspaces and verify the four firmware forks."""

import argparse
import json
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM = "https://github.com/RS-Key/RS-Key"
FORKS = {"crypto-bigint", "p256", "p384", "sequential-storage"}


DESKTOP_ASSETS = {
    "Geist.ttf": "geist-LICENSE.txt",
    "Geist-SemiBold.ttf": "geist-LICENSE.txt",
    "GeistMono.ttf": "geist-mono-LICENSE.txt",
    "boards.zip": "README.md",
    "mark.rgba": "README.md",
    "app.png": "README.md",
}

def check_assets(directory):
    known = set(DESKTOP_ASSETS) | set(DESKTOP_ASSETS.values())
    unknown = {p.name for p in directory.iterdir()} - known
    if unknown:
        raise SystemExit(f"unclassified desktop assets {sorted(unknown)}")
    for asset, notice in DESKTOP_ASSETS.items():
        path = directory / notice
        if not (directory / asset).is_file() or not path.is_file() or not path.read_text(encoding="utf-8").strip():
            raise SystemExit(f"{asset} needs its notice in {notice}")


def read(path):
    return tomllib.loads(path.read_text(encoding="utf-8"))


def check(web, local):
    manifest = ROOT / ("web/Cargo.toml" if web else "Cargo.toml")
    config = ".cargo/local-web.toml" if web else ".cargo/local-rs-key.toml"
    ref = read(ROOT / "Cargo.toml")["workspace"]["dependencies"]
    locked = ref["rsk-device"]["rev"]
    picoem = ref["rp2350-emu"]["rev"]
    deps = read(manifest)
    direct = deps["dependencies"] if web else ref
    forks = FORKS - {"sequential-storage"} if web else FORKS | {"winit"}
    if set(deps["patch"]["crates-io"]) != forks:
        raise SystemExit(f"{manifest} does not patch the expected forks")
    direct = {k for k, v in direct.items() if isinstance(v, dict) and v.get("git") == UPSTREAM}
    source = f"git+{UPSTREAM}?rev={locked}#{locked}"
    target = ("wasm32-unknown-unknown" if web else
              subprocess.check_output(["rustc", "--print", "host-tuple"], text=True).strip())
    cmd = ["cargo", "metadata", "--locked", "--format-version", "1",
           "--filter-platform", target, "--manifest-path", str(manifest)]
    if local:
        cmd.extend(["--config", config])
    graph = json.loads(subprocess.check_output(cmd, cwd=ROOT))
    seen = set()
    for pkg in graph["packages"]:
        name = pkg["name"]
        if name == "rp2350-emu":
            if pkg["source"] != f"git+https://github.com/RS-Key/picoem?rev={picoem}#{picoem}":
                raise SystemExit(f"unexpected Picoem source {pkg['source']}")
        elif name in {"rsk-emu", "rsk-native", "rsk-emu-chip", "rsk-emu-web"}:
            continue
        elif name == "winit" and not web:
            path = Path(pkg["manifest_path"]).resolve()
            if pkg["source"] is not None or path != ROOT / "third_party/winit/Cargo.toml" or pkg["version"] != "0.30.13":
                raise SystemExit(f"unexpected winit source at {path}")
        elif name in FORKS or name.startswith("rsk-"):
            folder = "third_party" if name in FORKS else "crates"
            path = Path(pkg["manifest_path"]).resolve()
            if local:
                expected = local / folder / name / "Cargo.toml"
                if pkg["source"] is not None or path != expected:
                    raise SystemExit(f"expected {expected}, resolved {path}")
            elif pkg["source"] != source:
                raise SystemExit(f"unexpected source for {name} at {path}")
        else:
            continue
        if name in seen:
            raise SystemExit(f"duplicate package {name}")
        seen.add(name)
    missing = (direct | forks | {"rp2350-emu"}) - seen
    if missing:
        raise SystemExit(f"missing packages {sorted(missing)}")
    print(f"{manifest.name} for {target} verified {len(seen)} packages from {local or locked} and {picoem}")


if __name__ == "__main__":
    check_assets(ROOT / "src/app/ui/assets")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local", type=Path)
    parser.add_argument("--web", action="store_true")
    args = parser.parse_args()
    check(args.web, args.local.resolve(strict=True) if args.local else None)
