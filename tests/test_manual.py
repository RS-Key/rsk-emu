# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Check local links and images without contacting a remote site."""

from pathlib import Path
import re
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
SKILL = ROOT / "skills" / "rsk-emu"


def test_documentation_links():
    pages = [*ROOT.glob("*.md"), *ROOT.glob("chip/*.md"), *SKILL.rglob("*.md")]
    sections = {}
    links = []
    for page in pages:
        text = re.sub(r"^```.*?^```", "", page.read_text(encoding="utf-8"), flags=re.M | re.S)
        headings = re.findall(r"^#{1,6}\s+(.+)$", text, re.M)
        sections[page] = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
        sections[page].update(re.findall(r'<(?:a|details) id="([^"]+)"', text))
        for target in re.findall(r"\]\(([^)\s]+)\)", text):
            url = urlsplit(target)
            if not url.scheme and not url.netloc:
                path = (page.parent / unquote(url.path)).resolve() if url.path else page
                if page.is_relative_to(SKILL):
                    assert path.is_relative_to(SKILL), f"{page.name} needs {target} outside the skill"
                links.append((page, target, path, unquote(url.fragment)))
    broken = [f"{page.relative_to(ROOT)} -> {target}" for page, target, path, fragment in links
              if not path.is_relative_to(ROOT) or not path.exists()
              or (fragment and path.suffix == ".md" and fragment not in sections.get(path, set()))]
    assert not broken, "\n".join(broken)
