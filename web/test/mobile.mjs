// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// Run with Playwright against the served web-desktop directory.
import assert from "node:assert/strict";
import { chromium, webkit } from "playwright";

const browser = process.argv[3] === "webkit" ? await webkit.launch() : await chromium.launch();
try {
  const page = await browser.newPage({
    viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true,
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(process.argv[2] ?? "http://localhost:8000/");
  await page.waitForSelector("#notice", { state: "hidden" });
  await page.waitForFunction(() => document.querySelector("#status").textContent === "Stopped");
  const size = await page.locator("canvas").evaluate((canvas) => [canvas.clientWidth, canvas.width]);
  assert.deepEqual(size, [390, 780], "canvas must fit the viewport and respect the pixel ratio");

  // A deferred focus can accept a hardware keyboard but miss the phone's user gesture.
  await page.evaluate(() => {
    let touch;
    document.addEventListener("touchend", (e) => { touch = e; }, true);
    document.addEventListener("focusin", (e) => {
      if (touch?.eventPhase && e.target.type === "text") window.tappedField = true;
    });
  });
  const tap = async (x, y) => {
    await page.touchscreen.tap(x, y);
    await page.waitForTimeout(350);
  };
  await tap(328, 28);
  await tap(146, 182);
  assert.equal(await page.evaluate(() => document.activeElement.type), "text");
  assert.equal(await page.evaluate(() => window.tappedField), true);
  await page.keyboard.insertText("Тест 42");
  await page.waitForTimeout(600);
  await tap(170, 462);
  assert.notEqual(await page.evaluate(() => document.activeElement.type), "text");
  await tap(302, 576);
  await page.waitForFunction(() => document.querySelector("#status").textContent === "Тест 42 · Ready");
  assert.match(await page.getAttribute("#status", "data-firmware"), /-(default|board-waveshare-one)\.uf2$/);
  await tap(56, 27);
  await page.waitForSelector("#demo[open]", { timeout: 5000 });
  await page.locator("#register").tap();
  await page.waitForFunction(() => document.querySelector("#status").textContent.endsWith("Waiting"));
  await page.waitForTimeout(500);
  await tap(56, 27);
  await page.waitForSelector("#demo[open]", { timeout: 5000 });
  assert.equal(await page.textContent("#result"), "Request cancelled.");
  for (const [action, expected] of [["register", "Registered alice"], ["signin", "Signature verified"]]) {
    await page.locator("#" + action).tap();
    await page.waitForFunction(() => document.querySelector("#status").textContent.endsWith("Waiting"));
    await page.waitForTimeout(600);
    await tap(150, 400);
    await page.waitForSelector("#demo[open]", { timeout: 5000 });
    assert.ok((await page.textContent("#result")).includes(expected), await page.textContent("#result"));
  }
  await page.close();

  // A fresh tab with no saved keys must boot Touch LCD without a file picker.
  const lcd = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  lcd.on("pageerror", (e) => errors.push(e.message));
  lcd.on("filechooser", () => errors.push("unexpected UF2 prompt"));
  await lcd.goto(process.argv[2] ?? "http://localhost:8000/");
  await lcd.waitForFunction(() => document.querySelector("#status").textContent === "Stopped");
  await lcd.touchscreen.tap(328, 28);
  await lcd.waitForTimeout(500);
  await lcd.touchscreen.tap(146, 182);
  await lcd.waitForTimeout(400);
  await lcd.keyboard.insertText("LCD");
  await lcd.waitForTimeout(500);
  await lcd.touchscreen.tap(316, 291);
  await lcd.waitForTimeout(500);
  await lcd.touchscreen.tap(302, 576);
  await lcd.waitForFunction(() => document.querySelector("#status").textContent === "LCD · Ready");
  assert.match(await lcd.getAttribute("#status", "data-firmware"), /-(display|board-waveshare-touch-lcd)\.uf2$/);
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
