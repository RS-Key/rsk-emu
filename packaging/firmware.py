# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Locate the pinned board toolchain for the image and Linux packaging jobs."""

import json
from pathlib import Path
import subprocess

from package import pinned_revisions


def checkout():
    commit, _ = pinned_revisions()
    target = subprocess.check_output(["rustc", "--print", "host-tuple"], text=True).strip()
    graph = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]))
    device, = [pkg for pkg in graph["packages"] if pkg["name"] == "rsk-device"]
    if device["source"] != f"git+https://github.com/TheMaxMur/RS-Key?rev={commit}#{commit}":
        raise ValueError("use a pinned firmware checkout for release builds")
    return Path(device["manifest_path"]).parents[2]


if __name__ == "__main__":
    print(checkout())
