// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import init, { Board, Native, State, flash_size, sector_size } from "./rsk_emu.js";
import { advance, paint, resetClock } from "./clock.js";
import { copy, request } from "./ceremony.js";
import { holdBoard } from "./storage.js";
import { firmware, Unavailable } from "./firmware.js";
import { library } from "./library.js";

const random = (length) => crypto.getRandomValues(new Uint8Array(length));
const post = (type, fields = {}, transfer = []) => postMessage({ type, ...fields }, transfer);
let db, rom, board, key, name, current, previous;
let session = 0;
let dirty = false;
let lastSave = 0;
let saving;

function capture() {
  if (!key.image) {
    key.flash = board.flash();
  } else {
    for (const index of board.take_dirty()) {
      key.flash.set(board.sector(index), index * sector_size());
      dirty = true;
    }
    const fuses = board.burned();
    if (fuses) {
      key.fuses = fuses;
      dirty = true;
    }
  }
}

async function flush() {
  if (saving) await saving;
  if (!board) return;
  if (key.image) capture();
  if (!dirty) return;
  if (!key.image) capture();
  dirty = false;
  lastSave = performance.now();
  if (!key.keep) return;
  saving = db.write(name, key);
  try {
    await saving;
  } catch (error) {
    dirty = true;
    throw error;
  } finally {
    saving = null;
  }
}

async function activate(nextName, next, create, launch = true) {
  // Older library records only carried an image for a display board.
  next.display ??= !!next.image;
  const candidate = next.image
    ? new Board(rom, next.image.bytes, random(32), next.serial, next.flash, next.fuses)
    : new Native(random(48), next.serial, next.flash);
  try {
    if (next.image) {
      next.flash ??= new Uint8Array(flash_size()).fill(0xff);
      next.fuses = candidate.fuses();
    } else {
      next.flash = candidate.flash();
    }
    if (create && next.keep) await db.add(nextName, next);
    if (!launch) {
      candidate.free();
      return;
    }
  } catch (error) {
    candidate.free();
    throw error;
  }
  board?.free();
  board = candidate;
  key = next;
  name = nextName;
  session++;
  previous = null;
  resetClock();
  dirty = false;
  post("opened", { name, session, keep: key.keep, display: key.display, pico: !!key.pico, source: key.image?.name, revision: key.image?.tag });
}

function tick() {
  if (!board) return;
  const now = performance.now();
  if (key.image) {
    advance(board, now);
    if (key.display) paint(board, now, post);
    capture();
  }
  if (current) {
    for (let p; (p = board.packet()); p.free()) {
      post("packet", { command: p.command, status: p.status, length: p.length });
    }
  }
  const state = board.state;
  if (previous !== state) {
    previous = state;
    post("state", { state: State[state], reason: board.reason });
  }
  if (current) {
    const outcome = board.outcome();
    if (outcome) {
      const call = current;
      current = null;
      const result = copy(outcome, call);
      outcome.free();
      dirty = true;
      flush().then(() => post("outcome", { id: call.id, result }),
        (error) => post("outcome", { id: call.id, result: { lost: error.message } }));
    }
  }
  if (dirty && !saving && now - lastSave > 500) flush().catch(warn);
}

function warn(error) {
  post("warning", { message: error.message ?? String(error) });
}

let loading;
async function automatic(display, pico) {
  loading = new AbortController();
  const { signal } = loading;
  const timeout = AbortSignal.timeout(20000);
  const request = AbortSignal.any([signal, timeout]);
  post("loading");
  try {
    let last = 0;
    const image = await firmware({ display, pico }, request, (name, part) => {
      const now = performance.now();
      if (part > 0 && part < 1 && now - last < 60) return;
      last = now;
      post("loading", { name, part });
    });
    return { image };
  } catch (error) {
    if (!(error instanceof Unavailable) && error.name !== "TimeoutError") throw error;
    if (!display) return { warning: "Firmware service unavailable. Using built-in Native firmware." };
    const response = await fetch("display.uf2", { signal });
    if (!response.ok) throw new Error("Cannot load firmware. Choose a local display UF2.");
    const bytes = new Uint8Array(await response.arrayBuffer());
    signal.throwIfAborted();
    return { image: { name: "display.uf2", bytes }, warning: "Firmware service unavailable. Using bundled display UF2." };
  } finally {
    loading = undefined;
    post("loaded");
  }
}

async function command({ action, name: target, image, display, native, pico, keep, launch, call, id, x, y, request: token }) {
  switch (action) {
    case "call":
      if (current || !board || board.state !== State.Ready) throw new Error("Key unavailable");
      board.start(request(call), random(32));
      current = call;
      return;
    case "cancel":
      if (current?.id === id) board.cancel();
      return;
    case "deny":
      if (current && token === String(current.id)) board.cancel();
      return;
    case "touch":
      if (!key.display && current && token === String(current.id)) board.approve();
      return;
    case "press": board.press(x, y); return;
    case "release": board.release(); return;
    case "wake": board.button(true); return;
    case "up": board.button(false); return;
    case "flush": return flush();
  }
  if (current) throw new Error("Cancel the request first");
  await flush();
  switch (action) {
    case "new": {
      const selected = image || native ? { image } : await automatic(display, pico);
      await activate(target, { serial: random(8), image: selected.image, display, pico, keep }, true, launch);
      if (selected.warning) warn(selected.warning);
      break;
    }
    case "open":
      await activate(target, await db.read(target), false);
      break;
    case "power-cycle":
      if (key.image) board.power_cycle();
      else await activate(name, key, false);
      break;
    case "delete":
      await db.remove(target);
      break;
    case "stop":
      if (board) {
        board.free();
        board = key = name = null;
        post("stopped", { session: ++session });
      }
      break;
    default: throw new Error("Unknown key command");
  }
  post("list", { keys: await db.list() });
}

async function start() {
  if (!await holdBoard("rsk-emu-desktop")) throw new Error("Library in use in another tab");
  const [response] = await Promise.all([fetch("bootrom.bin"), init()]);
  if (!response.ok) throw new Error("Cannot load RP2350 boot ROM");
  rom = new Uint8Array(await response.arrayBuffer());
  db = await library();
  post("ready", { keys: await db.list() });
  setInterval(() => {
    if (switching || !key?.image) return;
    try {
      tick();
    } catch (error) {
      post("failed", { message: String(error) });
      close();
    }
  }, 4);
}

let switching = false;
let queue = start().catch((error) => post("failed", { message: error.message }));
onmessage = ({ data }) => {
  if (data.action === "abort-load") {
    if (data.session === session) loading?.abort();
    return;
  }
  queue = queue.then(async () => {
    if (data.session !== session) throw new Error("Key changed");
    switching = true;
    try {
      await command(data);
      if (board && !key.image) tick();
    } finally {
      switching = false;
    }
  }).catch((error) => {
    if (error instanceof WebAssembly.RuntimeError) post("failed", { message: "Emulator stopped. Reload the page to reopen the last saved key." });
    else if (data.call) post("outcome", { id: data.call.id, result: { lost: String(error) } });
    else if (error.name !== "AbortError") warn(error);
  });
};
