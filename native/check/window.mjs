// The main window with the backend played by the test.
import { after, before, beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { chromium, defaults, native, site } from "./lib.mjs";
let server, browser, page, errors;
const state = (more = {}) => ({
  connected: true,
  mode: "computer",
  auto: false,
  busy: false,
  paused: false,
  recording: false,
  voice: false,
  mic: "",
  source: "pc",
  chat: false,
  named: false,
  stray: false,
  target: null,
  models: ["DeepSeek V4.1 Flash"],
  modelName: "DeepSeek V4.1 Flash",
  session: null,
  usage: null,
  key: true,
  keys: {
    own: "",
    services: [
      { id: "go", name: "OpenCode", saved: true },
      { id: "own", name: "Your own server", saved: false },
    ],
  },
  direct: true,
  speech: true,
  built: true,
  speechSource: "",
  bridge: "C:\\talking-bridge.exe",
  extension: "C:\\chrome_extension",
  settings: defaults(),
  ...more,
});
/** Stands between the page and Tauri and writes down what the page asks for. */
function backend(first) {
  const back = {},
    events = {};
  let id = 0;
  window.calls = [];
  window.answers = {
    status: first,
    models: [{ id: first.settings.model, name: first.modelName }],
    lessons: [],
    trusted: [],
    terminal: { ready: false },
    themes: [],
  };
  window.push = (kind, data) =>
    back[events.talking]({ payload: { kind, data } });
  const label = { label: "main", windowLabel: "main" };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: label, currentWebview: label },
    transformCallback: (f) => ((back[++id] = f), id),
    invoke: async (name, a) => {
      if (name.includes("listen")) return ((events[a.event] = a.handler), 1);
      if (name !== "command") return null;
      window.calls.push([a.op, a.args]);
      if (a.op === "save") return a.args;
      return window.answers[a.op] ?? null;
    },
  };
}
const asked = (op) =>
  page.evaluate((op) => calls.filter((c) => c[0] === op).map((c) => c[1]), op);
const push = (more) => page.evaluate((v) => push("state", v), state(more));
before(async () => {
  server = await site(join(native, "dist"));
  browser = await chromium.launch();
});
after(async () => {
  await browser?.close();
  server?.close();
});
beforeEach(async () => {
  await page?.close();
  page = await browser.newPage({ viewport: { width: 1120, height: 770 } });
  page.setDefaultTimeout(8000);
  errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.addInitScript(backend, state());
  await page.goto(server.url);
  await page.waitForFunction(
    () => document.querySelector("#word").textContent === "DeepSeek",
  );
});
const healthy = async () => {
  assert.deepEqual(errors, []);
  assert.equal(await page.locator("#log .entry.error").count(), 0);
};

