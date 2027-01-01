# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors
"""Verify the upstream dev push, PR and merge before sharing a successful job."""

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
MAIN = "refs/heads/main"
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


def check_merge(merge, base, head):
    require(re.fullmatch("[0-9a-f]{40}", merge))
    commit = api(f"git/commits/{merge}")
    require(commit["sha"] == merge and [p["sha"] for p in commit["parents"]] == [base, head])
    require(commit["tree"]["sha"] == command("git", "rev-parse", head + "^{tree}"))


def candidate(env, event):
    require(event["repository"]["id"] == ID)
    merged = env["GITHUB_REF"] == MAIN
    if merged:
        sha = env["GITHUB_SHA"]
        require(env["GITHUB_EVENT_NAME"] == "push" and not event["forced"] and event["after"] == sha)
        number, = (p["number"] for p in api(f"commits/{sha}/pulls") if p["merge_commit_sha"] == sha)
    elif env["GITHUB_EVENT_NAME"] == PR:
        number = event["number"]
        require(event["action"] in ("opened", "synchronize") and env["GITHUB_REF"] == f"refs/pull/{number}/merge")
    else:
        require(env["GITHUB_REF"] == "refs/heads/dev" and not event["forced"] and event["after"] == env["GITHUB_SHA"])
        item, = api("pulls?state=open&head=RS-Key:dev&base=main")
        number = item["number"]
    require(type(number) is int and number > 0)
    live = api(f"pulls/{number}")
    require(live["number"] == number and live["state"] == ("closed" if merged else "open") and live["merged"] == merged)
    base, head, merge = live["base"], live["head"], live["merge_commit_sha"]
    require(base["repo"]["id"] == head["repo"]["id"] == ID and (base["ref"], head["ref"]) == ("main", "dev"))
    if env["GITHUB_EVENT_NAME"] == PR:
        for side in ("base", "head"):
            item = event["pull_request"][side]
            require(item["repo"]["id"] == ID and item["sha"] == live[side]["sha"])
    base, head = base["sha"], head["sha"]
    require(all(re.fullmatch("[0-9a-f]{40}", s) for s in (base, head, merge)))
    if merged:
        require(event["before"] == base)
    current = merge if merged or env["GITHUB_EVENT_NAME"] == PR else head
    require(command("git", "rev-parse", "HEAD") == current == env["GITHUB_SHA"] == env["GITHUB_WORKFLOW_SHA"])
    require(not command("git", "status", "--porcelain", "--untracked-files=no"))
    check_merge(merge, base, head)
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
    return hashlib.sha256(json.dumps([identity[:3], job, runner, inputs]).encode()).hexdigest()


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


def verify_run(run, event, head, workflow, *, current=False, branch="dev"):
    require(run["repository"]["id"] == run["head_repository"]["id"] == ID)
    require(run["path"] == ".github/workflows/check.yml" and run["workflow_id"] == workflow)
    require(run["head_sha"] == head and run["head_branch"] == branch and run["event"] == event)
    require(run["run_attempt"] == 1 and type(run["id"]) is int)
    # The workflow can still be queued behind a different platform.
    # execution() independently requires a completed successful job and steps.
    active = ("in_progress", "pending", "queued") if current else ("in_progress", "queued")
    require(successful(run) or (run["status"] in active and run["conclusion"] is None))


def successful(row):
    return row["status"] == "completed" and row["conclusion"] == "success"


