# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors
"""Verify the entry point, including failures at the Actions and artifact boundaries."""

from copy import deepcopy
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = (ROOT / ".github/workflows/check.yml").read_text()
REPO = {"id": 1514239304}
BASE, HEAD, MERGE, TREE = (x * 40 for x in "abcd")
OK = {"status": "completed", "conclusion": "success"}
PR = "pull_request"
LINUX = "ubuntu-24.04"
HOST = [LINUX, LINUX + "-arm", "macos-15", "windows-2022"]


def test_workflow_keeps_the_event_build():
    assert WORKFLOW.count("python -I -S scripts/ci_pair.py") == 3
    assert WORKFLOW.count("CI evidence ") == 3
    assert WORKFLOW.count("concurrency:") == 3
    assert "cancel-in-progress:" not in WORKFLOW
    assert "Test workspace and builder\n        shell: bash\n" in WORKFLOW
    for name in ("Build and verify the installed emulator", "Check USB export without a driver",
                 "Check Control API and snapshots", "Audit the pinned application"):
        assert "steps.pair" not in WORKFLOW.split("- name: " + name)[1].split("\n      - ")[0]
    assert '--revision "$GITHUB_SHA"' in WORKFLOW
    assert "uses: ./.github/workflows/release-packages.yml" in WORKFLOW
    assert "ci_pair" not in (ROOT / ".github/workflows/release-packages.yml").read_text()


