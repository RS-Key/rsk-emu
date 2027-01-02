# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Exercise the unsigned release gate without network, credentials or hardware."""

from pathlib import Path
import hashlib
import json
import plistlib
import struct
import subprocess
import sys
import tarfile
import zipfile

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging"))
import package
import release
import smoke
sys.path.pop(0)

REVISION = "a" * 40
VERSION = "0.0.0"


def test_mac_seals_the_icon_and_licenses_before_creating_the_disk_image(tmp_path, monkeypatch):
    binary = tmp_path / "rsk-emu"
    binary.write_bytes(b"unsigned")
    (tmp_path / "licenses").mkdir()
    (tmp_path / "licenses" / "NOTICE").write_bytes(b"notice")
    monkeypatch.setattr(subprocess, "check_output", lambda *a, **k: "app:\n /usr/lib/libSystem.B.dylib")
    calls = []

    def run(args, *, check):
        assert check
        calls.append(args[0])
        app = tmp_path / "disk" / "RS-Key Emulator.app"
        contents = app / "Contents"
        meta = plistlib.loads((contents / "Info.plist").read_bytes())
        assert meta["CFBundleIdentifier"] == "org.rs-key.emulator"
        assert (contents / "Resources" / meta["CFBundleIconFile"]).read_bytes()[:4] == b"icns"
        assert (contents / "Resources/licenses/NOTICE").read_bytes() == b"notice"
        if args[0] == "codesign":
            assert args[-1] == app
            if "--sign" in args:
                (contents / "MacOS/rsk-emu").write_bytes(b"sealed")
            else:
                assert {"--verify", "--strict"} <= set(args)

    monkeypatch.setattr(subprocess, "run", run)
    info = {"version": VERSION, "sha256": {"binary": package.digest(binary)}}
    package.mac(tmp_path, [binary], {"dmg": tmp_path / "package.dmg"}, info)
    assert calls == ["codesign", "codesign", "hdiutil"]
    assert info["sha256"]["binary"] == hashlib.sha256(b"sealed").hexdigest()
    assert binary.read_bytes() == b"unsigned"


def info(host):
    data = {"version": VERSION, "revision": REVISION, "host": host, "profile": "release",
            "button_features": [], "display_features": ["display"], "rustc": "test",
            "firmware_revision": package.pinned_revisions()[0], "picoem": package.pinned_revisions()[1], "crates": [["rsk-fido", "0.1.0"]],
            "sha256": {name: str(i) * 64 for i, name in enumerate(
                ("button", "display", "bootrom", "binary", "source", "worker"))}}
    if "windows" in host:
        data["sha256"]["launcher"] = hashlib.sha256(b"launcher").hexdigest()
    return data


def test_windows_shortcut_opens_the_gui_and_both_shell_entries_have_an_icon():
    from xml.etree import ElementTree

    doc = ElementTree.parse(package.HERE / "windows.wxs")
    shortcut = doc.find(".//{*}Shortcut")
    assert shortcut.get("Target") == "[INSTALLDIR]RS-Key Emulator.exe"
    icon = doc.find(".//{*}Icon")
    assert icon.get("SourceFile").endswith("rsk-emu.ico")
    assert shortcut.get("Icon") == icon.get("Id")
    assert doc.find(".//{*}Property[@Id='ARPPRODUCTICON']").get("Value") == icon.get("Id")
    files = {f.get("Source").split("\\")[-1] for f in doc.findall(".//{*}File")}
    assert {"RS-Key Emulator.exe", "rsk-emu.exe"} <= files


def test_shell_icon_has_native_sizes_for_common_windows_scaling_factors():
    icon = (package.HERE / "rsk-emu.ico").read_bytes()
    reserved, kind, count = struct.unpack_from("<HHH", icon)
    assert (reserved, kind) == (0, 1)
    sizes = set()
    for i in range(count):
        x, y, depth, length, offset = struct.unpack_from("<BB4xHII", icon, 6 + 16 * i)
        assert x == y and depth == 32
        png = icon[offset:offset + length]
        assert png[:8] == b"\x89PNG\r\n\x1a\n" and len(png) == length
        assert struct.unpack_from(">II", png, 16) == (x or 256, y or 256)
        sizes.add(x or 256)
    assert {16, 20, 24, 32, 40, 48, 64, 96, 128, 256} <= sizes


