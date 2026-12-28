// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

const KEYS = "keys";

export async function library() {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("rsk-emu-desktop", 1);
    req.onupgradeneeded = () => req.result.createObjectStore(KEYS);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  const access = (mode, run) => new Promise((resolve, reject) => {
    const tx = db.transaction(KEYS, mode);
    const req = run(tx.objectStore(KEYS));
    tx.oncomplete = () => resolve(req.result);
    tx.onabort = () => reject(tx.error);
  });
  return {
    list: () => access("readonly", (s) => s.getAllKeys()),
    async read(name) {
      const row = await access("readonly", (s) => s.get(name));
      if (!row) throw new Error("Key not found");
      return row;
    },
    add: (name, row) => access("readwrite", (s) => s.add(row, name)),
    write: (name, row) => access("readwrite", (s) => s.put(row, name)),
    remove: (name) => access("readwrite", (s) => s.delete(name)),
  };
}
