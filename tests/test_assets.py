# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Keep redistributed fonts and board models with their notices."""

from pathlib import Path
import sys

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from check_sources import DESKTOP_ASSETS, check_assets


def test_packaged_desktop_assets_have_notices():
    check_assets(Path(__file__).resolve().parents[1] / "src/app/ui/assets")


@pytest.mark.parametrize(("filename", "notice"), DESKTOP_ASSETS.items())
def test_asset_notice_is_mandatory(tmp_path, filename, notice):
    for name in set(DESKTOP_ASSETS) | set(DESKTOP_ASSETS.values()):
        (tmp_path / name).write_bytes(b"fixture")
    check_assets(tmp_path)
    (tmp_path / notice).write_bytes(b" ")
    with pytest.raises(SystemExit, match=notice):
        check_assets(tmp_path)
    (tmp_path / notice).write_bytes(b"restored")
    (tmp_path / filename).unlink()
    with pytest.raises(SystemExit, match=filename):
        check_assets(tmp_path)


def test_another_font_is_not_covered_by_an_existing_license(tmp_path):
    (tmp_path / "extra.ttf").write_bytes(b"fixture")
    with pytest.raises(SystemExit, match="unclassified desktop assets"):
        check_assets(tmp_path)
