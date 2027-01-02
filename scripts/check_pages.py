#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2027 RS-Key contributors

"""Check the exact Pages upload, including paths the uploader would dereference."""

import hashlib
import json
from pathlib import Path
import sys


def verify(site):
    public = {
        "index.html", "style.css", "icon.svg", "app.js", "firmware.js",
        "relying-party.js", "storage.js", "webauthn.js", "worker.js",
        "bootrom.bin", "LICENSE.txt", "bootrom-LICENSE.txt", "firmware.json",
        "emulator.js", "emulator_bg.wasm", "rsk_emu.js", "rsk_emu_bg.wasm",
        ".well-known/security.txt",
    }
    boards = {"default", "display", "token2-pico"}
    for board in boards:
        public.add(f"rs-key-v0.5.3-{board}.uf2")
    if site.is_symlink() or not site.is_dir():
        raise ValueError("invalid Pages root")
    paths = {path.relative_to(site).as_posix(): path for path in site.rglob("*")}
    if set(paths) != public | {".well-known"}:
        raise ValueError("missing or unexpected Pages file")
    for name, path in paths.items():
        if path.is_symlink() or (not path.is_file() if name in public else not path.is_dir()):
            raise ValueError("unexpected file type in Pages upload")
    security = paths[".well-known/security.txt"].read_text(encoding="utf-8").splitlines()
    if "Canonical: https://emu.rskey.dev/.well-known/security.txt" not in security:
        raise ValueError("wrong Pages disclosure address")
    firmware = json.loads(paths["firmware.json"].read_bytes())
    if set(firmware) != boards:
        raise ValueError("incomplete board list")
    hashes = {}
    for name in sorted(public):
        data = paths[name].read_bytes()
        if not data:
            raise ValueError(f"{name} is empty")
        hashes[name] = hashlib.sha256(data).hexdigest()
    for board, image in firmware.items():
        name = f"rs-key-v0.5.3-{board}.uf2"
        if (image["bundled"] is not True or image["tag"] != "v0.5.3"
                or image["name"] != name or image["size"] != paths[name].stat().st_size
                or image["sha256"] != hashes[name]):
            raise ValueError(f"wrong image for {board}")
    for name, digest in hashes.items():
        print(f"{digest}  {name}")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
