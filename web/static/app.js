// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

// The window owns the canvas. A session number names one worker for its lifetime.
import { profiles } from "./storage.js";
import init, { deliver, mount } from "./emulator.js";

const workers = new Map();
const empty = new Uint8Array();
const display = (id, message, pixels = empty) => deliver(id, JSON.stringify(message), pixels);

async function catalog() {
  try {
    display(0, { type: "catalog", items: await profiles() });
  } catch {
    display(0, { type: "failed", message: "Saved keys are unavailable in this browser." });
  }
}

function start(id, { name, board, keep, source, ref, local, update }) {
  const url = new URL("worker.js", import.meta.url);
  if (keep) url.searchParams.set("store", name);
  const worker = new Worker(url, { type: "module" });
  workers.set(id, worker);
  function close(event) {
    if (workers.get(id) !== worker) return;
    workers.delete(id);
    worker.terminate();
    display(id, event);
  }
  worker.onerror = () => close({ type: "failed", message: "The emulator worker stopped." });
  worker.onmessage = ({ data }) => {
    if (workers.get(id) !== worker) return;
    const { pixels, ...event } = data;
    if (["failed", "crashed", "taken", "stopped"].includes(event.type)) return close(event);
    if (event.type === "ready") {
      worker.postMessage({ type: "open", board, source, ref, local, update });
    }
    if (event.type === "opened" && keep) catalog();
    display(id, event, pixels ? new Uint8Array(pixels) : empty);
  };
}

globalThis.sendToBoard = (id, payload) => {
  const action = JSON.parse(payload);
  if (action.type === "preferences") {
    try { localStorage.setItem("rsk-emu.preferences", action.settings); }
    catch { display(0, { type: "failed", message: "Preferences could not be saved." }); }
    return;
  }
  if (action.type === "start") {
    if (action.source !== "local") return start(id, action);
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".uf2";
    input.oncancel = () => display(id, { type: "stopped" });
    input.onchange = () => start(id, { ...action, local: input.files[0] });
    input.click();
    return;
  }
  workers.get(id)?.postMessage(action);
};

addEventListener("pagehide", () => {
  for (const worker of workers.values()) worker.postMessage({ type: "flush" });
});

const loading = document.querySelector("#loading");
try {
  await init();
  let preferences;
  try { preferences = localStorage.getItem("rsk-emu.preferences"); } catch { /* Optional. */ }
  await mount(document.querySelector("#emulator"), preferences ?? "");
  catalog();
  loading.remove();
} catch (error) {
  loading.textContent = "Could not start RS-Key Emulator. Check WebGL and reload the page.";
  console.error(error);
}
