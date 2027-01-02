// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// The board's own thread. It runs short slices, so that a touch or a cancel from
// the page is never more than one slice away.

import init, { Board, Call, State, Verdict, Verification } from "./rsk_emu.js";
import * as wasm from "./rsk_emu.js";
import { load } from "./firmware.js";
import { holdBoard, open } from "./storage.js";

const SLICE_MS = 12;
const STEPS = 2000;
// Time the board may owe after a slow spell; the rest is dropped, not raced.
const DEBT_MS = 100;
const FRAME_MS = 16;
const REPORT_MS = 500;
// Flash is saved once it has been quiet this long, or after this much writing.
const QUIET_MS = 400;
const LATEST_MS = 3000;

let store;
let board;
let rom;
let debt = 0;
let last = 0;
let frameAt = 0;
let report = { at: 0, ran: 0, speed: 1, sent: "" };
const dirty = new Set();
let fuses = null;
let dirtyAt = 0;
let changedAt = 0;
let saving = false;
// Calls wait here until the key is on USB, as a browser waits for one.
const calls = [];
let current = null;
let exchange;
function respond() {
  if (!exchange) return;
  const { id } = exchange;
  try {
    const data = board.response();
    if (!data) return;
    post("response", { id, data: Array.from(data) });
    data.fill(0);
  } catch (error) {
    post("response", { id, message: String(error) });
  }
  exchange = null;
}

const post = (type, data = {}, transfer = []) => postMessage({ type, ...data }, transfer);
const random = (n) => crypto.getRandomValues(new Uint8Array(n));

function fail(error) {
  board = null;
  post("crashed", { message: wasm.last_panic() || String(error?.message ?? error) });
}

function boot(image, kept = {}) {
  // The seed is new on every start: the same one twice would repeat the keys.
  const next = new Board(rom, image, random(32), random(8), kept.flash, kept.fuses);
  unplug("the board was replaced");
  board = next;
  debt = 0;
  last = performance.now();
  report = { at: last, ran: 0, speed: 1, sent: "" };
}

function unplug(why) {
  if (current) settle({ lost: why });
  if (exchange) {
    post("response", { id: exchange.id, message: why });
    exchange = null;
  }
  board?.free();
  board = null;
  dirty.clear();
  fuses = null;
}

function settle(outcome) {
  const { id } = current;
  current = null;
  post("outcome", { id, outcome });
}

function copy(o) {
  switch (o.verdict) {
    case Verdict.Created: {
      const c = o.created();
      return {
        created: {
          id: c.id,
          authData: c.auth_data,
          algorithm: c.algorithm,
          publicKey: c.public_key,
          attestationObject: o.attestation_object(current.attested),
        },
      };
    }
    case Verdict.Asserted:
      return {
        assertions: Array.from({ length: o.count }, (_, i) => {
          const a = o.assertion(i);
          return {
            id: a.credential,
            authData: a.auth_data,
            signature: a.signature,
            user: a.user,
            userName: a.user_name,
          };
        }),
      };
    case Verdict.Status:
      return { status: o.status };
    case Verdict.NoVerification:
      return { noVerification: true };
    case Verdict.TooLarge:
      return { tooLarge: true };
    default:
      return { lost: o.message };
  }
}

function serve() {
  const outcome = board.outcome();
  if (outcome && current) settle(copy(outcome));
  if (current || !calls.length || board.state !== State.Ready) return;
  current = calls.shift();
  const { hash, rpId, credentials, verification } = current;
  const verify = Verification[verification];
  let call;
  if (current.create) {
    const { rpName, user, algorithms, discoverable } = current.create;
    call = Call.create(
      hash,
      rpId,
      rpName,
      user.id,
      user.name,
      user.displayName,
      new Int32Array(algorithms),
      discoverable,
      verify,
    );
  } else {
    call = Call.get(hash, rpId, verify);
  }
  for (const id of credentials) call.list(id);
  board.start(call, random(32));
}

function collect(now) {
  const sectors = board.take_dirty();
  const burned = board.burned();
  if (sectors.length || burned) {
    if (!dirty.size && !fuses) dirtyAt = now;
    changedAt = now;
  }
  for (const index of sectors) dirty.add(index);
  if (burned) fuses = burned;
}

async function settled() {
  while (saving) await new Promise((r) => setTimeout(r, 20));
}

async function save(image) {
  if (saving || !board) return;
  if (!store) { dirty.clear(); fuses = null; return; }
  saving = true;
  const indexes = [...dirty];
  const batch = {
    sectors: indexes.map((index) => [index, board.sector(index)]),
    fuses: board.fuses(),
    image,
  };
  dirty.clear();
  fuses = null;
  try {
    await store.save(batch);
  } catch (error) {
    for (const index of indexes) dirty.add(index);
    dirtyAt = changedAt = performance.now();
    post("unsaved", { message: String(error?.message ?? error) });
  } finally {
    saving = false;
  }
}