def execution(identity, job, runner, key, workflow, other, merged, origin=None):
    number, base, head, merge = identity
    page = api(f"actions/workflows/check.yml/runs?event={other}&head_sha={head}&branch=dev")
    require(page["total_count"] == 1)
    run, = page["workflow_runs"]
    verify_run(run, other, head, workflow)
    run_id = run["id"]
    if merged:
        require(successful(run) and origin in (None, run_id))
    if other == PR:
        pull, = run["pull_requests"]
        require(pull["number"] == number)
    page = api(f"actions/runs/{run_id}/attempts/1/jobs?per_page=100")
    require(len(page["jobs"]) == page["total_count"])
    matrix = [j for j in page["jobs"] if j["name"].split(" (")[0] == job]
    for label in PLATFORMS[job]:
        name = job if job == "local" else f"{job} ({label})"
        cell, = (j for j in matrix if j["name"] == name)
        require(successful(cell) if merged else cell["conclusion"] in ("success", None))
    require(len(matrix) == len(PLATFORMS[job]))
    row, = (j for j in matrix if j["labels"] == [runner])
    require(row["name"] == (job if job == "local" else f"{job} ({runner})"))
    require(successful(row) and row["run_id"] == run_id and row["head_sha"] == head)
    require(row["run_attempt"] == 1 and type(row["id"]) is int)
    marker, = (s for s in row["steps"] if s["conclusion"] != "skipped"
               and s["name"].startswith(("CI evidence ", "CI source ")))
    require(successful(marker))
    label, kind, tested, digest, *extra = marker["name"].split()
    require(label == "CI" and digest == key)
    if merged and other == PR:
        check_merge(tested, base, head)
    else:
        require(tested == (head if other == "push" else merge))
    shared = kind == "source"
    if shared:
        require(merged and other == PR and len(extra) == 1 and re.fullmatch("[1-9][0-9]*", extra[0]))
    else:
        require(kind == "evidence")
        require(len(extra) == 1 and re.fullmatch("[a-f0-9]{64}", extra[0]) if job == "board" else not extra)
    for name in required(job, runner):
        step, = (s for s in row["steps"] if s["name"] == name)
        skipped = shared and name != "Build and verify the installed emulator"
        require(step["status"] == "completed" and step["number"] < marker["number"])
        require(step["conclusion"] == ("skipped" if skipped else "success"))
    if shared:
        result = execution(identity, job, runner, key, workflow, "push", merged, int(extra[0]))
    else:
        result = run_id, row["id"], extra
    latest = api(f"actions/runs/{run_id}")
    verify_run(latest, other, head, workflow)
    require(latest["id"] == run_id and (not merged or successful(latest)))
    return result


def source(env, event, identity, job, runner, key):
    merged = env["GITHUB_REF"] == MAIN
    other = "push" if env["GITHUB_EVENT_NAME"] == PR else PR
    here = int(env["GITHUB_RUN_ID"])
    current = api(f"actions/runs/{here}")
    require(current["id"] == here and type(current["workflow_id"]) is int)
    verify_run(current, env["GITHUB_EVENT_NAME"], identity[3] if merged else identity[2],
               current["workflow_id"], current=True, branch="main" if merged else "dev")
    run_id, job_id, extra = execution(identity, job, runner, key, current["workflow_id"], other, merged)
    require(run_id != here and candidate(env, event) == identity)
    if job == "board":
        restore(run_id, runner, extra[0])
    return run_id, f"https://github.com/{REPO}/actions/runs/{run_id}/job/{job_id}"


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
        run_id, link = source(env, event, identity, job, runner, key)
    except MISS as error:
        print(f"Full check. No matching execution ({type(error).__name__}).")
        if env["GITHUB_REF"] == MAIN:
            return
        result = f"key={key}"
    else:
        with Path(env["GITHUB_STEP_SUMMARY"]).open("a") as summary:
            print(f"Shared tests passed in [the paired job, attempt 1]({link}).", file=summary)
        result = "hit=true"
        if env["GITHUB_EVENT_NAME"] == PR:
            result += f"\nsource={key} {run_id}"
    with Path(env["GITHUB_OUTPUT"]).open("a") as output:
        if env["GITHUB_REF"] != MAIN:
            print(f"head={identity[2]}", file=output)
        print(result, file=output)


if __name__ == "__main__":
    if sys.argv[1:] == ["--digest"]:
        print(image_digest(IMAGES))
    else:
        main()