test("every window opens", async () => {
  const windows = {
    settings: "#panel",
    integrations: "#panel",

    micSetup: "#panel",
    model: "#models",
  };
  for (const [button, dialog] of Object.entries(windows)) {
    await page.locator("#" + button).click();
    await page
      .locator(dialog + "[open]")
      .waitFor()
      .catch((e) => {
        throw Error(`${button}: ${errors.join(", ") || e.message}`);
      });
    await healthy();
    await page.keyboard.press("Escape");
    await page.locator(dialog + ":not([open])").waitFor({ state: "attached" });
  }
});
test("Settings show and save every value", async () => {
  const settings = {
    ...defaults(),
    talk: true,
    pause: false,
    no_delete: true,
    volume: "35",
    // A value that a later version may add has no field here.
    later: true,
  };
  await push({ settings, mic: "voice", chat: true });
  await page.locator("#settings").click();
  await page.locator("#panel[open]").waitFor();
  const box = (name) => page.locator(`#panel [name=${name}]`);
  assert.equal(await box("pause").isChecked(), false);
  assert.equal(await box("no_delete").isChecked(), true);
  assert.equal(await box("volume").inputValue(), "35");
  assert.equal(await box("talk").count(), 0, "it has a switch of its own");
  await page.click("[data-section=permissions]");
  await page.locator("#panel label:has([name=no_send])").click();
  await page.locator("#options button.primary").click();
  await page.waitForFunction(() => calls.some((c) => c[0] === "save"));
  // Nothing else changes, and Conversation stays on.
  assert.deepEqual((await asked("save")).at(-1), {
    ...settings,
    no_send: true,
  });
  await healthy();
});
test("Listen and Conversation do not touch each other", async () => {
  const press = (id) => page.locator(`label:has(#${id})`).click();
  const shown = async () => [
    await page.locator("#voice").isChecked(),
    await page.locator("#talk").isChecked(),
  ];
  const on = { ...defaults(), talk: true };
  await press("talk");
  await push({ settings: on, mic: "voice", chat: true });
  assert.deepEqual(await shown(), [false, true]);
  await press("voice");
  await push({ settings: on, mic: "voice", chat: true, named: true });
  assert.deepEqual(await shown(), [true, true]);
  await press("talk");
  await push({ mic: "voice", named: true });
  assert.deepEqual(await shown(), [true, false]);
  // The microphone has been turned off elsewhere, and the switches follow it.
  await push();
  assert.deepEqual(await shown(), [false, false]);
  assert.deepEqual(
    (await asked("listen")).map((v) => [v.what, v.on]),
    [
      ["talk", true],
      ["name", true],
      ["talk", false],
    ],
  );
  await healthy();
});
test("without speech recognition a switch does not pretend to work", async () => {
  await push({ speech: false, built: false });
  await page.locator("label:has(#talk)").click();
  await page.waitForTimeout(200);
  assert.deepEqual(await asked("listen"), []);
  await push({ speech: false, built: false });
  assert.equal(await page.locator("#talk").isChecked(), false);
  assert.deepEqual(errors, []);
});
test("a question is answered in its own words", async () => {
  const question = {
    key: "k1",
    message: 'Отправка сообщения · chat.test\nclick [1,"BUTTON"]\n',
    title: "",
    offer: { place: "chat.test", what: "send", site: true },
    choices: null,
    labels: null,
  };
  await page.evaluate((v) => push("ask", v), question);
  await page.locator("#question[open]").waitFor();
  await page.locator("#allow").click();
  await page.waitForFunction(() => calls.some((c) => c[0] === "reply"));
  assert.deepEqual(await asked("reply"), [{ key: "k1", text: "yes" }]);
  await healthy();
});
test("Russian has no English left in Settings", async () => {
  await push({ settings: { ...defaults(), language: "ru", wake: "Дипсик" } });
  await page.locator("#settings").click();
  await page.locator("#panel[open]").waitFor();
  const labels = await page
    .locator("#limits label, #controls label")
    .allTextContents();
  assert.ok(labels.length > 7);
  for (const text of labels) assert.match(text, /[а-я]/i);
  await healthy();
});

test("compact toolbar and settings categories at minimum window size", async () => {
  await page.setViewportSize({ width: 810, height: 600 });
  await push({ auto: true, settings: { ...defaults(), language: "ru" } });
  await page.evaluate(() => push("say", "Длинный ответ ".repeat(80)));
  assert.equal(await page.textContent("#autoLabel"), "Сам");
  assert.match(await page.textContent("#latest time"), /^\d\d:\d\d$/);
  assert.ok(
    await page
      .locator("#latest span")
      .evaluate((e) => e.scrollWidth > e.clientWidth),
  );
  await page.click("#micSetup");
  await page.click("#editWake");
  await page.locator("#wakeInput").waitFor();
  await page.keyboard.press("Escape");
  await page.click("#settings");
  for (const [section, field] of Object.entries({
    general: "#look",
    voice: "#engine",
    models: "#service",
    control: "#cursorKind",
    permissions: "#trust",
    connections: "#check",
    memory: "#emptyMemory",
  })) {
    const tab = page.locator('[data-section="' + section + '"]');
    await tab.click();
    assert.equal(await tab.getAttribute("aria-pressed"), "true");
    assert.equal(await page.locator(field).isVisible(), true, section);
    assert.ok(
      await page
        .locator(".settingsBody")
        .evaluate((e) => e.scrollWidth <= e.clientWidth),
      section,
    );
  }
  await healthy();
});
