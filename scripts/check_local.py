# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Exercise real USB descriptors after editing a disposable checkout of the pinned firmware."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ".cargo/local-rs-key.toml"
PRODUCT = "RS-Key Security Key"
TEST_PRODUCT = "Local USB test"


def descriptors(port):
    with socket.create_connection(("127.0.0.1", port), timeout=30) as sock, sock.makefile("rb") as stream:
        sock.sendall(struct.pack(">HHI32s", 0x111, 0x8003, 0, b"rsk-emu"))
        if stream.read(8) != struct.pack(">HHI", 0x111, 3, 0) or len(stream.read(312)) != 312:
            raise ValueError("USB/IP import failed")

        def read(seq, descriptor, language, size):
            setup = struct.pack("<BBHHH", 128, 6, descriptor, language, size)
            sock.sendall(struct.pack(">10I", 1, seq, 0, 1, 0, 0, size, 0, 0, 0) + setup)
            cmd, reply, _, _, _, status, length = struct.unpack_from(">5IiI", stream.read(48))
            if (cmd, reply, status) != (3, seq, 0) or length > size:
                raise ValueError("USB descriptor request failed")
            data = stream.read(length)
            if len(data) < 2 or data[0] != length or data[1] != descriptor >> 8:
                raise ValueError("invalid USB descriptor")
            return data

        device = read(1, 0x100, 0, 18)
        language = int.from_bytes(read(2, 0x300, 0, 255)[2:4], "little")
        product = read(3, 0x300 + device[15], language, 255)
        return product[2:].decode("utf-16le"), int.from_bytes(device[12:14], "little")


def cli(exe, *args):
    with tempfile.TemporaryFile() as output:
        subprocess.run([exe, *args], stdout=output, check=True, timeout=600)
        output.seek(0)
        return json.load(output)


def probe(exe, backend, product, release, *args):
    name = f"probe-{backend}"
    state = cli(exe, "start", "--name", name, "--backend", backend, "--export-only", "--offline", *args)
    port = state["export_port"]
    try:
        actual = descriptors(port)
        print(backend, actual, state["build"].get("build_id"), state["build"]["sha256"], flush=True)
        if actual != (product, release):
            raise ValueError(f"{backend} returned {actual}, expected {(product, release)}")
    finally:
        cli(exe, "stop", name)
    with socket.socket() as sock:
        sock.settimeout(2)
        if sock.connect_ex(("127.0.0.1", port)) == 0:
            raise ValueError("export port still open")


def compare(work, source, installed):
    app = work / "rsk-emu"
    firmware = work / "RS-Key"
    shutil.copytree(ROOT, app, ignore=shutil.ignore_patterns(".git", "target", "node_modules", ".venv"))
    subprocess.run(["git", "clone", "--local", "--quiet", "--no-hardlinks", source, firmware], check=True)
    os.environ["RSK_EMU_HOME"] = str(work / "library")
    os.environ.pop("CARGO_TARGET_DIR", None)
    cache = work / "cache"

    def run(*cmd):
        subprocess.run(cmd, cwd=app, check=True)

    run("cargo", "emu", "local")
    run("python3", "scripts/check_sources.py", "--local", firmware)
    main = firmware / "firmware/src/main.rs"
    phy = firmware / "crates/rsk-phy/src/lib.rs"
    pin = main.read_text(encoding="utf-8")
    strings = phy.read_text(encoding="utf-8")
    match = re.search(r"let device_release: u16 = (0x[\da-fA-F]{4});", pin)
    if not match or strings.count("product.unwrap_or(defaults.1),") != 1:
        raise ValueError("update the USB descriptor fixture for this firmware")
    original = int(match[1], 16)
    changed = original ^ 1
    initial = None
    ids = set()
    for case in ("baseline", "product", "restored", "release", "final"):
        product = TEST_PRODUCT if case == "product" else PRODUCT
        bcd = changed if case == "release" else original
        if case in ("product", "restored"):
            text = strings.replace("product.unwrap_or(defaults.1),", f'product.unwrap_or("{TEST_PRODUCT}"),')
            phy.write_text(text if case == "product" else strings, encoding="utf-8")
        if case in ("release", "final"):
            text = pin[:match.start(1)] + f"0x{changed:04X}" + pin[match.end(1):]
            main.write_text(text if case == "release" else pin, encoding="utf-8")
        run("cargo", "build", "--release", "--locked", "--config", CONFIG)
        native = product if case == "product" else f"{product} (emulator)"
        probe(app / "target/release/rsk-emu", "native", native, bcd)
        info = cli(installed, "build", "--source", firmware, "--backend", "native", "--cache", cache, "--offline")
        build = info["build_id"]
        ids.add(build)
        if case == "baseline":
            initial = build
        dirty = case in ("release", "product")
        if info["modified"] != dirty or (build != initial) != dirty:
            raise ValueError(f"unexpected worker reuse for {case}")
        probe(installed, "native", native, bcd, "--cache", cache, "--build-id", build)
        subprocess.run(["bash", "scripts/build.sh"], cwd=firmware, check=True)
        image = firmware / "target/trustzone/combined.elf"
        print(case, info["source_hash"], hashlib.sha256(image.read_bytes()).hexdigest(), flush=True)
        probe(installed, "picoem", product, bcd, "--image", image)
    if len(ids) != 3:
        raise ValueError("different edits shared a worker")
    probe(installed, "native", f"{PRODUCT} (emulator)", original, "--cache", cache, "--build-id", initial)
    run("cargo", "build", "--release", "--locked")
    run("python3", "scripts/check_sources.py")
    probe(app / "target/release/rsk-emu", "native", f"{PRODUCT} (emulator)", original)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="pinned local Git checkout printed by packaging/firmware.py")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/rsk-emu/rsk-emu")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        compare(Path(tmp), options.source.resolve(strict=True), options.binary.resolve(strict=True))
