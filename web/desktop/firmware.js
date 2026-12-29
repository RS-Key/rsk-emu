// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// The same release catalogue and asset endpoint as flash.rskey.dev and the Playground.
const API = "https://rskey.fob.wtf/api/";
const MAX_IMAGE = 32 * 1024 * 1024;

export function latest(manifest, { display, pico }) {
  if (!Array.isArray(manifest?.releases)) throw new Error("Invalid firmware catalogue");
  const variants = display ? ["board-waveshare-touch-lcd", "display"]
    : pico ? ["token2-pico", "board-token2-pico", "default"] : ["board-waveshare-one", "default"];
  // The flasher lists newest first. The emulated panel needs at least v0.4.11.
  for (const row of manifest.releases) {
    if (!row || row.prerelease || !Array.isArray(row.assets)) continue;
    const { tag } = row;
    const version = /^v(\d+)\.(\d+)\.(\d+)$/.exec(tag);
    if (!version) continue;
    const [, major, minor, patch] = version.map(Number);
    if (display && major === 0 && (minor < 4 || (minor === 4 && patch < 11))) continue;
    for (const variant of variants) {
      const name = `rs-key-${tag}-${variant}.uf2`;
      const asset = row.assets.find((a) => a?.name === name);
      if (!asset) continue;
      const { id, size, sha256 } = asset;
      if (!Number.isSafeInteger(id) || id <= 0 || !Number.isInteger(size) || size <= 0 ||
          size > MAX_IMAGE || size % 512 !== 0 || typeof sha256 !== "string" || !/^[a-f0-9]{64}$/.test(sha256)) {
        throw new Error("Invalid firmware metadata for " + name);
      }
      const query = new URLSearchParams({ tag, name, sha256, size: String(size) });
      return { tag, name, size, sha256, url: API + "assets/" + id + "?" + query };
    }
  }
  throw new Error("No compatible stable firmware found");
}

export class Unavailable extends Error {}

async function get(url, signal) {
  const response = await fetch(url, { signal, credentials: "omit", referrerPolicy: "no-referrer" })
    .catch((error) => {
      if (signal.aborted) throw signal.reason;
      throw new Unavailable(error.message);
    });
  if (!response.ok) throw new Unavailable("Firmware service returned " + response.status);
  return response;
}

export async function firmware(board, signal, progress) {
  const catalog = await get(API + "releases", signal);
  const { tag, name, size, sha256, url } = latest(await catalog.json(), board);
  progress(name, 0);
  const response = await get(url, signal);
  if (!response.body) throw new Error("Empty firmware response");
  const reader = response.body.getReader();
  const bytes = new Uint8Array(size);
  let at = 0;
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    if (at + value.length > size) {
      await reader.cancel();
      throw new Error("Wrong firmware size");
    }
    bytes.set(value, at);
    at += value.length;
    progress(name, at / size);
  }
  if (at !== size) throw new Error("Wrong firmware size");
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  if (Array.from(hash, (b) => b.toString(16).padStart(2, "0")).join("") !== sha256) {
    throw new Error("Firmware SHA-256 mismatch");
  }
  signal.throwIfAborted();
  return { name, tag, bytes };
}