def test_local_windows_package_keeps_the_cli_and_optional_gui_together(tmp_path):
    helper = package.HERE.parent / "scripts" / "package_windows.py"
    cli = tmp_path / "rsk-emu.exe"
    cli.write_bytes(b"cli")
    for gui in [False, True]:
        if gui:
            (tmp_path / "rsk-emu-gui.exe").write_bytes(b"gui")
        dest = tmp_path / str(gui)
        subprocess.run([sys.executable, helper, tmp_path, dest], check=True)
        assert (dest / cli.name).read_bytes() == b"cli"
        launcher = dest / "RS-Key Emulator.exe"
        assert launcher.exists() == gui
        if gui:
            assert launcher.read_bytes() == b"gui"


@pytest.mark.parametrize("change", ["absent", "altered", "duplicate"])
def test_windows_assembly_requires_the_recorded_launcher(artifacts, tmp_path, change):
    path = next(artifacts.glob("*.zip"))
    name = "RS-Key Emulator.exe"
    with zipfile.ZipFile(path) as archive:
        entries = [(p, archive.read(p)) for p in archive.namelist() if p != name]
    with zipfile.ZipFile(path, "w") as archive:
        for item, data in entries:
            archive.writestr(item, data)
        if change == "altered":
            archive.writestr(name, b"wrong launcher")
        if change == "duplicate":
            archive.writestr(name, b"launcher")
            with pytest.warns(UserWarning, match="Duplicate name"):
                archive.writestr(name, b"launcher")
    (artifacts / release.RECORD).unlink()
    release.record(artifacts, VERSION, REVISION)
    with pytest.raises(ValueError, match="RS-Key Emulator.exe"):
        release.assemble([artifacts], tmp_path / "dist", VERSION, REVISION)


@pytest.fixture
def artifacts(tmp_path):
    root = tmp_path / "inputs"
    root.mkdir()
    for name in release.expected(VERSION):
        (root / name).write_bytes(b"test")
    for host, platform in package.TARGETS.items():
        data = info(host)
        exe = tmp_path / "exe"
        exe.write_bytes(host.encode() + data["sha256"]["source"].encode() + data["sha256"]["worker"].encode())
        notices = {f"licenses/{name}": name.encode() for name in package.LICENSES}
        data["licenses"] = {name: hashlib.sha256(value).hexdigest() for name, value in notices.items()}
        data["sha256"]["binary"] = package.digest(exe)
        (root / f"rsk-emu-v{VERSION}-{platform}.cdx.json").write_text(json.dumps(package.sbom(data)))
        names = package.package_names(VERSION, platform)
        if "zip" in names:
            with zipfile.ZipFile(root / names["zip"], "w") as archive:
                archive.write(exe, "rsk-emu.exe")
                archive.writestr("RS-Key Emulator.exe", b"launcher")
                for name, notice in notices.items():
                    archive.writestr(name, notice)
        if "tar" in names:
            with tarfile.open(root / names["tar"], "w:gz") as archive:
                archive.add(exe, "rsk-emu")
                for name, notice in notices.items():
                    path = tmp_path / name
                    path.parent.mkdir(exist_ok=True)
                    path.write_bytes(notice)
                    archive.add(path, name)
    release.record(root, VERSION, REVISION)
    return root


def test_assembly_never_publishes_or_overwrites(artifacts, tmp_path):
    out = tmp_path / "dist"
    release.assemble([artifacts], out, VERSION, REVISION)
    assert len((out / "SHA256SUMS").read_text().splitlines()) == len(release.expected(VERSION))
    assert not list(out.glob("*sigstore*"))
    with pytest.raises(FileExistsError):
        release.assemble([artifacts], out, VERSION, REVISION)
    with pytest.raises(ValueError, match="duplicate"):
        release.index([artifacts, artifacts], VERSION, REVISION)
    with pytest.raises(ValueError, match="unexpected or missing"):
        release.index([artifacts], "0.0.1", REVISION)
    with pytest.raises(ValueError, match="revision in build record"):
        release.index([artifacts], VERSION, "b" * 40)
    assert not (out / release.RECORD).exists()
    (artifacts / release.RECORD).unlink()
    with pytest.raises(ValueError, match="missing build record"):
        release.assemble([artifacts], tmp_path / "second", VERSION, REVISION)


