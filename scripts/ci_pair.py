# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors
"""Verify one upstream dev push and its matching test merge. A miss runs the whole job."""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

REPO = "RS-Key/rsk-emu"
ID = 1514239304
PR = "pull_request"
LINUX = "ubuntu-24.04"
BOARDS = (LINUX, LINUX + "-arm", "macos-15")
PLATFORMS = {"board": BOARDS, "host": (*BOARDS, "windows-2022"), "local": (LINUX,)}
IMAGES = Path("target/rsk-emu/images")
MISS = (KeyError, ValueError, TypeError, IndexError, OSError, subprocess.SubprocessError)


def require(ok):
    if not ok:
        raise ValueError("unverified CI result")


def command(*args):
    return subprocess.check_output(args, timeout=30, text=True, stderr=subprocess.PIPE).strip()


def api(path):
    return json.loads(command("gh", "api", f"repos/{REPO}/{path}"))


def required(job, runner):
    if job == "local":
        return ["Test local firmware and restore pinned sources"]
    if job == "host":
        return ["Test workspace and builder"] + (["Test Linux features"] if runner.startswith("ubuntu") else [])
    checks = ["Build the pinned board images", "Build and verify the installed emulator", "Save verified board images"]
    if runner == LINUX:
        checks.extend(["Test the page and boot an actual UF2", "Check Playground bindings, CTAP trace, PRF and largeBlob",
                       "Compare USB descriptors with local firmware changes and after rollback"])
    return checks


def candidate(env, event):
    require(event["repository"]["id"] == ID)
    if env["GITHUB_EVENT_NAME"] == PR:
        number = event["number"]
        require(event["action"] in ("opened", "synchronize") and env["GITHUB_REF"] == f"refs/pull/{number}/merge")
    else:
        require(env["GITHUB_REF"] == "refs/heads/dev" and not event["forced"] and event["after"] == env["GITHUB_SHA"])
        item, = api("pulls?state=open&head=RS-Key:dev&base=main")
        number = item["number"]
    require(type(number) is int and number > 0)
    live = api(f"pulls/{number}")
    require(live["number"] == number and live["state"] == "open" and not live["merged"])
    base, head, merge = live["base"], live["head"], live["merge_commit_sha"]
    require(base["repo"]["id"] == head["repo"]["id"] == ID and (base["ref"], head["ref"]) == ("main", "dev"))
    if env["GITHUB_EVENT_NAME"] == PR:
        for side in ("base", "head"):
            item = event["pull_request"][side]
            require(item["repo"]["id"] == ID and item["sha"] == live[side]["sha"])
    base, head = base["sha"], head["sha"]
    require(all(re.fullmatch("[0-9a-f]{40}", s) for s in (base, head, merge)))
    current = merge if env["GITHUB_EVENT_NAME"] == PR else head
    require(command("git", "rev-parse", "HEAD") == current == env["GITHUB_SHA"] == env["GITHUB_WORKFLOW_SHA"])
    require(not command("git", "status", "--porcelain", "--untracked-files=no"))
    commit = api(f"git/commits/{merge}")
    require(commit["sha"] == merge and [p["sha"] for p in commit["parents"]] == [base, head])
    require(commit["tree"]["sha"] == command("git", "rev-parse", head + "^{tree}"))
    return number, base, head, merge


def fingerprint(env, job, runner, identity):
    require(runner in PLATFORMS[job] and env["RUNNER_ENVIRONMENT"] == "github-hosted")
    inputs = {k: env[k] for k in ("RUNNER_OS", "RUNNER_ARCH", "ImageOS", "ImageVersion")}
    inputs.update(rustc=command("rustc", "-vV"), cargo=command("cargo", "-V"), python=sys.version)
    if runner.startswith("ubuntu"):
        inputs.update(kernel=command("uname", "-r"), packages=command("dpkg-query", "-W"))
        if job == "host":
            report = json.loads(Path("target/pytest.json").read_text())
            hashes = sorted(item["download_info"]["archive_info"]["hashes"]["sha256"] for item in report["install"])
            require(all(re.fullmatch("[a-f0-9]{64}", digest) for digest in hashes))
            inputs["wheels"] = json.dumps(hashes)
    if job == "board":
        inputs.update({tool: command(tool, "--version") for tool in ("nix", "node", "npm")})
    require(all(inputs.values()))
    print("CI inputs", *(f"{name}={hashlib.sha256(value.encode()).hexdigest()[:12]}" for name, value in inputs.items()))
    return hashlib.sha256(json.dumps([identity, job, runner, inputs]).encode()).hexdigest()


def image_digest(directory):
    digest = hashlib.sha256()
    for name in ("inputs.json", "button.elf", "display.elf"):
        file = directory / name
        require(file.is_file() and not file.is_symlink())
        digest.update(hashlib.sha256(file.read_bytes()).digest())
    return digest.hexdigest()


