// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// Check BOOT on a release or locally built button UF2 through the shipped module.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const dir = resolve(process.argv[2]);
const read = (file) => readFileSync(resolve(dir, file));
const wasm = await import(pathToFileURL(resolve(dir, "rsk_emu.js")));
await wasm.default({ module_or_path: read("rsk_emu_bg.wasm") });
const { Board, Call, State, Verdict, Verification } = wasm;
const random = (length) => crypto.getRandomValues(new Uint8Array(length));
const board = new Board(read("bootrom.bin"), readFileSync(process.argv[3]), random(32), random(8));
function until(done) {
  for (let ms = 0; ms < 20000; ) {
    if (done()) return;
    const ran = board.run(10, 100000);
    assert.ok(ran > 0, board.reason);
    ms += ran;
  }
  assert.fail("Timed out in " + State[board.state] + " " + board.reason);
}
until(() => board.state === State.Ready);
const uv = Verification.Discouraged;
const create = Call.create(random(32), "localhost", "Demo", random(16), "alice", "Alice", new Int32Array([-7]), true, uv);
for (const call of [create, Call.get(random(32), "localhost", uv)]) {
  board.start(call, random(32));
  until(() => board.state === State.Asking);
  assert.equal(board.outcome(), undefined);
  board.approve();
  let result;
  until(() => (result = board.outcome()));
  assert.equal(result.verdict, call === create ? Verdict.Created : Verdict.Asserted, result.message);
  result.free();
}
board.free();
console.log("Button UF2: registered and signed in with BOOT");