@pytest.mark.parametrize("failure", ["omitted", "revision", "binary", "extra", "images"])
def test_failed_platform_stops_the_whole_set(artifacts, tmp_path, failure):
    bom = next(artifacts.glob("*windows*.cdx.json"))
    data = json.loads(bom.read_bytes())
    if failure == "omitted":
        next(artifacts.glob("*.msi")).unlink()
    elif failure == "revision":
        data["metadata"]["component"]["properties"][0]["value"] = "b" * 40
    elif failure == "images":
        data["components"][-1]["version"] = "c" * 40
    elif failure == "extra":
        (artifacts / "user-file").write_bytes(b"extra")
    else:
        data["metadata"]["component"]["hashes"][0]["content"] = "0" * 64
    bom.write_text(json.dumps(data))
    if failure in ("revision", "binary", "images"):
        (artifacts / release.RECORD).unlink()
        release.record(artifacts, VERSION, REVISION)
    with pytest.raises(ValueError):
        release.assemble([artifacts], tmp_path / "dist", VERSION, REVISION)
    assert not (tmp_path / "dist").exists()


@pytest.mark.parametrize("suffix", [".dmg", ".msi", ".deb", ".rpm", ".pkg.tar.zst"])
def test_changed_job_output_is_refused_before_assembly(artifacts, tmp_path, suffix):
    next(artifacts.glob("*" + suffix)).write_bytes(b"other build")
    with pytest.raises(ValueError, match="build record"):
        release.assemble([artifacts], tmp_path / "dist", VERSION, REVISION)
    assert not (tmp_path / "dist").exists()


@pytest.mark.parametrize("part", ["worker", "source", "license"])
def test_inventory_must_describe_the_actual_archive(artifacts, tmp_path, part):
    bom = next(artifacts.glob("*windows*.cdx.json"))
    data = json.loads(bom.read_bytes())
    if part == "license":
        notice = next(row for row in data["components"] if row["type"] == "file")
        notice["hashes"][0]["content"] = "e" * 64
    else:
        props = data["metadata"]["component"]["properties"]
        next(row for row in props if row["name"] == f"rs-key:{part}_sha256")["value"] = "e" * 64
    bom.write_text(json.dumps(data))
    (artifacts / release.RECORD).unlink()
    release.record(artifacts, VERSION, REVISION)
    with pytest.raises(ValueError, match="differs from SBOM"):
        release.assemble([artifacts], tmp_path / "dist", VERSION, REVISION)
    assert not (tmp_path / "dist").exists()


@pytest.mark.parametrize("part", ["worker_hash", "source_hash", "bundled_revision", "NOTICE"])
def test_installed_contents_match_platform_inventory(artifacts, tmp_path, part):
    platform = "windows-x64"
    bom = json.loads(next(artifacts.glob("*windows*.cdx.json")).read_bytes())
    with zipfile.ZipFile(artifacts / package.package_names(VERSION, platform)["zip"]) as archive:
        archive.extractall(tmp_path)
    exe = tmp_path / "rsk-emu.exe"
    licenses = tmp_path / "licenses"
    record = info("x86_64-pc-windows-msvc")
    doctor = {"version": VERSION, "emulator_revision": REVISION, "bundled_revision": record["firmware_revision"],
              "source_hash": record["sha256"]["source"], "worker_hash": record["sha256"]["worker"]}
    smoke.check_inventory(exe, doctor, bom, licenses)
    if part == "NOTICE":
        (licenses / part).write_bytes(b"changed")
    else:
        doctor[part] = "0" * len(doctor[part])
    with pytest.raises(ValueError, match="differs from SBOM"):
        smoke.check_inventory(exe, doctor, bom, licenses)


def test_refuse_automatically_confirmed_firmware():
    data = info(next(iter(package.TARGETS)))
    data["button_features"] = ["no-touch"]
    with pytest.raises(ValueError, match="configuration"):
        package.validate(data, VERSION, REVISION)


def test_comparison_checks_executable_digest_even_when_installer_changes(artifacts, tmp_path):
    a, b = tmp_path / "first", tmp_path / "second"
    for folder in (a, b):
        folder.mkdir()
        for file in artifacts.glob("*windows-x64*"):
            (folder / file.name).write_bytes(file.read_bytes())
    next(b.glob("*.msi")).write_bytes(b"new package code")
    release.compare(a, b, VERSION, REVISION)
    with pytest.raises(ValueError, match="wrong build"):
        release.compare(a, b, VERSION, "b" * 40)
    sbom = next(b.glob("*.cdx.json"))
    changed = json.loads(sbom.read_bytes())
    changed["metadata"]["component"]["hashes"][0]["content"] = "0" * 64
    sbom.write_text(json.dumps(changed))
    with pytest.raises(ValueError, match="non-reproducible"):
        release.compare(a, b, VERSION, REVISION)


