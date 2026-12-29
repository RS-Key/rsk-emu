// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// Run against the files that ship in the CI artifact.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const dir = resolve(process.argv[2]);
const load = (name) => import(pathToFileURL(resolve(dir, name)));
const wasm = await load("rsk_emu.js");
await wasm.default({ module_or_path: readFileSync(resolve(dir, "rsk_emu_bg.wasm")) });
const { Browser, Native, State } = wasm;
assert.equal(typeof Browser.start, "function");
const { copy, request } = await load("ceremony.js");
const { install } = await load("webauthn.js");
const { register, signIn } = await load("relying-party.js");
const random = (length) => crypto.getRandomValues(new Uint8Array(length));
const serial = random(8);
let key = new Native(random(48), serial);
let cancel = true;
const site = new Map();
globalThis.localStorage = { getItem: (k) => site.get(k), setItem: (k, v) => site.set(k, v) };
globalThis.location = { hostname: "localhost", origin: "http://localhost:8000" };
Object.defineProperty(globalThis, "navigator", {
  value: { credentials: { create: assert.fail, get: assert.fail } },
});
install({
  call(call) {
    key.start(request(call), random(32));
    assert.equal(key.state, State.Asking);
    assert.equal(key.outcome(), undefined, "a request must wait for BOOT");
    if (cancel) {
      key.cancel();
      key.approve();
      assert.ok(key.outcome().message.includes("restarted"));
      throw new DOMException("Cancelled", "AbortError");
    }
    key.approve();
    const packets = [];
    for (let p; (p = key.packet()); p.free()) packets.push([p.command, p.status]);
    const cmd = call.create ? 1 : 2;
    assert.deepEqual(packets, [[4, undefined], [4, 0], [cmd, undefined], [cmd, 0]]);
    return copy(key.outcome(), call);
  },
  cancel() {},
}, assert.fail);
const options = { passkey: true, pin: false };
await assert.rejects(register("alice", options), { name: "AbortError" });
cancel = false;
await register("alice", options);
const flash = key.flash();
key.free();
key = new Native(random(48), serial, flash);
assert.equal(await signIn(options), "alice");
key.free();
console.log("Native: cancelled, registered, restored and verified the signature");