@pytest.mark.parametrize("event", ["push", PR])
@pytest.mark.parametrize("job,runner", [
    *(("host", x) for x in HOST), *(("board", x) for x in HOST[:-1]), ("local", LINUX),
])
def test_pair(tmp_path, monkeypatch, event, job, runner):
    spec = importlib.util.spec_from_file_location("pair", ROOT / "scripts/ci_pair.py")
    ci = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ci)
    monkeypatch.chdir(tmp_path)
    live = {"number": 8, "state": "open", "merged": False, "merge_commit_sha": MERGE,
            "base": {"sha": BASE, "repo": REPO, "ref": "main"}, "head": {"sha": HEAD, "repo": REPO, "ref": "dev"}}
    payload = {"number": 8, "repository": REPO, "action": "synchronize", "forced": False, "after": HEAD,
               "pull_request": live}
    Path("event").write_text(json.dumps(payload))
    sha = MERGE if event == PR else HEAD
    other = "push" if event == PR else PR
    source = HEAD if event == PR else MERGE
    osname = "Windows" if runner.startswith("windows") else "macOS" if runner.startswith("mac") else "Linux"
    for key, value in dict(GITHUB_REPOSITORY="RS-Key/rsk-emu", GITHUB_RUN_ATTEMPT="1", GITHUB_RUN_ID="11",
                           GITHUB_JOB=job, GITHUB_EVENT_PATH="event", GITHUB_WORKFLOW_SHA=sha, GITHUB_SHA=sha,
                           GITHUB_REF="refs/pull/8/merge" if event == PR else "refs/heads/dev",
                           GITHUB_EVENT_NAME=event, GITHUB_OUTPUT="out", GITHUB_STEP_SUMMARY="summary",
                           RUNNER_ENVIRONMENT="github-hosted", RUNNER_ARCH="ARM64" if runner in HOST[1:3] else "X64",
                           RUNNER_OS=osname, ImageOS=runner, ImageVersion="123", PLATFORM=runner).items():
        monkeypatch.setenv(key, value)
    run = dict(OK, id=10, run_attempt=1, workflow_id=7, head_sha=HEAD, head_branch="dev", event=other,
               path=".github/workflows/check.yml", repository=REPO, head_repository=REPO, pull_requests=[{"number": 8}])
    page = {"workflow_runs": [], "total_count": 0}
    commit = {"sha": MERGE, "tree": {"sha": TREE}, "parents": [{"sha": BASE}, {"sha": HEAD}]}
    api = {"pulls?state=open&head=RS-Key:dev&base=main": [live], "pulls/8": live, f"git/commits/{MERGE}": commit,
           "actions/runs/11": dict(run, id=11, event=event), "actions/runs/10": run}
    monkeypatch.setattr(ci, "api", lambda path: page if path.startswith("actions/workflows/") else api[path])
    damaged = None
    changed = None

    def command(*args):
        if args[:2] == ("git", "rev-parse"):
            return sha if args[-1] == "HEAD" else TREE
        if args[:2] == ("git", "status"):
            return ""
        if args[:3] == ("gh", "run", "download"):
            folder = Path(args[args.index("--dir") + 1])
            folder.mkdir(exist_ok=True)
            (folder / "inputs.json").write_bytes(b"bad" if damaged == "inputs.json" else b"trusted")
            for name in ("button.elf", "display.elf"):
                (folder / name).write_bytes(b"bad" if damaged == name else b"image")
        return "tool 2" if args[0] == changed else "tool 1"

    monkeypatch.setattr(ci, "command", command)
    Path("target").mkdir()
    Path("target/pytest.json").write_text(json.dumps({"install": []}))

    def probe():
        Path("out").write_text("")
        Path("summary").write_text("")
        ci.main()
        return dict(line.split("=", 1) for line in Path("out").read_text().splitlines())

    miss = probe()
    assert miss["head"] == HEAD and "hit" not in miss
    marker = f"CI evidence {source} {miss['key']}"
    if job == "board":
        digest = hashlib.sha256()
        for data in (b"trusted", b"image", b"image"):
            digest.update(hashlib.sha256(data).digest())
        marker += " " + digest.hexdigest()
    commands = ci.required(job, runner)
    for name in commands:
        assert "- name: " + name + "\n" in WORKFLOW
    steps = [dict(OK, name=n, number=i) for i, n in enumerate([*commands, marker], 1)]
    variants = HOST if job == "host" else HOST[:-1] if job == "board" else [LINUX]
    jobs = [dict(OK, name=job if job == "local" else f"{job} ({label})", labels=[label], head_sha=HEAD,
                 id=i + 90, run_id=10, run_attempt=1, steps=steps) for i, label in enumerate(variants)]
    api["actions/runs/10/attempts/1/jobs?per_page=100"] = {"jobs": jobs, "total_count": len(jobs)}
    # GitHub keeps the other marker as a skipped step, sometimes with the literal expression.
    steps.insert(0, dict(status="completed", conclusion="skipped", name="CI source ${{ github.sha }}", number=0))
    page.update(workflow_runs=[run], total_count=1)
    for obj, field, wrong in [
        (run, "status", "in_progress"), (run, "head_branch", "fork"),
        (run, "conclusion", "cancelled"), (run, "event", event), (run, "run_attempt", 2),
        (run, "head_repository", {"id": 9}), (run, "workflow_id", 9),
        (commit["tree"], "sha", "f" * 40), (live["base"], "sha", "e" * 40),
        (steps[1], "conclusion", "skipped"), (steps[-1], "name", marker + "x"),
        (next(j for j in jobs if j["labels"] == [runner]), "status", "queued"),
        (jobs[0], "conclusion", "failure"), (jobs[0], "name", "missing"),
    ]:
        original, obj[field] = obj[field], wrong
        assert "hit" not in probe(), field
        obj[field] = original
    monkeypatch.setenv("ImageVersion", "456")
    assert "hit" not in probe()
    monkeypatch.setenv("ImageVersion", "123")
    if runner.startswith("ubuntu"):
        for changed in ("uname", "dpkg-query"):
            assert "hit" not in probe()
        changed = None
    if job == "board":
        for damaged in ("inputs.json", "button.elf", "display.elf"):
            assert "hit" not in probe()
            assert not Path("target/rsk-emu/images").exists()
        damaged = None
    current = api["actions/runs/11"]
    current.update(status="completed", conclusion="failure")
    assert "hit" not in probe()
    current.update(status="pending" if event == PR else "queued", conclusion=None)
    run.update(status="pending", conclusion=None)
    assert "hit" not in probe()
    run.update(status="queued", conclusion=None)
    row = next(j for j in jobs if j["labels"] == [runner])
    row.update(status="queued", conclusion=None)
    assert "hit" not in probe()
    row.update(OK)
    if event == "push":
        run.update(OK)
    receipt = probe()
    assert receipt.get("hit") == "true"
    assert "/actions/runs/10/job/" in Path("summary").read_text()
    if job == "board":
        ci.IMAGES.rename("target/first")
    if event == PR:
        assert receipt["source"] == f"{miss['key']} 10"
        pr = dict(run, id=11, event=PR, **OK)
        run.update(OK)
        copies = deepcopy(jobs)
        for copy in copies:
            copy.update(run_id=11, id=copy["id"] + 100)
            copy["steps"][0]["name"] = "CI evidence ${{ github.sha }}"
            for step in copy["steps"][:-1]:
                if step["name"] != "Build and verify the installed emulator":
                    step["conclusion"] = "skipped"
            copy["steps"][-1]["name"] = f"CI source {MERGE} {receipt['source']}"
        api["actions/runs/11"] = pr
        api["actions/runs/11/attempts/1/jobs?per_page=100"] = {"jobs": copies, "total_count": len(copies)}
        assert WORKFLOW.count("CI source ${{ github.sha }} ${{ steps.pair.outputs.source }}") == 3
    else:
        pr = run
    pages = {PR: {"workflow_runs": [pr], "total_count": 1}, "push": page}

    def github(path):
        if path.startswith("actions/workflows/"):
            return pages[path.split("event=")[1].split("&")[0]]
        return api[path]

    monkeypatch.setattr(ci, "api", github)
    sha = "e" * 40
    live.update(state="closed", merged=True, merge_commit_sha=sha)
    api[f"commits/{sha}/pulls"] = [live]
    api[f"git/commits/{sha}"] = dict(deepcopy(commit), sha=sha)
    api["actions/runs/12"] = dict(run, id=12, event="push", head_sha=sha, head_branch="main",
                                   status="in_progress", conclusion=None)
    payload.update(before=BASE, after=sha)
    Path("event").write_text(json.dumps(payload))
    for k, v in dict(GITHUB_RUN_ID="12", GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/main",
                     GITHUB_WORKFLOW_SHA=sha, GITHUB_SHA=sha).items():
        monkeypatch.setenv(k, v)
    for obj, field, wrong in [
        (pr, "conclusion", "failure"), (pr, "run_attempt", 2), (pr, "pull_requests", [{"number": 10}]),
        (run, "conclusion", "cancelled"), (commit["tree"], "sha", "0" * 40),
        (api[f"git/commits/{sha}"], "parents", list(reversed(commit["parents"]))),
        (steps[1], "conclusion", "skipped"), (live, "merged", False),
    ]:
        original, obj[field] = obj[field], wrong
        assert "hit" not in probe() and not ci.IMAGES.exists(), field
        obj[field] = original
    if event == PR:
        target = next(j for j in copies if j["labels"] == [runner])["steps"][-1]
        target["name"] += "0"
        assert "hit" not in probe()
        target["name"] = target["name"][:-1]
    if job == "board":
        damaged = "display.elf"
        assert not probe() and not ci.IMAGES.exists()
        damaged = None
    result = probe()
    assert result == {"hit": "true"} and "/actions/runs/10/job/" in Path("summary").read_text()
    monkeypatch.setenv("GITHUB_RUN_ATTEMPT", "2")
    assert not probe()
    monkeypatch.setattr(ci, "command", lambda *args: (_ for _ in ()).throw(subprocess.TimeoutExpired("gh", 5)))
    monkeypatch.setenv("GITHUB_RUN_ATTEMPT", "1")
    assert not probe()