def test_verification_pins_the_tag_repository_and_workflow(artifacts, tmp_path, monkeypatch):
    folder = tmp_path / "dist"
    release.assemble([artifacts], folder, VERSION, REVISION)
    file = next(folder.glob("*.deb"))
    with pytest.raises(ValueError, match="missing release evidence"):
        release.verify_download(file, VERSION, REVISION)
    for name in ("SHA256SUMS.sigstore.json", "rsk-emu-v0.0.0.intoto.jsonl"):
        (folder / name).write_bytes(b"fixture")
    calls = []

    def command(args, *, check):
        assert check
        calls.append(args)

    monkeypatch.setattr(subprocess, "run", command)
    release.verify_download(file, VERSION, REVISION)
    cosign, gh = calls
    assert "https://github.com/RS-Key/rsk-emu/.github/workflows/release-build.yml@refs/tags/v0.0.0" in cosign
    for args in calls:
        assert "RS-Key/rsk-emu" in args and "refs/tags/v0.0.0" in args
    assert gh[gh.index("--source-digest") + 1] == REVISION
    assert gh[gh.index("--signer-workflow") + 1] == release.WORKFLOW
    file.write_bytes(b"changed")
    with pytest.raises(ValueError, match="signed checksums"):
        release.verify_download(file, VERSION, REVISION)
    assert len(calls) == 3


def test_release_requires_provenance_for_all_packages(artifacts, tmp_path, monkeypatch):
    folder = tmp_path / "dist"
    release.assemble([artifacts], folder, VERSION, REVISION)
    with pytest.raises(ValueError, match="incomplete"):
        release.verify_set(folder, VERSION, REVISION)
    for name in ("SHA256SUMS.sigstore.json", "rsk-emu-v0.0.0.intoto.jsonl"):
        (folder / name).write_bytes(b"fixture")
    subjects = []

    def command(args, *, check):
        assert check
        if args[0] == "gh":
            subjects.append(args[3].name)

    monkeypatch.setattr(subprocess, "run", command)
    release.verify_set(folder, VERSION, REVISION)
    assert sorted(subjects) == sorted(release.expected(VERSION))
    assert len(subjects) == 14
    with pytest.raises(ValueError, match="version"):
        release.verify_download(next(folder.glob("*.msi")), "0.0.1", REVISION)
    sums = folder / "SHA256SUMS"
    sums.write_bytes(sums.read_bytes() * 2)
    with pytest.raises(ValueError, match="duplicate"):
        release.verify_set(folder, VERSION, REVISION)


@pytest.mark.parametrize("change", ["sums", "package", "extra", "revision", "digest"])
def test_signer_accepts_only_the_checked_job_output(artifacts, tmp_path, change):
    folder = tmp_path / "dist"
    release.assemble([artifacts], folder, VERSION, REVISION)
    sums = folder / "SHA256SUMS"
    expected = package.digest(sums)
    release.check_candidate(folder, VERSION, REVISION, expected)
    revision = REVISION
    if change == "sums":
        sums.write_bytes(sums.read_bytes()[1:])
    elif change == "package":
        next(folder.glob("*.msi")).write_bytes(b"other")
    elif change == "extra":
        (folder / "arch.sig").touch()
    elif change == "revision":
        revision = "f" * 40
    else:
        expected = "c" * 64
    with pytest.raises(ValueError):
        release.check_candidate(folder, VERSION, revision, expected)


@pytest.mark.parametrize("reason", ["wrong signer", "wrong repository", "wrong tag", "wrong revision"])
def test_failed_signature_or_provenance_stops_verification(artifacts, tmp_path, monkeypatch, reason):
    folder = tmp_path / "dist"
    release.assemble([artifacts], folder, VERSION, REVISION)
    for name in ("SHA256SUMS.sigstore.json", "rsk-emu-v0.0.0.intoto.jsonl"):
        (folder / name).write_bytes(b"fixture")
    flags = {
        "wrong signer": ("cosign", "--certificate-identity"),
        "wrong repository": ("cosign", "--certificate-github-workflow-repository"),
        "wrong tag": ("gh", "--source-ref"),
        "wrong revision": ("gh", "--source-digest"),
    }
    tool, flag = flags[reason]

    def reject(args, *, check):
        if args[0] == tool and flag in args and check:
            raise subprocess.CalledProcessError(1, args)

    monkeypatch.setattr(subprocess, "run", reject)
    with pytest.raises(subprocess.CalledProcessError) as error:
        release.verify_set(folder, VERSION, REVISION)
    assert error.value.cmd[0] == tool


