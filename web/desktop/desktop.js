// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import init, { Browser } from "./rsk_emu.js";
import { demoPending, showDemo } from "./demo.js";
import { install } from "./webauthn.js";

const el = (id) => document.getElementById(id);
const LAST = "rsk-emu-desktop-last";
const SETTINGS = "rsk-emu-desktop-settings";
let gui, worker, credentials, image, status, prompt, started, state = "Stopped";
let session = 0;
let sequence = 0;
let requestSeq;
const pending = new Map();
const send = (data) => worker.postMessage({ ...data, session });

function update(data = {}) {
  gui.update(JSON.stringify({ status, prompt, ...data }));
  el("status").dataset.firmware = status?.build.source ?? "";
  el("status").textContent = [status?.name, state, data.message].filter(Boolean).join(" · ");
}

function event(name, fields = {}) {
  return { event: name, session: status.session, seq: ++sequence, ms: Math.round(performance.now() - started),
    usb: status.usb, waiting: status.waiting, request: status.request, ...fields };
}

function fail(error) {
  worker?.terminate();
  for (const resolve of pending.values()) resolve({ lost: "Emulator stopped" });
  pending.clear();
  el("notice").hidden = false;
  el("notice").textContent = String(error.message ?? error);
}

function receive({ data }) {
  switch (data.type) {
    case "loading": {
      const dialog = el("download");
      if (!data.name) {
        el("progress").removeAttribute("value");
        el("firmware-name").textContent = "Checking flash.rskey.dev…";
        dialog.showModal();
        dialog.onclose = () => send({ action: "abort-load" });
      } else {
        el("firmware-name").textContent = data.name;
        el("progress").value = data.part;
      }
      return;
    }
    case "loaded":
      el("download").onclose = null;
      el("download").close();
      return;
    case "ready":
    case "list": {
      const last = localStorage.getItem(LAST);
      if (data.type === "ready" && data.keys.includes(last)) send({ action: "open", name: last });
      return update({ keys: data.keys.map((name) => ({ id: name, name })) });
    }
    case "opened": {
      if (data.keep) localStorage.setItem(LAST, data.name);
      else localStorage.removeItem(LAST);
      session = data.session;
      started = performance.now();
      sequence = 0;
      requestSeq = undefined;
      state = "Starting";
      prompt = undefined;
      image = undefined;
      status = {
        session: String(session), process: true, name: data.name, panel: data.display, pico: data.pico,
        temporary: !data.keep, device_id: data.keep ? data.name : undefined,
        backend: data.source ? "picoem" : "native",
        transport: "WebAssembly", usb: false, waiting: false, actions: ["stop", "power-cycle"],
        build: { revision: data.revision, source: data.source ?? "builtin", board: data.display ? "display" : "default" },
      };
      return update({ opened: true, event: event("start") });
    }
    case "stopped":
      localStorage.removeItem(LAST);
      session = data.session;
      status = prompt = undefined;
      state = "Stopped";
      return update({ stopped: true });
    case "state": {
      const waiting = data.state === "Asking";
      const ready = waiting || data.state === "Ready";
      const wasWaiting = status.waiting;
      const actions = ["stop", "power-cycle"];
      if (status.panel) actions.push("press", "wake");
      if (waiting && prompt) actions.push(...prompt.actions);
      state = waiting ? "Waiting" : data.state;
      Object.assign(status, { ready, usb: ready, waiting, actions, fault: state === "Dead",
        listening: state === "Offline", bootloader: state === "Bootloader" });
      if (state === "Starting") return update();
      const name = waiting ? "waiting" : wasWaiting ? "prompt-closed" : ready ? "connected" : "disconnected";
      return update({ event: event(name), message: data.reason });
    }
    case "packet": {
      const operation = ({ 1: "MakeCredential", 2: "GetAssertion", 4: "GetInfo",
        6: "ClientPIN", 8: "GetNextAssertion" })[data.command] ?? "CTAP " + data.command;
      const response = data.status !== undefined;
      const row = event(response ? "usb-response" : "usb-request", {
        protocol: status.backend === "picoem" ? "CTAPHID" : "CTAP", applet: "FIDO2", operation, length: data.length,
        ctap_command: data.command, masked: true,
        request_seq: response ? requestSeq : undefined,
        status_code: response ? "0x" + data.status.toString(16).padStart(2, "0") : undefined,
        result: response ? (data.status ? "error" : "ok") : undefined,
      });
      if (!response) requestSeq = row.seq;
      return update({ event: row });
    }
    case "frame": return gui.frame(new Uint8Array(data.pixels));
    case "outcome":
      pending.get(data.id)?.(data.result);
      pending.delete(data.id);
      if (status?.request === String(data.id)) {
        delete status.request;
        delete status.demo;
        prompt = undefined;
      }
      return update();
    case "warning": return update({ message: data.message });
    case "failed": return fail(data);
  }
}

