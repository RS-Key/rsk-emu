// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

// The site may ship offline firmware. The online fallback is pinned identically.
const API = "https://flash.rskey.dev/api/";
const MAX_FILE = 32 * 1024 * 1024;
const MAX_ARCHIVE = 100 * 1024 * 1024;
const valid = (ok, message) => { if (!ok) throw new Error(message); };

async function bytes(url, limit) {
  const response = await fetch(url, { credentials: "omit", signal: AbortSignal.timeout(60000) });
  valid(response.ok, `Could not load firmware (HTTP ${response.status}).`);
  const reader = response.body.getReader();
  const parts = [];
  let size = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      size += value.byteLength;
      valid(size <= limit, "Download exceeds its allowed size.");
      parts.push(value);
    }
  } finally { await reader.cancel(); }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}

async function json(url) {
  return JSON.parse(new TextDecoder().decode(await bytes(url, 4 * 1024 * 1024)));
}

function file(asset, limit) {
  valid(Number.isSafeInteger(asset?.size) && asset.size > 0 && asset.size <= limit &&
        /^[0-9a-f]{64}$/.test(asset.sha256), "Invalid firmware size or digest.");
  return asset;
}

export async function verify(image, asset) {
  valid(image.byteLength === asset.size, "Wrong firmware length.");
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", image));
  valid(Array.from(hash, (n) => n.toString(16).padStart(2, "0")).join("") === asset.sha256,
        "Firmware checksum mismatch.");
  return image;
}

export async function load({ board, source, ref, local }, unpack) {
  valid(["display", "default", "token2-pico"].includes(board), "Choose a board.");
  if (source === "local") {
    valid(local && local.size > 0 && local.size <= MAX_FILE, "Select a UF2 up to 32 MiB.");
    return { name: local.name, bytes: new Uint8Array(await local.arrayBuffer()), board };
  }
  if (source === "preview") {
    valid(/^\d+:\d+$/.test(ref), "Use a preview run and attempt, for example 12345:1.");
    const id = encodeURIComponent(ref);
    const build = await json(API + "previews/" + id);
    valid(build.id === ref && build.repository === "RS-Key/RS-Key", "Preview ID or repository mismatch.");
    const asset = file(build.assets?.find((a) => a.variant === board), MAX_FILE);
    let data;
    if (build.storage?.format === "tar.zst") {
      const archive = file(build.storage, MAX_ARCHIVE);
      const packed = await verify(await bytes(API + "preview-archives/" + id, archive.size), archive);
      data = unpack(packed, board, asset.size);
    } else {
      valid(Number.isSafeInteger(asset.id), "Invalid preview asset.");
      data = await bytes(API + "preview-assets/" + asset.id, asset.size);
    }
    return { name: `Preview ${ref} · ${build.commitSha.slice(0, 8)}`, bytes: await verify(data, asset), board };
  }
  valid(source === "builtin" || source === "release", "Unknown firmware source.");
  const pinned = (await json("./firmware.json"))[board];
  const bundled = pinned?.bundled === true && (source === "builtin" || pinned.tag === ref);
  let asset;
  if (source === "release" && !bundled) {
    valid(/^v\d+\.\d+\.\d+$/.test(ref), "Enter a release tag such as v0.5.3.");
    const list = await json(API + "releases");
    const release = list.releases.find((r) => r.tag === ref);
    const found = release?.assets?.find((a) => a.name === `rs-key-${ref}-${board}.uf2`);
    valid(found, "No release image for this board and tag.");
    asset = { ...file(found, MAX_FILE), tag: ref };
  } else {
    asset = file(pinned, MAX_FILE);
  }
  const { tag, name, size, id, sha256 } = asset;
  valid(Number.isSafeInteger(id) && name === `rs-key-${tag}-${board}.uf2` &&
        /^v\d+\.\d+\.\d+$/.test(tag), "Invalid release asset.");
  const url = bundled ? "./" + name :
    API + "assets/" + id + "?" + new URLSearchParams({ name, tag, size, sha256 });
  return { name, bytes: await verify(await bytes(url, size), asset), board };
}
