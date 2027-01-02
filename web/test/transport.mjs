// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { basename, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [web, ...files] = process.argv.slice(2);
assert.ok(files.length, "Supply at least one test UF2");
const read = (file) => readFileSync(resolve(web, file));
const wasm = await import(pathToFileURL(resolve(web, "rsk_emu.js")));
await wasm.default({ module_or_path: read("rsk_emu_bg.wasm") });
const random = (n) => crypto.getRandomValues(new Uint8Array(n));
const getInfo = [4];
const select = [0, 0xa4, 4, 0, 6, 0xd2, 0x76, 0, 1, 0x24, 1, 0];


// Denying entropy must leave the virtual key offline before CTAPHID INIT.
const probe = new wasm.Board(read("bootrom.bin"), readFileSync(files[0]), random(32), random(8));
const rng = Object.getOwnPropertyDescriptor(crypto, "getRandomValues");
try {
  Object.defineProperty(crypto, "getRandomValues", {
    configurable: true,
    value() { throw new Error("Web Crypto unavailable"); },
  });
  for (let ms = 0; ms < 15000 && probe.state === wasm.State.Starting;) {
    const elapsed = probe.run(10, 100000);
    assert.ok(elapsed > 0, probe.reason);
    ms += elapsed;
  }
  assert.equal(probe.state, wasm.State.Offline);
  assert.match(probe.reason, /Web Crypto could not start a FIDO channel/);
} finally {
  if (rng) Object.defineProperty(crypto, "getRandomValues", rng);
  else delete crypto.getRandomValues;
  probe.free();
}

for (const path of files) {
  const image = readFileSync(path);
  const name = basename(path);
  const model = name.endsWith("display.uf2") ? "display"
    : name.endsWith("token2-pico.uf2") ? "token2-pico" : "default";
  wasm.check_board(image, model);
  const board = new wasm.Board(read("bootrom.bin"), image, random(32), random(8));
  function run(ready) {
    for (let ms = 0; ms < 15000;) {
      const elapsed = board.run(10, 100000);
      assert.ok(elapsed > 0, board.reason);
      ms += elapsed;
      if (ready(ms)) return;
    }
    assert.fail("USB operation timed out");
  }
  run(() => board.state === wasm.State.Ready);
  assert.ok(board.bcd_device > 0);
  function exchange(card, bytes) {
    board.exchange(card, Uint8Array.from(bytes));
    assert.throws(() => board.exchange(false, Uint8Array.from(getInfo)), /progress/);
    let response;
    run(() => (response = board.response()));
    return response;
  }
  assert.equal(exchange(false, getInfo)[0], 0);
  assert.notEqual(exchange(false, [0xff])[0], 0);
  assert.deepEqual([...exchange(true, select).slice(-2)], [0x90, 0]);
  assert.notDeepEqual([...exchange(true, [0, 0xff, 0, 0]).slice(-2)], [0x90, 0]);
  assert.equal(exchange(false, getInfo)[0], 0);
  if (model !== "display") {
    const call = wasm.Call.create(random(32), "example.com", "Example", random(16), "alex", "Alex",
      new Int32Array([-7]), false, wasm.Verification.Discouraged);
    board.start(call, random(32));
    run(() => board.state === wasm.State.Asking);
    run((ms) => ms >= 500);
    assert.equal(board.outcome(), undefined, "registration needs BOOT");
    board.button(true);
    run((ms) => ms >= 110);
    board.button(false);
    let made;
    run(() => (made = board.outcome()));
    assert.equal(made.verdict, wasm.Verdict.Created, `BOOT failed on ${model} with ${made.status}`);
    console.log(name, "BOOT approved registration");
  }
  console.log(name, board.bcd_device.toString(16), "HID and CCID passed");
  board.free();
}
