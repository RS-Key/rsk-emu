// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

"use strict";
const byId = id => document.getElementById(id);
const show = (id, value) => { byId(id).textContent = value; };
const report = JSON.parse(byId("data").textContent);
const events = report.events ?? [];
const build = report.build ?? {};
const stats = report.stats ?? {};
const pretty = value => JSON.stringify(value, null, 2);
const present = value => value !== null && value !== undefined && value !== "";
const join = values => values.filter(present).join("  ·  ");
const failures = new Set(["restore-failed", "cycle-failed", "cycle-timeout", "connect-failed",
  "disconnect-failed", "backend-failed", "lost"]);
const failed = e => failures.has(e.event);
const first = events.findIndex(failed);
const counts = new Map();
for (const row of events) counts.set(row.event, (counts.get(row.event) ?? 0) + 1);

function describe(e) {
  const operation = join([e.applet, e.operation]) || e.event;
  const cycle = present(e.iteration) ? "Cycle " + e.iteration : "";
  if (e.event === "usb-request") return join([cycle, "→ #" + (e.seq ?? "?"), operation]);
  if (e.event === "usb-response") {
    return join([cycle, "← #" + (e.request_seq ?? "?"), operation, e.status_code, e.result]);
  }
  return join([cycle, e.operation ? e.event : "", operation]);
}

function session() {
  const ended = events.at(-1)?.event;
  const partial = report.complete !== true || events.length === 0;
  const cut = report.truncated || report.omitted > 0;
  const state = byId("state");
  state.dataset.kind = first >= 0 ? "error" : partial || cut ? "partial" : "recorded";
  if (first >= 0) state.textContent = "× Failure recorded";
  else if (!events.length) state.textContent = "— Empty recording";
  else if (partial) state.textContent = "! Incomplete recording";
  else if (cut) state.textContent = "! History truncated";
  else state.textContent = "■ Recording complete";

  const start = new Date(report.started * 1000);
  const started = Number.isFinite(report.started) && Number.isFinite(start.getTime())
    ? start.toISOString().replace("T", " ").replace(".000Z", " UTC") : "";
  show("identity", join([report.session, report.attempt ? "Attempt " + report.attempt : "", started]));
  show("context", join([build.version && "Emulator " + build.version, build.board,
    report.backend ?? build.backend, report.transport, report.os, report.arch]));
  const notices = [];
  if (partial) notices.push(ended === "lost" ? "The recording ended unexpectedly."
    : "This recording is incomplete. A final result is unavailable.");
  if (cut) notices.push("History truncated. " + (report.omitted ?? "Some") +
    " events omitted. Statistics cover retained events only.");
  if (first >= 0) notices.push("First failure at " + events[first].ms + " ms · " + events[first].event + ".");
  show("notice", notices.join(" "));
  byId("notice").hidden = !notices.length;
  byId("failure").hidden = first < 0;
  for (const [label, value] of [
    ["Duration", Number.isFinite(report.duration_ms) ? report.duration_ms + " ms" : "Unknown"],
    ["Events", events.length], ["Connections", counts.get("connected") ?? 0],
    ["Cycles ready", counts.get("cycle-ready") ?? 0], ["Failures", events.filter(failed).length],
  ]) {
    const item = document.createElement("div");
    const name = document.createElement("dt");
    const number = document.createElement("dd");
    name.textContent = label;
    number.textContent = value;
    item.append(name, number);
    byId("counts").append(item);
  }
  const lines = [...counts].map(([key, n]) => key + "  " + n);
  for (const [field, label, unit] of [
    ["connect_ms", "USB connect", "ms"], ["disconnect_ms", "USB disconnect", "ms"],
    ["presence_ms", "Presence wait", "ms"], ["reconnect_ms", "Reconnect", "ms"],
    ["usb_exchange_us", "USB request to response", "µs"],
    ["usb_service_us", "USB without an observed prompt", "µs"],
  ]) {
    const t = stats[field];
    if (t?.n) lines.push(label + " (" + unit + ")  median " + t.median + "  p95 " + t.p95 +
      "  max " + t.max + "  n " + t.n);
  }
  for (const [field, label] of [
    ["open_exchanges", "USB requests without a response"], ["unmatched_responses", "Responses without a request"],
    ["open_requests", "Requests without an observed end"], ["unmatched_ends", "Ends without a start"],
  ]) if (stats[field]) lines.push(label + "  " + stats[field]);
  show("stats", lines.join("\n") || "No events recorded.");
  show("build", pretty(build));
}

const list = byId("rows");
const PAGE = 80;
let view = [];
let index = 0;
let start = -1;
let end = 0;

