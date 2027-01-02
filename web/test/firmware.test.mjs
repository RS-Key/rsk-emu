// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { load, verify } from "../static/firmware.js";

function fixture(body) {
  return { size: body.length, sha256: createHash("sha256").update(body).digest("hex") };
}

test("a local file is bounded before reading and never fetched", async (t) => {
  t.mock.method(globalThis, "fetch", () => assert.fail("unexpected download"));
  const board = "display";
  const source = "local";
  await assert.rejects(load({ board, source, local: { size: 33 * 1024 * 1024 } }), /32 MiB/);
  const local = new Blob([new Uint8Array([5, 3])]);
  assert.deepEqual((await load({ board, source, local })).bytes, new Uint8Array([5, 3]));
});

test("verify both the selected asset and its enclosing preview independently", async (t) => {
  const packed = new Uint8Array([1, 2]);
  const image = new Uint8Array([3]);
  const build = { id: "123:2", repository: "RS-Key/RS-Key", commitSha: "0123abcd",
    storage: { format: "tar.zst", ...fixture(packed) }, assets: [{ variant: "default", ...fixture(image) }] };
  t.mock.method(globalThis, "fetch", (url) => {
    assert.ok(url.startsWith("https://flash.rskey.dev/api/"));
    if (url.endsWith("previews/123%3A2")) return Response.json(build);
    assert.ok(url.endsWith("preview-archives/123%3A2"));
    return new Response(packed);
  });
  const spec = { board: "default", source: "preview", ref: "123:2" };
  assert.deepEqual((await load(spec, () => image)).bytes, image);
  await assert.rejects(load({ ...spec, board: "display" }), /Invalid firmware/);
  await assert.rejects(load(spec, () => new Uint8Array([1])), /checksum/);
  build.storage.sha256 = "0".repeat(64);
  await assert.rejects(load(spec, () => assert.fail("unverified archive")), /checksum/);
  build.repository = "other/project";
  await assert.rejects(load(spec), /repository/);
  await assert.rejects(verify(image, fixture(packed)), /length/);
});

test("a release is selected by both board and version", async (t) => {
  const body = new Uint8Array([1,2,3]);
  const tag = "v0.5.3";
  const asset = { id: 8, name: "rs-key-v0.5.3-default.uf2", ...fixture(body) };
  t.mock.method(globalThis, "fetch", (url) => {
    if (url === "./firmware.json") return Response.json({});
    if (url.endsWith("/releases")) return Response.json({ releases: [{ tag, assets: [asset] }] });
    assert.match(url, /\/assets\/8\?/);
    return new Response(body);
  });
  const request = { board: "default", source: "release", ref: tag };
  assert.deepEqual((await load(request)).bytes, body);
  await assert.rejects(load({ ...request, ref:"v0.5.1" }), /No release/);
  await assert.rejects(load({ ...request, board:"token2-pico" }), /No release/);
  asset.size--;
  await assert.rejects(load(request), /exceeds/);
});

test("the bundled release remains selectable before the mirror catches up", async (t) => {
  const image = new Uint8Array([0x42,0x53]);
  const tag = "v0.5.3";
  const name = "rs-key-v0.5.3-display.uf2";
  const asset = { id: 8, name, tag, bundled: true, ...fixture(image) };
  t.mock.method(globalThis, "fetch", (url) => {
    if (url === "./firmware.json") return Response.json({ display: asset });
    if (url === "./" + name) return new Response(image);
    assert.fail("Unexpected network request for a bundled image");
  });
  const request = { board: "display", source: "release", ref: tag };
  assert.deepEqual((await load(request)).bytes, image);
  asset.sha256 = "0".repeat(64);
  await assert.rejects(load(request), /checksum/);
});