function tell(now) {
  const state = State[board.state];
  // A change of state is told at once, but a few milliseconds measure no speed.
  if (now - report.at >= REPORT_MS) {
    report.speed = report.ran / (now - report.at);
    report.at = now;
    report.ran = 0;
  }
  report.sent = board.state;
  post("state", { state, reason: board.reason, speed: report.speed, bcd: board.bcd_device });
}

function slice() {
  let wait = REPORT_MS;
  if (board) {
    try {
      const now = performance.now();
      debt = Math.min(debt + now - last, DEBT_MS);
      last = now;
      while (debt > 0.05 && performance.now() - now < SLICE_MS) {
        const ran = board.run(debt, STEPS);
        if (!ran) break;
        debt -= ran;
        report.ran += ran;
      }
      respond();
      serve();
      collect(now);
      if (now - frameAt >= FRAME_MS) {
        const frame = board.frame();
        frameAt = now;
        if (frame) post("frame", { pixels: frame.buffer }, [frame.buffer]);
      }
      const state = board.state;
      if (now - report.at >= REPORT_MS || state !== report.sent) tell(now);
      if (dirty.size || fuses) {
        if (now - changedAt >= QUIET_MS || now - dirtyAt >= LATEST_MS) save();
      }
      wait = state === State.Dead ? REPORT_MS : debt > 0.05 ? 0 : 4;
    } catch (error) {
      fail(error);
    }
  }
  if (wait) setTimeout(slice, wait);
  else soon.port2.postMessage(null);
}

// A zero timeout is clamped to 4 ms after a few turns; a message is not.
const soon = new MessageChannel();
soon.port1.onmessage = slice;

const handlers = {
  async open(spec) {
    try {
      const kept = await store?.load(wasm.flash_size(), wasm.sector_size()) ?? {};
      const saved = kept.image;
      if (saved && (saved.board ?? "display") !== spec.board) throw new Error("Stored board differs.");
      if (saved && spec.source !== "resume" && !spec.update) throw new Error("Open this key from the library.");
      if (!saved && (spec.source === "resume" || spec.update)) throw new Error("The saved key is missing.");
      const image = spec.source === "resume" ? saved :
        await load(spec, wasm.preview);
      if (spec.source !== "resume") wasm.check_board(image.bytes, spec.board);
      boot(image.bytes, kept);
      if (store && image !== saved) {
        await store.save({ image, sectors: [], fuses: board.fuses() });
      }
      post("opened", { name: image.name });
    } catch (error) {
      post("failed", { message: String(error?.message ?? error) });
    }
  },
  press: ({ x, y }) => board?.press(x, y),
  release: () => board?.release(),
  button({ duration }) {
    const active = board;
    active?.button(true);
    setTimeout(() => { if (active === board) active?.button(false); }, duration);
  },
  async stop() {
    await settled();
    if (board) collect(performance.now());
    await save();
    if (dirty.size || fuses) throw new Error("Save failed. Keep the tab open and retry.");
    unplug("Stopped");
    post("stopped");
  },
  power: () => board?.power_cycle(),
  exchange({ id, apdu, data }) {
    try {
      if (!board || current || exchange || calls.length) throw new Error("Key is busy or stopped.");
      const bytes = Uint8Array.from(data);
      try { board.exchange(apdu, bytes); }
      finally { bytes.fill(0); }
      exchange = { id };
      post("submitted", { id, apdu, length: data.length });
    } catch (error) { post("response", { id, message: String(error) }); }
    finally { data.fill(0); }
  },
  call: ({ call }) => calls.push(call),
  cancel({ id }) {
    const waiting = calls.findIndex((c) => c.id === id);
    if (exchange?.id === id) board?.cancel();
    else if (waiting >= 0) calls.splice(waiting, 1);
    else if (current?.id === id) board?.cancel();
  },
  flush: () => (dirty.size || fuses) && save(),
  async erase() {
    unplug("the board was erased");
    await settled();
    await store?.erase();
    post("erased");
  },
};

async function start() {
  const name = new URL(self.location.href).searchParams.get("store");
  if (name && !(await holdBoard(name))) {
    post("taken");
    return;
  }
  const url = new URL("bootrom.bin", import.meta.url);
  const [response] = await Promise.all([fetch(url), init()]);
  if (!response.ok) throw new Error(`the boot ROM did not load (${response.status})`);
  rom = new Uint8Array(await response.arrayBuffer());
  if (name) store = await open(name);
  post("ready");
  slice();
}

// Messages wait for the start, and for each other: one opens a database.
let queue = start().catch((error) => post("failed", { message: String(error?.message ?? error) }));
onmessage = ({ data }) => {
  queue = queue.then(() => handlers[data.type](data)).catch((error) => {
    if (error instanceof WebAssembly.RuntimeError) fail(error);
    else post("refused", { message: String(error?.message ?? error) });
  });
};
