// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// The board's own thread. It runs short slices, so that a touch or a cancel from
// the page is never more than one slice away.

import init, { Board, State } from "./rsk_emu.js";
import { advance, paint, resetClock } from "./clock.js";
import { copy, request } from "./ceremony.js";
import * as wasm from "./rsk_emu.js";
import { holdBoard, open } from "./storage.js";

const REPORT_MS = 500;
// Flash is saved once it has been quiet this long, or after this much writing.
const QUIET_MS = 400;
const LATEST_MS = 3000;

let store;
let board;
let rom;
let report = { at: 0, ran: 0, speed: 1, sent: "" };
const dirty = new Set();
let fuses = null;
let dirtyAt = 0;
let changedAt = 0;
let saving = false;
// Calls wait here until the key is on USB, as a browser waits for one.
const calls = [];
let current = null;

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
  report = { at: resetClock(), ran: 0, speed: 1, sent: "" };
}

function unplug(why) {
  if (current) settle({ lost: why });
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

function serve() {
  const outcome = board.outcome();
  if (outcome && current) settle(copy(outcome, current));
  if (current || !calls.length || board.state !== State.Ready) return;
  current = calls.shift();
  board.start(request(current), random(32));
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
  report.sent = state;
  post("state", { state, reason: board.reason, speed: report.speed });
}

function slice() {
  let wait = REPORT_MS;
  if (board) {
    try {
      const now = performance.now();
      const { elapsed, behind } = advance(board, now);
      report.ran += elapsed;
      serve();
      collect(now);
      paint(board, now, post);
      const state = board.state;
      if (now - report.at >= REPORT_MS || state !== report.sent) tell(now);
      if (dirty.size || fuses) {
        if (now - changedAt >= QUIET_MS || now - dirtyAt >= LATEST_MS) save();
      }
      wait = state === State.Dead ? REPORT_MS : behind ? 0 : 4;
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
  async open({ image, name }) {
    // A new image starts over the flash the last one left.
    await settled();
    await save();
    boot(new Uint8Array(image), await store.load(wasm.flash_size(), wasm.sector_size()));
    post("opened", { name });
    await save({ name, bytes: new Uint8Array(image) });
  },
  press: ({ x, y }) => board?.press(x, y),
  release: () => board?.release(),
  button: ({ down }) => board?.button(down),
  power: () => board?.power_cycle(),
  call: ({ call }) => calls.push(call),
  cancel({ id }) {
    const waiting = calls.findIndex((c) => c.id === id);
    if (waiting >= 0) calls.splice(waiting, 1);
    else if (current?.id === id) board?.cancel();
  },
  flush: () => (dirty.size || fuses) && save(),
  async erase() {
    unplug("the board was erased");
    await settled();
    await store.erase();
    post("erased");
  },
};

async function start() {
  if (!(await holdBoard())) {
    post("taken");
    return;
  }
  const url = new URL("bootrom.bin", import.meta.url);
  const [response] = await Promise.all([fetch(url), init()]);
  if (!response.ok) throw new Error(`the boot ROM did not load (${response.status})`);
  rom = new Uint8Array(await response.arrayBuffer());
  store = await open();
  const kept = await store.load(wasm.flash_size(), wasm.sector_size());
  post("ready", { width: wasm.screen_width(), height: wasm.screen_height() });
  if (kept.image) {
    try {
      boot(kept.image.bytes, kept);
      post("opened", { name: kept.image.name });
    } catch (error) {
      post("refused", { message: String(error?.message ?? error) });
    }
  }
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