def restore(run_id, runner, digest):
    IMAGES.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=IMAGES.parent) as tmp:
        folder = Path(tmp) / "images"
        command("gh", "run", "download", str(run_id), "--name", f"boards-{runner}-1", "--dir", str(folder))
        require(image_digest(folder) == digest)
        folder.rename(IMAGES)


def verify_run(run, event, head, workflow, *, current=False):
    require(run["repository"]["id"] == run["head_repository"]["id"] == ID)
    require(run["path"] == ".github/workflows/check.yml" and run["workflow_id"] == workflow)
    require(run["head_sha"] == head and run["head_branch"] == "dev" and run["event"] == event)
    require(run["run_attempt"] == 1 and type(run["id"]) is int)
    # The workflow can still be queued behind a different platform.
    # source() independently requires a completed successful job and steps.
    active = ("in_progress", "pending", "queued") if current else ("in_progress", "queued")
    require(successful(run) or (run["status"] in active and run["conclusion"] is None))


def successful(row):
    return row["status"] == "completed" and row["conclusion"] == "success"


def source(env, event, identity, job, runner, key):
    number, _, head, merge = identity
    other = "push" if env["GITHUB_EVENT_NAME"] == PR else PR
    here = int(env["GITHUB_RUN_ID"])
    current = api(f"actions/runs/{here}")
    require(current["id"] == here and type(current["workflow_id"]) is int)
    verify_run(current, env["GITHUB_EVENT_NAME"], head, current["workflow_id"], current=True)
    page = api(f"actions/workflows/check.yml/runs?event={other}&head_sha={head}&branch=dev")
    require(page["total_count"] == 1)
    run, = page["workflow_runs"]
    verify_run(run, other, head, current["workflow_id"])
    run_id = run["id"]
    require(run_id != here)
    if other == PR:
        pull, = run["pull_requests"]
        require(pull["number"] == number)
    page = api(f"actions/runs/{run_id}/attempts/1/jobs?per_page=100")
    require(len(page["jobs"]) == page["total_count"])
    matrix = [j for j in page["jobs"] if j["name"].split(" (")[0] == job]
    for label in PLATFORMS[job]:
        name = job if job == "local" else f"{job} ({label})"
        cell, = (j for j in matrix if j["name"] == name)
        require(cell["conclusion"] in ("success", None))
    require(len(matrix) == len(PLATFORMS[job]))
    row, = (j for j in matrix if j["labels"] == [runner])
    require(row["name"] == (job if job == "local" else f"{job} ({runner})"))
    require(successful(row) and row["run_id"] == run_id and row["head_sha"] == head)
    require(row["run_attempt"] == 1 and type(row["id"]) is int)
    marker, = (s for s in row["steps"] if s["name"].startswith("CI evidence "))
    expected = f"CI evidence {head if other == 'push' else merge} {key}"
    pattern = expected + (r" ([a-f0-9]{64})" if job == "board" else "")
    match = re.fullmatch(pattern, marker["name"])
    require(successful(marker) and match)
    for name in required(job, runner):
        step, = (s for s in row["steps"] if s["name"] == name)
        require(successful(step) and step["number"] < marker["number"])
    latest = api(f"actions/runs/{run_id}")
    verify_run(latest, other, head, current["workflow_id"])
    require(latest["id"] == run_id and candidate(env, event) == identity)
    if job == "board":
        restore(run_id, runner, match[1])
    return f"https://github.com/{REPO}/actions/runs/{run_id}/job/{row['id']}"


def main():
    env = os.environ
    if (env["GITHUB_REPOSITORY"] != REPO or env["GITHUB_RUN_ATTEMPT"] != "1"
            or env["GITHUB_EVENT_NAME"] not in ("push", PR)):
        return
    try:
        job, runner = env["GITHUB_JOB"], env["PLATFORM"]
        event = json.loads(Path(env["GITHUB_EVENT_PATH"]).read_text())
        identity = candidate(env, event)
        key = fingerprint(env, job, runner, identity)
    except MISS as error:
        print(f"Full check. Cannot establish inputs ({type(error).__name__}).")
        return
    try:
        link = source(env, event, identity, job, runner, key)
    except MISS as error:
        print(f"Full check. No matching execution ({type(error).__name__}).")
        result = f"key={key}"
    else:
        with Path(env["GITHUB_STEP_SUMMARY"]).open("a") as summary:
            print(f"Shared tests passed in [the paired job, attempt 1]({link}).", file=summary)
        result = "hit=true"
    with Path(env["GITHUB_OUTPUT"]).open("a") as output:
        print(f"head={identity[2]}\n{result}", file=output)


if __name__ == "__main__":
    if sys.argv[1:] == ["--digest"]:
        print(image_digest(IMAGES))
    else:
        main()
