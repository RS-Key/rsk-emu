// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

const SLICE_MS = 12;
const STEPS = 2000;
// Time the board may owe after a slow spell; the rest is dropped, not raced.
const DEBT_MS = 100;
const FRAME_MS = 16;

// Each worker has one RP2350. Never run two boards on one time budget.
let debt = 0;
let last = 0;
let frameAt = 0;

export function resetClock() {
  debt = frameAt = 0;
  last = performance.now();
  return last;
}

export function advance(board, now) {
  debt = Math.min(debt + now - last, DEBT_MS);
  last = now;
  let elapsed = 0;
  while (debt > 0.05 && performance.now() - now < SLICE_MS) {
    const ran = board.run(debt, STEPS);
    if (!ran) break;
    debt -= ran;
    elapsed += ran;
  }
  return { elapsed, behind: debt > 0.05 };
}

export function paint(board, now, post) {
  if (now - frameAt < FRAME_MS) return;
  const frame = board.frame();
  frameAt = now;
  if (frame) post("frame", { pixels: frame.buffer }, [frame.buffer]);
}