function draw() {
  const nodes = document.createDocumentFragment();
  if (!view.length) {
    const p = document.createElement("p");
    p.textContent = events.length ? "No matches. Clear filters to see all events." : "No events recorded.";
    nodes.append(p);
  }
  for (let n = start; n < end; n++) {
    const e = view[n];
    const button = document.createElement("button");
    const at = document.createElement("small");
    button.textContent = (failed(e) ? "× " : "") + describe(e);
    if (failed(e)) button.dataset.error = "";
    at.textContent = e.ms + " ms";
    button.append(at);
    button.onclick = () => {
      select(n);
      if (byId("back").offsetWidth) byId("selected").focus();
    };
    nodes.append(button);
  }
  list.replaceChildren(nodes);
  byId("pages").hidden = view.length <= PAGE;
  byId("earlier").disabled = start === 0;
  byId("later").disabled = end === view.length;
  show("page", (view.length ? start + 1 : 0) + "–" + end + " of " + view.length);
}

function select(n, focus = false) {
  index = Math.min(Math.max(0, n), Math.max(0, view.length - 1));
  byId("track").value = index;
  byId("track").disabled = view.length < 2;
  byId("prev").disabled = index === 0;
  byId("next").disabled = index >= view.length - 1;
  show("position", (view.length ? index + 1 : 0) + " / " + view.length);
  const e = view[index];
  show("event", e ? describe(e) : "No event selected");
  show("time", e ? join([e.ms + " ms", e.event, present(e.seq) ? "#" + e.seq : ""]) : "");
  show("result", e ? join([e.stage, e.reason, e.result, e.gap ? e.gap + " events omitted before this event" : ""]) : "");
  byId("states").hidden = byId("fields").hidden = !e;
  for (const key of ["before", "after"]) {
    show(key, e?.[key] == null ? "Unavailable" : pretty(e[key]));
  }
  const fields = e ? Object.entries(e).filter(([key]) => !["before", "after"].includes(key)) : [];
  show("detail", pretty(Object.fromEntries(fields)));
  byId("selected").scrollTop = 0;

  if (index < start || index >= end || start < 0) {
    start = Math.floor(index / PAGE) * PAGE;
    end = Math.min(start + PAGE, view.length);
    draw();
  }
  list.querySelector("[aria-current]")?.removeAttribute("aria-current");
  if (!e) return;
  const active = list.children[index - start];
  active.setAttribute("aria-current", "true");
  if (focus) active.focus({preventScroll: true});
  const bounds = list.getBoundingClientRect();
  const box = active.getBoundingClientRect();
  if (box.top < bounds.top) list.scrollTop += box.top - bounds.top;
  else if (box.bottom > bounds.bottom) list.scrollTop += box.bottom - bounds.bottom;
}

const cache = new WeakMap();
function matches(e, needle) {
  if (!needle) return true;
  if (/^#\d+$/.test(needle)) return [e.seq, e.request_seq, e.origin_seq].includes(+needle.slice(1));
  if (!cache.has(e)) cache.set(e, JSON.stringify(e).toLowerCase());
  return cache.get(e).includes(needle);
}
function filter(target) {
  const needle = byId("filter").value.trim().toLowerCase();
  const type = byId("type").value;
  const cycle = byId("iteration").value;
  const sessionMatch = !/^#\d+$/.test(needle) && [report.session, build.device_id]
    .some(id => typeof id === "string" && id.toLowerCase().includes(needle));
  const previous = target ?? view[index];
  view = events.filter(e => (!type || e.event === type) && (!cycle || e.iteration === +cycle)
    && (sessionMatch || matches(e, needle)));
  byId("track").max = Math.max(0, view.length - 1);
  start = -1;
  select(Math.max(0, view.indexOf(previous)));
}
function clearFilters(target) {
  for (const key of ["filter", "type", "iteration"]) byId(key).value = "";
  filter(target);
}
session();
for (const type of [...counts.keys()].sort()) byId("type").add(new Option(type, type));
for (const key of ["type", "filter", "iteration"]) byId(key).oninput = () => filter();
byId("earlier").onclick = () => select(start - PAGE);
byId("later").onclick = () => select(end);
byId("prev").onclick = () => select(index - 1);
byId("next").onclick = () => select(index + 1);
byId("track").oninput = event => select(+event.target.value);
byId("zoom").oninput = event => document.documentElement.style.setProperty("--zoom", event.target.value + "px");
byId("theme").onchange = event => { document.documentElement.dataset.theme = event.target.value; };
byId("reset").onclick = () => clearFilters();
byId("failure").onclick = () => {
  clearFilters(events[first]);
  byId("selected").focus();
};
byId("back").onclick = () => list.querySelector("[aria-current]")?.focus();
list.onkeydown = event => {
  if (event.altKey || event.metaKey || event.ctrlKey) return;
  const next = new Map([["ArrowUp", index - 1], ["ArrowDown", index + 1],
    ["Home", 0], ["End", view.length - 1], ["PageUp", index - PAGE], ["PageDown", index + PAGE]]);
  if (!next.has(event.key)) return;
  event.preventDefault();
  select(next.get(event.key), true);
};
filter();
