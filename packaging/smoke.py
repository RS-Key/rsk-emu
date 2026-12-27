# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Exercise installed files with no USB driver, display or development tools."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def check_inventory(exe, info, sbom, licenses):
    from package import LICENSES, digest

    app = sbom["metadata"]["component"]
    fields = {p["name"]: p["value"] for p in app["properties"]}
    if (app["hashes"] != [{"alg": "SHA-256", "content": digest(exe)}]
            or app["version"] != info["version"]
            or fields["rs-key:revision"] != info["emulator_revision"]
            or fields["rs-key:firmware_revision"] != info["bundled_revision"]
            or fields["rs-key:source_sha256"] != info["source_hash"]
            or fields["rs-key:worker_sha256"] != info["worker_hash"]):
        raise ValueError("installed build differs from SBOM")
    for name in LICENSES:
        files = [c for c in sbom["components"] if c["type"] == "file" and c["name"] == "licenses/" + name]
        expected = [{"alg": "SHA-256", "content": digest(licenses / name)}]
        if len(files) != 1 or files[0]["hashes"] != expected:
            raise ValueError(f"installed {name} differs from SBOM")


def smoke(exe, version, revision, firmware_revision=None, sbom=None, licenses=None):
    # Leave room for Unix socket names even with a long per-user TMPDIR.
    with tempfile.TemporaryDirectory(dir="/tmp" if os.name == "posix" else None) as tmp:
        env = dict(os.environ, RSK_EMU_HOME=str(Path(tmp) / "library"), XDG_RUNTIME_DIR=tmp)
        for name in ("DISPLAY", "WAYLAND_DISPLAY", "RSK_EMU_ROM", "RSK_EMU_ELF",
                     "RSK_EMU_DISPLAY_ELF"):
            env.pop(name, None)

        def run(*args):
            # A Windows owner can keep an inherited pipe alive after start exits.
            with tempfile.TemporaryFile() as output:
                subprocess.run([exe, *args], cwd=tmp, env=env, stdout=output,
                               timeout=150, check=True)
                output.seek(0)
                return json.load(output)

        info = run("doctor", "--json", "--export-only")
        if (not info["ok"] or info["version"] != version or info["emulator_revision"] != revision
                or info["bundled_revision"] != (firmware_revision or revision)):
            raise ValueError("unexpected installed version, revision or missing resources")
        if sbom:
            check_inventory(exe, info, json.loads(sbom.read_bytes()), licenses)
        for backend in ("native", "picoem"):
            for board in ("default", "display"):
                name = f"probe-{backend}-{board}"
                row = run("start", "--name", name, "--backend", backend, "--board", board,
                          "--offline", "--export-only", "--timeout", "120")
                try:
                    deadline = time.monotonic() + 120
                    selected = False
                    while time.monotonic() < deadline:
                        status = run("status", "--name", name)
                        if (status["session"] != row["session"] or status["backend"] != backend
                                or status["panel"] != (board == "display")
                                or status["build"]["version"] != version
                                or status["build"]["emulator_revision"] != revision):
                            raise ValueError(f"{name} opened a different device")
                        if board == "display" and not selected:
                            prompt = run("prompt", "--name", name)
                            if prompt and prompt.get("purpose") == "onboarding" and "skip" in prompt["choices"]:
                                if not run("select", "skip", "--name", name)["delivered"]:
                                    raise ValueError("onboarding input was not delivered")
                                selected = True
                        elif status["listening"]:
                            break
                        time.sleep(0.25)
                    else:
                        raise TimeoutError(f"{name} did not finish onboarding and open a USB export")
                finally:
                    run("stop", "--name", name)
                print(version, revision, backend, board, "OK")
        if run("list"):
            raise ValueError("a temporary device was left behind")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--firmware-revision")
    parser.add_argument("--sbom", type=Path)
    parser.add_argument("--licenses", type=Path)
    args = parser.parse_args()
    if bool(args.sbom) != bool(args.licenses):
        parser.error("pass --sbom and --licenses together")
    if not args.firmware_revision:
        from package import pinned_revisions
        args.firmware_revision = pinned_revisions()[0]
    smoke(args.binary.resolve(), args.version, args.revision, args.firmware_revision, args.sbom, args.licenses)
