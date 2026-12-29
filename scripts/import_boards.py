# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Pack the landing page's board models for offline desktop builds."""

import gzip
import subprocess
import sys
import zipfile
from io import BytesIO
from pathlib import Path


def pack(assets: Path) -> bytes:
    data = BytesIO()
    with zipfile.ZipFile(data, "w") as archive:
        def add(name: str, payload: bytes) -> None:
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            archive.writestr(entry, payload, compress_type=zipfile.ZIP_DEFLATED)

        for board in ("one", "token2", "lcd"):
            mesh = (assets / f"{board}.mesh").read_bytes()
            add(board, gzip.decompress(mesh))
            for side in ("face", "rear"):
                if board == "lcd" and side == "face":
                    continue
                name = f"{board}-{side}"
                pam = subprocess.check_output(
                    ["dwebp", "-quiet", str(assets / f"{name}.webp"), "-pam", "-o", "-"]
                )
                header, rgba = pam.split(b"ENDHDR\n", 1)
                if b"TUPLTYPE RGB_ALPHA" not in header:
                    raise ValueError(f"{name} has no metallic channel")
                add(f"{name}.rgba", rgba)
    return data.getvalue()


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/app/ui/assets/boards.zip"
    target.write_bytes(pack(Path(sys.argv[1])))
