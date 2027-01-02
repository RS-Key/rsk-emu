# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 RS-Key contributors

"""Package a cargo emu build. The Mac app gets a local ad hoc signature."""

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import sys
import shutil
import subprocess
import tarfile
import tempfile
import time
import tomllib
import zipfile

HERE = Path(__file__).resolve().parent
LAUNCHER = "RS-Key Emulator.exe"
LICENSES = ("LICENSE", "LICENSE-AGPL", "LICENSE-APACHE", "LICENSE-MIT", "NOTICE", "bootrom.txt")
TARGETS = {
    "aarch64-apple-darwin": "macos-arm64",
    "x86_64-pc-windows-msvc": "windows-x64",
    "aarch64-unknown-linux-gnu": "linux-aarch64",
    "x86_64-unknown-linux-gnu": "linux-x86_64",
}
VERSION = r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}"


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def pinned_revisions():
    workspace = tomllib.loads((HERE.parent / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    core = workspace["dependencies"]["rp2350-emu"]
    firmware = workspace["dependencies"]["rsk-device"]["rev"]
    if not all(re.fullmatch("[0-9a-f]{40}", rev) for rev in (firmware, core["rev"])):
        raise ValueError("a full firmware and Picoem revision is required")
    return firmware, f"git+{core['git']}?rev={core['rev']}#{core['rev']}"


def validate(info, version, revision):
    if not re.fullmatch(VERSION, version) or info["version"] != version:
        raise ValueError("unexpected version")
    if not re.fullmatch("[0-9a-f]{40}", revision) or info["revision"] != revision:
        raise ValueError("unexpected source revision")
    if (info["button_features"] != [] or info["display_features"] != ["display"]
            or info["profile"] != "release"):
        raise ValueError("unexpected firmware configuration")
    hashes = [info["sha256"][key] for key in ("binary", "button", "display", "bootrom", "source", "worker")]
    if TARGETS[info["host"]] == "windows-x64":
        hashes.append(info["sha256"].get("launcher", ""))
    if len(set(hashes)) != len(hashes) or any(not re.fullmatch("[0-9a-f]{64}", value) for value in hashes):
        raise ValueError("invalid input checksums")
    if (info.get("firmware_revision"), info["picoem"]) != pinned_revisions():
        raise ValueError("unexpected firmware or Picoem revision")
    return TARGETS[info["host"]]


def package_names(version, platform):
    prefix = f"rsk-emu-v{version}-{platform}"
    if platform == "windows-x64":
        return {"zip": prefix + ".zip", "msi": prefix + ".msi"}
    if platform == "macos-arm64":
        return {"dmg": prefix + ".dmg"}
    arch = platform.removeprefix("linux-")
    deb = {"x86_64": "amd64", "aarch64": "arm64"}[arch]
    names = {"tar": prefix + ".tar.gz", "deb": f"rsk-emu_{version}-1_{deb}.deb",
             "rpm": f"rsk-emu-{version}-1.{arch}.rpm"}
    if arch == "x86_64":
        names["archlinux"] = f"rsk-emu-{version}-1-{arch}.pkg.tar.zst"
    return names


def sbom(info):
    def hashes(part):
        return [{"alg": "SHA-256", "content": info["sha256"][part]}]

    parts = [{"type": "library", "name": name, "version": version,
              "purl": f"pkg:cargo/{name}@{version}"} for name, version in info["crates"]]
    parts.extend({"type": "file", "name": name, "hashes": [{"alg": "SHA-256", "content": value}]}
                 for name, value in sorted(info["licenses"].items()))
    if TARGETS[info["host"]] == "windows-x64":
        parts.append({"type": "application", "name": LAUNCHER, "version": info["version"],
                      "hashes": hashes("launcher")})
    properties = [{"name": "rs-key:" + k, "value": info[k]}
                  for k in ("revision", "firmware_revision", "host", "picoem", "rustc")]
    properties.extend({"name": f"rs-key:{part}_sha256", "value": info["sha256"][part]}
                      for part in ("source", "worker"))
    if "linked" in info["sha256"]:
        properties.append({"name": "rs-key:linked_sha256", "value": info["sha256"]["linked"]})
    for part in ("button", "display", "bootrom"):
        version = info["picoem"].split("#")[-1] if part == "bootrom" else info["firmware_revision"]
        parts.append({"type": "firmware", "name": part, "version": version, "hashes": hashes(part)})
    return {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
            "metadata": {"component": {"type": "application", "name": "rsk-emu",
                                       "version": info["version"], "hashes": hashes("binary"),
                                       "properties": properties}},
            "components": parts}


def linux(staging, paths, outputs, info, epoch):
    binary = paths[0]
    if sys.platform == "linux":
        linkage = subprocess.check_output(["readelf", "-l", "-d", "-V", binary], text=True)
        versions = [tuple(map(int, pair)) for pair in re.findall(r"GLIBC_(\d+)\.(\d+)", linkage)]
        if not versions or max(versions) > (2, 36) or "/nix/store/" in linkage:
            raise ValueError("portable Linux binaries require a system loader and glibc <= 2.36")
    with outputs["tar"].open("wb") as target, gzip.GzipFile(
            filename="", mode="wb", fileobj=target, mtime=epoch) as gz:
        with tarfile.open(mode="w", fileobj=gz, format=tarfile.GNU_FORMAT) as tar:
            for path in paths:
                item = tar.gettarinfo(str(path), arcname=str(path.relative_to(staging)))
                item.mtime = epoch
                item.uid = item.gid = 0
                item.uname = item.gname = "root"
                item.mode = 0o755 if path == binary else 0o644
                with path.open("rb") as src:
                    tar.addfile(item, src)
    files = [(binary, "/usr/bin/rsk-emu"),
             (HERE / "rsk-emu-usb", "/usr/libexec/rsk-emu-usb"),
             (HERE / "rsk-emu.sudoers", "/usr/share/rsk-emu/rsk-emu.sudoers"),
             (HERE / "rsk-emu.desktop", "/usr/share/applications/rsk-emu.desktop"),
             (HERE / "rsk-emu.svg", "/usr/share/icons/hicolor/scalable/apps/rsk-emu.svg"),
             (HERE / "rsk-emu.bash", "/usr/share/bash-completion/completions/rsk-emu")]
    files.extend((path, "/usr/share/licenses/rsk-emu/" + path.name) for path in paths[1:])
    arch = info["host"].split("-")[0]
    config = {
        "name": "rsk-emu", "version": info["version"], "release": "1",
        "platform": "linux", "arch": {"x86_64": "amd64", "aarch64": "arm64"}[arch],
        "maintainer": "RS-Key contributors <noreply@github.com>",
        "homepage": "https://github.com/RS-Key/rsk-emu", "license": "AGPL-3.0-only",
        "description": "RS-Key virtual USB authenticator and desktop debugger",
        "contents": [{"src": str(path), "dst": dest, "file_info": {
            "mode": 0o755 if path == binary or path.name == "rsk-emu-usb" else 0o644, "owner": "root", "group": "root",
            "mtime": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(epoch))
        }} for path, dest in files],
        "overrides": {
            "deb": {"depends": ["libc6 (>= 2.36)", "libgcc-s1", "libpcsclite1"],
                    "recommends": ["usbip | linux-tools-generic", "pcscd", "libccid", "acl",
                                   "libxkbcommon0", "libgl1", "libegl1", "libwayland-client0",
                                   "libwayland-cursor0", "libwayland-egl1",
                                   "libx11-6", "libx11-xcb1", "libxcursor1", "libxi6",
                                   "libxrandr2", "libxkbcommon-x11-0"]},
            "rpm": {"depends": ["glibc >= 2.36", "libgcc", "pcsc-lite-libs"],
                    "recommends": ["usbip", "pcsc-lite", "pcsc-lite-ccid", "acl", "libxkbcommon",
                                   "libglvnd-glx", "libglvnd-egl", "libwayland-client",
                                   "libwayland-cursor", "libwayland-egl", "libX11", "libX11-xcb",
                                   "libXcursor", "libXi", "libXrandr", "libxkbcommon-x11"]},
            "archlinux": {"depends": ["glibc>=2.36", "gcc-libs", "pcsclite"],
                          "recommends": ["usbip", "ccid", "acl", "libxkbcommon", "libglvnd",
                                         "wayland", "libx11", "libxcursor", "libxi", "libxrandr",
                                         "libxkbcommon-x11"]},
        },
    }
    spec = staging / "nfpm.json"
    spec.write_text(json.dumps(config), encoding="utf-8")
    for kind, dest in outputs.items():
        if kind != "tar":
            subprocess.run(["nfpm", "package", "--config", spec, "--packager", kind,
                            "--target", dest], check=True, env=dict(os.environ, SOURCE_DATE_EPOCH=str(epoch)))


def windows(staging, paths, outputs, info, epoch):
    with zipfile.ZipFile(outputs["zip"], "w") as archive:
        for path in paths:
            entry = zipfile.ZipInfo(path.relative_to(staging).as_posix(), time.gmtime(epoch)[:6])
            entry.create_system = 0
            archive.writestr(entry, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    subprocess.run(["wix", "build", HERE / "windows.wxs", "-arch", "x64",
                    "-d", "Version=" + info["version"], "-d", f"Input={staging}",
                    "-intermediateFolder", staging / "obj", "-pdbtype", "none",
                    "-o", outputs["msi"]], check=True)


def mac_bundle(root, binary, version):
    linkage = subprocess.check_output(["otool", "-L", binary], text=True)
    for line in linkage.splitlines()[1:]:
        if not line.strip().startswith(("/System/Library/", "/usr/lib/")):
            raise ValueError("external Mac library dependency: " + line)
    app = root / "RS-Key Emulator.app" / "Contents"
    (app / "MacOS").mkdir(parents=True)
    shutil.copyfile(binary, app / "MacOS" / "rsk-emu")
    (app / "MacOS" / "rsk-emu").chmod(0o755)
    shutil.copytree(binary.parent / "licenses", app / "Resources" / "licenses",
                    copy_function=shutil.copyfile)
    icon = "rsk-emu.icns"
    shutil.copyfile(HERE / icon, app / "Resources" / icon)
    meta = dict(CFBundleExecutable="rsk-emu", CFBundleIdentifier="org.rs-key.emulator",
                CFBundleName="RS-Key Emulator", CFBundlePackageType="APPL",
                CFBundleIconFile=icon, CFBundleShortVersionString=version, CFBundleVersion=version,
                NSHighResolutionCapable=True)
    (app / "Info.plist").write_bytes(plistlib.dumps(meta))
    subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none", app.parent], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app.parent], check=True)
    return app / "MacOS" / "rsk-emu"


def mac(staging, paths, outputs, info):
    root = staging / "disk"
    binary = mac_bundle(root, paths[0], info["version"])
    info["sha256"]["linked"] = info["sha256"]["binary"]
    info["sha256"]["binary"] = digest(binary)
    (root / "Applications").symlink_to("/Applications", target_is_directory=True)
    subprocess.run(["hdiutil", "create", "-volname", "RS-Key Emulator", "-fs", "HFS+",
                    "-format", "UDZO", "-srcfolder", root, outputs["dmg"]], check=True)


def package(source, dest, version, revision, epoch):
    info = json.loads((source / "build.json").read_bytes())
    platform = validate(info, version, revision)
    names = package_names(version, platform)
    dest.mkdir(parents=True, exist_ok=True)
    prefix = f"rsk-emu-v{version}-{platform}"
    with tempfile.TemporaryDirectory(dir=dest) as work:
        staging = Path(work)
        executable = "rsk-emu.exe" if platform.startswith("windows") else "rsk-emu"
        paths = [staging / executable] + [staging / "licenses" / file for file in LICENSES]
        (staging / "licenses").mkdir()
        for path in paths:
            src = source / path.relative_to(staging)
            if src.is_symlink() or not src.is_file():
                raise ValueError(f"invalid package input {path.name}")
            shutil.copyfile(src, path)
            path.chmod(0o755 if path == paths[0] else 0o644)
            os.utime(path, (epoch, epoch))
        if digest(paths[0]) != info["sha256"]["binary"]:
            raise ValueError("binary differs from build record")
        info["licenses"] = {p.relative_to(staging).as_posix(): digest(p) for p in paths[1:]}
        if platform == "windows-x64":
            launcher = source / LAUNCHER
            if launcher.is_symlink() or not launcher.is_file():
                raise ValueError(f"invalid package input {LAUNCHER}")
            gui = staging / LAUNCHER
            shutil.copyfile(launcher, gui)
            if digest(gui) != info["sha256"]["launcher"]:
                raise ValueError(f"{LAUNCHER} differs from build record")
            paths.append(gui)
        outputs = {key: staging / name for key, name in names.items()}
        outputs["sbom"] = staging / (prefix + ".cdx.json")
        packages = {key: outputs[key] for key in names}
        if "msi" in packages:
            windows(staging, paths, packages, info, epoch)
        elif "dmg" in packages:
            mac(staging, paths, packages, info)
        else:
            linux(staging, paths, packages, info, epoch)
        outputs["sbom"].write_text(json.dumps(sbom(info), sort_keys=True) + "\n", encoding="utf-8")
        if any((dest / file.name).exists() for file in outputs.values()):
            raise FileExistsError("use a new output directory")
        for file in outputs.values():
            # A Windows rename would keep the build account's private staging ACL.
            with file.open("rb") as src, (dest / file.name).open("xb") as out:
                shutil.copyfileobj(src, out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=Path("target/rsk-emu"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--epoch", type=int, required=True)
    args = parser.parse_args()
    package(args.source.resolve(), args.out.resolve(), args.version, args.revision, args.epoch)
