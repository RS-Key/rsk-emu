# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Exercise actual stdout detection after cargo test has built the executable."""

import os
from pathlib import Path
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "debug" / "rsk-emu"


@pytest.mark.skipif(not hasattr(os, "openpty"), reason="requires a Unix pseudo-terminal")
def test_terminal_output_preserves_captured_records(tmp_path):
    env = dict(os.environ, RSK_EMU_HOME=str(tmp_path / "lib"),
               XDG_RUNTIME_DIR=str(tmp_path), TERM="xterm-256color")
    env.pop("NO_COLOR", None)

    def terminal(*args, **settings):
        master, slave = os.openpty()
        try:
            subprocess.run([BINARY, *args], env={**env, **settings}, cwd=tmp_path,
                           stdout=slave, check=True, timeout=10)
            os.set_blocking(master, False)
            return os.read(master, 4096).replace(b"\r\n", b"\n")
        finally:
            os.close(slave)
            os.close(master)

    assert b"\033[" in terminal("list")
    plain = terminal("list", NO_COLOR="1")
    assert b"No keys" in plain and b"\033[" not in plain
    assert plain == terminal("list", TERM="dumb")
    captured = subprocess.check_output([BINARY, "list"], env=env, cwd=tmp_path, timeout=10)
    assert captured == terminal("--json", "list") == terminal("list", "--json") == b"[]\n"
    assert terminal("profile", "list", "--json") == b"[]\n"
