// Run the shipped executable twice with a disposable profile.
const { spawn } = require("node:child_process");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { once } = require("node:events");
const { setTimeout: delay } = require("node:timers/promises");
const playwright = require("playwright");
const exe = process.env.NAGI_EXE;

async function start(dir, browser, first) {
  const app = spawn(exe, ["--no-browser", "--data-dir", dir], { windowsHide: true, stdio: "ignore" });
  const stopped = once(app, "exit");
  const info = path.join(dir, "server.json");
  let page;
  try {
    for (let i = 0; i < 240 && !fs.existsSync(info) && app.exitCode === null; ++i) await delay(100);
    assert.equal(app.exitCode, null, "Launcher exited before startup " + app.exitCode);
    assert(fs.existsSync(info), "No startup information");
    const { token, port } = JSON.parse(fs.readFileSync(info, "utf8"));
    page = await browser.newPage({
      viewport: { width: 1280, height: 800 },
      colorScheme: "light",
      reducedMotion: "reduce",
      locale: "ja-JP",
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    const response = await page.goto("http://127.0.0.1:" + port + "/start?t=" + token);
    assert.equal(response.status(), 200);
    await page.waitForSelector("#startPage.newInstall");
    assert.equal(await page.evaluate(() => Native.version()), "2.0.1");
    assert.equal(await page.evaluate(() => Native.buildNumber()), 21);
    assert.equal(await page.locator("#startTitle").innerText(), "Nagiへようこそ");
    const theme = () => page.locator("html").getAttribute("data-theme");
    if (first) {
      assert.equal(await theme(), "light");
      await page.click("[data-act=guide]");
      assert.equal(await page.locator(".guideSteps h3").count(), 5);
      await page.keyboard.press("Escape");
      await page.waitForSelector("#layer", { state: "hidden" });
      await page.click(".brandbar [data-act=appearance]");
      await page.click('[data-key=font][data-id="20"]');
      await page.click("[data-key=theme][data-id=dark]");
      await page.click("[data-act=saveAppearance]");
      await page.waitForSelector("#layer", { state: "hidden" });
      await page.setViewportSize({ width: 390, height: 800 });
      await page.waitForSelector("#sidebar", { state: "hidden" });
      await page.click(".brandbar [data-act=settings]");
      await page.waitForSelector("#layer");
      await page.keyboard.press("Escape");
      await page.waitForSelector("#layer", { state: "hidden" });
    }
    assert.equal(await theme(), "dark");
    assert.equal(
      await page.evaluate(() => document.documentElement.style.getPropertyValue("--reading-size")),
      "20px",
    );
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
    assert.deepEqual(errors, []);
    await page.evaluate(() => Native.quit());
    const exit = await Promise.race([stopped, delay(12000, null, { ref: false })]);
    assert.deepEqual(exit, [0, null]);
    assert(!fs.existsSync(info));
    console.log(
      first
        ? "First run, version, display, guide, mobile layout, settings and quit OK"
        : "Cold restart, preferences and quit OK",
    );
  } finally {
    if (app.exitCode === null) app.kill();
    if (page) await page.close();
  }
}

async function live(browser) {
  const page = await browser.newPage({
    viewport: { width: 390, height: 810 },
    reducedMotion: "reduce",
    colorScheme: "dark",
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(
    "https://naya-kami.github.io/Nagi_easier-for-all-to-use-llm/?rev=2fffa7cfcc02c9529e4dcca1dc0d45d1a26afc1b",
  );
  await page.waitForSelector(".osTab[aria-selected=true]");
  assert.match(await page.title(), /Nagi 2\.0\.1/);
  for (const id of ["windows", "macos", "linux", "android"]) {
    await page.click("#tab-" + id);
    await page.waitForSelector("#" + id + ":visible .dlBtn");
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
  }
  await page.click("[data-picture=prompts]");
  await page.click("#desktopShot");
  await page.waitForFunction(() => document.querySelector("#fullShot").naturalWidth === 1200);
  await page.click("#switchShot");
  await page.waitForFunction(() => document.querySelector("#fullShot").naturalWidth === 585);
  await page.click("#dismiss");
  await page.waitForSelector("#viewer", { state: "hidden" });
  await page.click("#theme");
  assert.equal(await page.locator("html").getAttribute("data-theme"), "light");
  assert.deepEqual(errors, []);
  console.log("Live site, download tabs, theme and phone/desktop samples OK");
  await page.close();
}

(async () => {
  for (const engine of process.argv.slice(2)) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "Nagi UI test "));
    console.log(os.platform(), os.arch(), engine);
    const browser =
      engine === "system"
        ? await playwright.chromium.launch({
            executablePath: process.env.CHROMIUM,
            args: ["--no-sandbox"],
          })
        : engine === "edge"
          ? await playwright.chromium.launch({ channel: "msedge" })
          : engine === "chrome"
            ? await playwright.chromium.launch({ channel: "chrome" })
            : await playwright[engine].launch();
    try {
      await start(dir, browser, true);
      await start(dir, browser, false);
      if (process.env.LIVE_SITE === "1") await live(browser);
    } finally {
      await browser.close();
    }
  }
})().catch((e) => {
  console.error(String(e.stack || e).replace(/\/start\?t=[a-f0-9]+/gi, "/start"));
  process.exitCode = 1;
});