function choose(names) {
  const dialog = el("choose");
  el("choices").replaceChildren(...names.map((name, i) => {
    const item = document.createElement("button");
    item.textContent = name || "Account " + (i + 1);
    item.value = String(i);
    return item;
  }));
  dialog.returnValue = "";
  dialog.showModal();
  return new Promise((resolve) => {
    dialog.onclose = () => resolve(dialog.returnValue === "" ? null : Number(dialog.returnValue));
  });
}

function command(data) {
  if (status?.temporary && (data.action === "open" || (data.action === "new" && data.launch))
      && !confirm("Stop the current temporary key? Its state will be deleted.")) return;
  switch (data.action) {
    case "demo": return showDemo(status, credentials);
    case "settings": return localStorage.setItem(SETTINGS, JSON.stringify(data.prefs));
    case "pick":
      el("file").value = "";
      return el("file").click();
    case "new":
      if (data.display && data.custom) {
        if (!image) throw new Error("Choose the local UF2 again.");
        data.image = image;
      }
      break;
    case "wake": {
      const owner = session;
      setTimeout(() => { if (owner === session) send({ action: "up" }); }, 180);
      break;
    }
  }
  send(data);
}

function mobileInput(canvas) {
  // A mobile viewport can report the host display's scale to ResizeObserver.
  new ResizeObserver(([entry]) => {
    const width = Math.round(entry.contentRect.width * devicePixelRatio);
    const height = Math.round(entry.contentRect.height * devicePixelRatio);
    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
    gui.update("{}");
  }).observe(canvas);

  // WebRunner already owns composition, key events and the caret. Focus its
  // text agent during the tap, before the next animation frame loses activation.
  const agent = document.querySelector("body > input[type=text]");
  if (!agent) return;
  agent.inputMode = "text";
  agent.enterKeyHint = "done";
  agent.autocomplete = "off";
  agent.spellcheck = false;
  agent.setAttribute("autocorrect", "off");
  let start;
  canvas.addEventListener("touchstart", (e) => {
    start = e.touches.length === 1 ? e.touches[0] : null;
  }, true);
  canvas.addEventListener("touchend", (e) => {
    const touch = e.changedTouches[0];
    if (!start || touch.identifier !== start.identifier || e.touches.length) return;
    const distance = Math.hypot(touch.clientX - start.clientX, touch.clientY - start.clientY);
    start = null;
    const rect = canvas.getBoundingClientRect();
    if (distance > 10 || !gui.focus_input_at(touch.clientX - rect.x, touch.clientY - rect.y)) return;
    agent.focus({ preventScroll: true });
    navigator.virtualKeyboard?.show?.();
  }, true);
}

async function start() {
  if (!isSecureContext || !navigator.locks) throw new Error("Open this page over HTTPS or localhost.");
  await init();
  globalThis.rskCommand = (data) => queueMicrotask(() => {
    try { command(JSON.parse(data)); }
    catch (error) { update({ message: error.message }); }
  });
  gui = await Browser.start(el("screen"), localStorage.getItem(SETTINGS) ?? "{}");
  mobileInput(el("screen"));
  worker = new Worker("engine.js", { type: "module" });
  worker.onmessage = receive;
  worker.onerror = fail;
  credentials = install({
    call(call) {
      if (!status?.ready || status.request) throw new DOMException("Key unavailable", "NotAllowedError");
      status.request = String(call.id);
      status.demo = demoPending();
      prompt = { request: status.request, kind: "presence", actions: status.panel ? ["deny"] : ["touch", "deny"] };
      update();
      return new Promise((resolve) => {
        pending.set(call.id, resolve);
        send({ action: "call", call });
      });
    },
    cancel(id) {
      pending.delete(id);
      send({ action: "cancel", id });
    },
  }, choose);
  el("notice").hidden = true;
  el("file").onchange = async () => {
    try {
      const file = el("file").files[0];
      if (!file) return;
      if (file.size > 64 * 1024 * 1024) throw new Error("Choose a display UF2 up to 64 MiB");
      image = { name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
      update({ image: file.name });
    } catch (error) { update({ message: error.message }); }
  };
  document.addEventListener("visibilitychange", () => { if (document.hidden) send({ action: "flush" }); });
}
start().catch(fail);