def test_changed_firmware_pin_is_refused_for_every_host():
    for host in package.TARGETS:
        record = info(host)
        assert package.validate(record, VERSION, REVISION) == package.TARGETS[host]
        record["firmware_revision"] = "0" * 40
        with pytest.raises(ValueError, match="firmware"):
            package.validate(record, VERSION, REVISION)


def test_application_notes_can_ship_independently(tmp_path, monkeypatch):
    monkeypatch.setattr(release, "ROOT", tmp_path)
    log = tmp_path / "CHANGELOG.md"
    body = "### Emulator\n\nFix USB import.\n"
    log.write_text(f"## [1.2.3]\n{body}\n## [1.2.2]\nEarlier changes.\n")
    assert release.notes("1.2.3") == body
    with pytest.raises(ValueError, match="missing"):
        release.notes("1.2.4")
    log.write_text("## [1.2.3]\n### Firmware\n\nUnchanged.\n")
    with pytest.raises(ValueError, match="Emulator"):
        release.notes("1.2.3")


@pytest.mark.parametrize("runner", ["Linux", "macOS", "Windows"])
def test_both_release_links_use_the_same_toolchain(tmp_path, runner):
    import os

    if os.name == "nt":
        pytest.skip("the workflow uses Bash on a Linux runner")
    root = Path(__file__).resolve().parents[1]
    workflow = (root / ".github/workflows/release-packages.yml").read_text()
    step = workflow.split("- name: Build and verify a second clean link", 1)[1]
    block = step.split("run: |", 1)[1].split("python packaging/release.py", 1)[0]
    (tmp_path / "packaging").symlink_to(root / "packaging", target_is_directory=True)
    env = dict(os.environ, RUNNER_OS=runner, RUSTUP_TOOLCHAIN="1.99.1",
               RSK_RELEASE_VERSION=VERSION, GITHUB_SHA=REVISION)
    tools = r"""
        rustup() { :; }
        rustc() { echo aarch64-unknown-linux-gnu; }
        git() { echo 1700000000; }
        python() { :; }
        cargo() {
          if [[ $1 == emu ]]; then
            echo "system $*"
            mkdir -p target/rsk-emu/host
          fi
        }
        docker() {
          if [[ $1 == build ]]; then
            grep -q '^FROM rust:1\.99\.1-slim-bookworm@sha256:' || return 1
            echo bookworm
          else
            echo "$*"
            mkdir -p target/rsk-emu/host
          fi
        }
    """
    lines = subprocess.check_output(["bash", "-eu", "-c", tools + block],
                                    env=env, cwd=tmp_path, text=True).splitlines()
    assert len(lines) == 2 and lines[0] == lines[1]
    if runner == "Linux":
        assert lines[0].endswith("bookworm cargo emu host")
        assert "--network none" in lines[0]
    else:
        assert lines[0] == "system emu host"


def test_every_producer_pins_its_inventory_separately(tmp_path):
    import hashlib
    import os

    if os.name == "nt":
        pytest.skip("the release inventory runs on Linux")
    workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/release-packages.yml").read_text()
    step = workflow.split("- name: Verify build records", 1)[1].split("- name:", 1)[0]
    block = step.split("run: |", 1)[1]
    producers = {"LINUX_X64": "packages-ubuntu-24.04",
                 "LINUX_ARM64": "packages-ubuntu-24.04-arm", "MACOS_ARM64": "packages-macos-15",
                 "WINDOWS_X64": "packages-windows-2022"}
    env = dict(os.environ, GITHUB_RUN_ATTEMPT="2")
    for key, name in producers.items():
        record = tmp_path / "inputs" / (name + "-2") / "build-record.json"
        record.parent.mkdir(parents=True)
        record.write_text(name)
        env[key] = hashlib.sha256(record.read_bytes()).hexdigest()

    def verify(values):
        return subprocess.run(["bash", "-eu", "-c", block], cwd=tmp_path, env=values,
                              capture_output=True, text=True)

    valid = verify(env)
    assert valid.returncode == 0, valid.stderr
    for key, name in producers.items():
        current = tmp_path / "inputs" / (name + "-2")
        previous = current.with_name(name + "-1")
        current.rename(previous)
        mixed = verify(env)
        assert mixed.returncode != 0
        assert name + "-2/build-record.json" in mixed.stderr
        previous.rename(current)
        changed = verify({**env, key: "f" * 64})
        assert changed.returncode != 0
        assert name + "-2/build-record.json: FAILED" in changed.stdout
        assert verify({**env, key: ""}).returncode != 0
