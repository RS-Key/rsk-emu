// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import assert from "node:assert/strict";
import { test } from "node:test";
import { latest, firmware } from "../desktop/firmware.js";

const bytes = new Uint8Array(512);
const sha256 = Buffer.from(await crypto.subtle.digest("SHA-256", bytes)).toString("hex");
const release = (tag, variants, prerelease = false) => ({
  tag, prerelease, assets: variants.map((variant, id) => ({
    name: "rs-key-" + tag + "-" + variant + ".uf2", size: bytes.length, id: id + 1, sha256,
  })),
});
const releases = [
  release("v1.0.0", ["default", "display"], true),
  release("v0.6.0", ["board-waveshare-one", "token2-pico"]),
  release("v0.5.0", ["default", "display"]),
];
test("choose the latest compatible stable UF2 for each board", () => {
  assert.equal(latest({ releases }, {}).name, "rs-key-v0.6.0-board-waveshare-one.uf2");
  assert.equal(latest({ releases }, { pico: true }).name, "rs-key-v0.6.0-token2-pico.uf2");
  assert.equal(latest({ releases }, { display: true }).name, "rs-key-v0.5.0-display.uf2");
  assert.equal(latest({ releases: releases.slice(2) }, { pico: true }).name, "rs-key-v0.5.0-default.uf2");
  assert.throws(() => latest({ releases: [release("v0.4.10", ["display"])] }, { display: true }), /compatible/);
  assert.throws(() => latest({ releases: [release("v0.7.0-rc.1", ["default"])] }, {}), /compatible/);
});

test("reject malformed metadata before downloading", () => {
  for (const field of [{ size: 33 * 1024 * 1024 }, { size: 0 }, { sha256: "bad" }, { id: "../etc" }]) {
    const row = release("v0.6.0", ["default"]);
    Object.assign(row.assets[0], field);
    assert.throws(() => latest({ releases: [row] }, {}), /Invalid/);
  }
});

test("fetch only the flasher asset and reject short, oversized or damaged images", async (t) => {
  let payload = bytes;
  const fetch = t.mock.method(globalThis, "fetch", async (url) => {
    if (url === "https://rskey.fob.wtf/api/releases") return Response.json({ releases });
    assert.equal(url, "https://rskey.fob.wtf/api/assets/2?tag=v0.5.0&name=rs-key-v0.5.0-display.uf2&sha256=" + sha256 + "&size=512");
    return new Response(payload);
  });
  const load = () => firmware({ display: true }, new AbortController().signal, () => {});
  assert.deepEqual((await load()).bytes, bytes);
  assert.equal(fetch.mock.callCount(), 2);
  payload = bytes.slice(1);
  await assert.rejects(load(), /size/);
  payload = new Uint8Array(513);
  await assert.rejects(load(), /size/);
  payload = bytes.slice();
  payload[2] = 3;
  await assert.rejects(load(), /SHA-256/);
});

test("a cancelled download does not launch a fallback", async (t) => {
  const controller = new AbortController();
  t.mock.method(globalThis, "fetch", async () => {
    controller.abort();
    throw controller.signal.reason;
  });
  await assert.rejects(firmware({}, controller.signal, () => {}), { name: "AbortError" });
});
