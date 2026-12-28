// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import { accounts, register, signIn } from "./relying-party.js";

const el = (id) => document.getElementById(id);
const dialog = el("demo");
const result = el("result");
let pending;
el("close-demo").onclick = () => dialog.close();

export function demoPending() {
  return !!pending;
}

export function showDemo(status, credentials) {
  if (pending) {
    pending.abort();
    return;
  }
  const available = status?.ready && !status.request;
  const known = accounts();
  const confirm = status?.panel
    ? "Finish setup on the display, then confirm each request there."
    : "Press BOOT on the board for each request.";
  el("demo-key").textContent = available ? status.name : "No key ready";
  el("register").disabled = !available;
  el("signin").disabled = !available || !known.length;
  result.textContent = available ? confirm : "Start a virtual key and wait for it to be ready.";
  el("account").onsubmit = async (e) => {
    e.preventDefault();
    const create = e.submitter === el("register");
    const name = el("name").value.trim();
    if (create && !name) {
      el("name").focus();
      return;
    }
    dialog.close();
    pending = new AbortController();
    const options = { passkey: true, pin: false, signal: pending.signal, credentials };
    try {
      if (create) {
        await register(name, options);
        result.textContent = "Registered " + name + ". Now sign in.";
      } else {
        const account = await signIn(options);
        result.textContent = "Signed in as " + account + ". Signature verified.";
      }
    } catch (error) {
      result.textContent = pending.signal.aborted ? "Request cancelled." : error.message;
    } finally {
      pending = undefined;
      el("signin").disabled = !accounts().length;
      dialog.showModal();
    }
  };
  dialog.showModal();
}
