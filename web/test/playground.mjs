// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import assert from "node:assert/strict";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { deflateRawSync, inflateRawSync } from "node:zlib";

function packets(board, command) {
  const commands = [];
  for (let p; (p = board.packet()); ) {
    assert.ok(Number.isFinite(p.at) && p.length >= 0);
    assert.ok(p.bytes === undefined || p.bytes instanceof Uint8Array);
    commands.push([p.command, p.status]);
    p.free();
  }
  assert.ok(commands.some(([op, status]) => op === command && status === 0));
}

// Exercise the same generated bindings and authenticator-data parser as the demo worker.
export async function playground(path, wasm, first, restore, rp, user, verify) {
  const { parseAuth } = await import(pathToFileURL(resolve(path, "src/protocol.ts")));
  const { Call, Verdict, Verification } = wasm;
  const random = (size) => crypto.getRandomValues(new Uint8Array(size));
  const salt = random(32);
  const create = Call.create(random(32), rp, "Demo", ...user, new Int32Array([-7]), true, Verification.Required);
  create.prf(salt, random(16));
  create.large_blob("required", new Uint8Array(), 0, random(12));
  const made = first.approve(create, true);
  assert.equal(made.verdict, Verdict.Created);
  assert.ok(made.supported());
  const credential = made.created();
  packets(first.board, 1);

  const second = restore(first);
  const data = new TextEncoder().encode("Playground test");
  let previous;
  for (const op of ["write", "read"]) {
    const hash = random(32);
    const get = Call.get(hash, rp, Verification.Required);
    get.list(credential.id);
    get.prf(salt, random(16));
    const writing = op === "write";
    get.large_blob(op, writing ? deflateRawSync(data) : new Uint8Array(), writing ? data.length : 0, random(12));
    const answer = second.approve(get, true);
    assert.equal(answer.verdict, Verdict.Asserted);
    const assertion = answer.assertion(0);
    await verify(credential, hash, assertion);
    const encrypted = parseAuth(assertion.auth_data).extensions?.get("hmac-secret");
    assert.ok(encrypted instanceof Uint8Array);
    const result = new Uint8Array(salt.length);
    answer.prf(encrypted, result);
    assert.ok(result.some((byte) => byte !== 0));
    if (previous) assert.ok(result.every((byte, i) => byte === previous[i]), "PRF changed");
    previous = result;
    if (writing) {
      assert.equal(answer.written(0), true);
    } else {
      assert.equal(answer.original_size(0), data.length);
      assert.deepEqual(new Uint8Array(inflateRawSync(answer.blob(0))), data);
    }
    packets(second.board, 2);
    second.run(1000);
  }
  console.log("Playground CTAP, PRF, largeBlob and signatures passed");
}
