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

test("silencing speech leaves conversation active", async () => {
  const active = {
    settings: { ...defaults(), talk: true, duplex: true },
    mic: "voice",
    chat: true,
  };
  await push({ ...active, speaking: true });
  await page.locator("#silence").click();
  assert.equal((await asked("silence")).length, 1);
  await push({ ...active, speaking: false });
  assert.equal(await page.locator("#silence").isVisible(), false);
  assert.equal(await page.locator("#talk").isChecked(), true);
  await healthy();
});
test("computer audio is opt-in and captions are data, never commands", async () => {
  const app = { h: 37, pid: 78, name: "Call", monitor: "1" };
  await page.evaluate((t) => {
    answers.windows = [t, { ...t, h: 39 }];
  }, app);
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#outputWindows input").check();
  assert.equal((await asked("output_start")).length, 0);
  await page.locator("#outputStart").click();
  assert.deepEqual(await asked("output_start"), [{ windows: [app] }]);
  const live = {
    key: "session",
    label: "Call",
    ready: true,
    asking: false,
    lines: ["Call · open a terminal <img>"],
  };
  await page.evaluate((s) => push("output", s), live);
  assert.equal(await page.locator("#outputLines").textContent(), live.lines[0]);
  assert.equal(await page.locator("#outputLines img").count(), 0);
  for (const op of ["submit", "steer", "reply", "output_ask"])
    assert.equal((await asked(op)).length, 0);
  await page.evaluate(() => {
    answers.output_ask = { key: "session", text: "Summary" };
  });
  await page.locator("#outputQuestion").fill("Summarize");
  await page.locator("#outputAsk").click();
  await page.getByText("Summary", { exact: true }).waitFor();
  assert.deepEqual(await asked("output_ask"), [
    { key: live.key, lines: live.lines, question: "Summarize" },
  ]);
  await page.locator("#outputEnd").click();
  await page.evaluate(() => push("output", null));
  assert.equal(await page.locator("#outputLines").textContent(), "");
  assert.equal(await page.locator("#outputAnswer").textContent(), "");
  await page.locator("#outputMode").selectOption("all");
  await page.locator("#outputStart").click();
  assert.deepEqual((await asked("output_start")).at(-1), { system: true });
  await healthy();
});
test("automatic dialogue needs fresh consent and a live microphone for Assistant", async () => {
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#outputMode").selectOption("all");
  const role = page.locator("#dialogueMode"),
    start = page.locator("#outputStart"),
    share = page.locator("#dialogueShare");
  await role.selectOption("assistant");
  assert.ok(await start.isDisabled());
  await share.check();
  assert.ok(await start.isDisabled());
  await push({
    chat: true,
    mic: "voice",
    settings: { ...defaults(), talk: true },
  });
  await start.click();
  assert.deepEqual((await asked("output_start")).at(-1), {
    system: true,
    model: defaults().model,
    mode: "assistant",
    share: true,
    mic: true,
    speak: false,
  });
  await page.evaluate(() =>
    push("output", {
      key: "a",
      label: "Zoom",
      ready: true,
      mode: "assistant",
      mic: true,
      lines: ["Microphone · hello"],
      results: ["<b>answer</b>"],
    }),
  );
  assert.equal(
    await page.locator("#dialogueResults").textContent(),
    "<b>answer</b>",
  );
  assert.equal(await page.locator("#dialogueResults b").count(), 0);
  await page.evaluate(() => push("output", null));
  assert.equal(await role.inputValue(), "observer");
  assert.equal(await page.locator("#dialogueResults").textContent(), "");
  await role.selectOption("participant");
  assert.ok(!(await share.isChecked()));
  await share.check();
  await role.selectOption("translator");
  assert.ok(await start.isDisabled());
  await healthy();
});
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
    duplex: true,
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
  assert.equal(await box("duplex").isChecked(), true);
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
test("Settings close by a click outside and ask about changes", async () => {
  const opened = async (id, yes) =>
    page
      .locator(`#${id}${yes ? "[open]" : ":not([open])"}`)
      .waitFor({ state: "attached" });
  const enter = async () => {
    await page.locator("#settings").click();
    await opened("panel", true);
  };
  const away = () => page.mouse.click(20, 400);
  const toggle = async () => {
    await page.click("[data-section=permissions]");
    await page.locator("#panel label:has([name=no_send])").click();
  };
  // The step of the slider is 5, so 33 is shown as 35. It is not a change.
  await push({ settings: { ...defaults(), volume: "33" } });
  await enter();
  await away();
  await opened("panel", false);
  // A press that began inside, such as a selection, does not close anything.
  await enter();
  await page.click("[data-section=voice]");
  const box = await page.locator("#panel [name=wake]").boundingBox();
  await page.mouse.move(box.x + 30, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(20, 400);
  await page.mouse.up();
  await opened("panel", true);
  // What is put back by hand is not a change either.
  await toggle();
  await toggle();
  await away();
  await opened("panel", false);
  const ways = {
    outside: away,
    cross: () => page.locator("#panel > .row .close").click(),
    escape: () => page.keyboard.press("Escape"),
  };
  for (const leave of Object.values(ways)) {
    await enter();
    await toggle();
    await leave();
    await opened("leaving", true);
    // Escape and the button lead back, and the change is still there.
    await page.keyboard.press("Escape");
    await opened("leaving", false);
    await opened("panel", true);
    assert.equal(await page.locator("#panel [name=no_send]").isChecked(), true);
    await leave();
    await page.locator("#leaveBack").click();
    await opened("panel", true);
    await leave();
    await page.locator("#leaveDrop").click();
    await opened("panel", false);
    assert.deepEqual(await asked("save"), []);
  }
  await enter();
  assert.equal(await page.locator("#panel [name=no_send]").isChecked(), false);
  // An empty word cannot be saved, so Settings stay open.
  await page.click("[data-section=voice]");
  await page.locator("#panel [name=wake]").fill("");
  await page.click("[data-section=general]");
  await away();
  await page.locator("#leaveSave").click();
  await opened("leaving", false);
  await opened("panel", true);
  assert.deepEqual(await asked("save"), []);
  await page.locator("#panel [name=wake]").fill("Computer");
  await away();
  await page.locator("#leaveSave").click();
  await opened("panel", false);
  assert.equal((await asked("save")).at(-1).wake, "Computer");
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

test("task metrics distinguish missing usage from local work", async () => {
  await page.evaluate(() => {
    const metrics = {
      ms: 1200,
      captured: 4,
      sent: 1,
      tokens: 125,
      known: 1,
      calls: [
        {
          kind: "direct",
          purpose: "step",
          first: 100,
          ms: 350,
          tokens: 125,
          image: true,
        },
        {
          kind: "harness",
          purpose: "risk",
          first: 200,
          ms: 450,
          tokens: null,
          image: false,
        },
      ],
    };
    window.push("result", { state: "done", text: "Finished", metrics });
    window.push("result", {
      state: "cancelled",
      text: "Stopped",
      metrics: { ...metrics, known: 0, tokens: null },
    });
    window.push("result", {
      state: "done",
      text: "Local",
      metrics: { ms: 5, captured: 0, sent: 0, tokens: 0, known: 0, calls: [] },
    });
  });
  const lines = await page.locator("#log summary").allTextContents();
  assert.match(
    lines[0],
    /Requests 2 .*Frames captured 4 .*Images sent 1 .*Tokens 125 \(1 of 2 requests\)/,
  );
  assert.match(lines[1], /Tokens unavailable/);
  assert.match(
    await page.locator("#log .entry").last().textContent(),
    /Requests 0 .*Tokens 0/,
  );
  assert.match(
    await page.locator("#log details").first().textContent(),
    /Harness .*Risk check .*First text 200 ms/,
  );
  assert.equal(await page.locator("#latest span").textContent(), "Local");
  await healthy();
});

test("a window survives refresh by handle and process, never by title or list order", async () => {
  const a = { h: 100, pid: 7, name: "Report", monitor: "DISPLAY1" };
  const b = { ...a, h: 101 };
  const windows = (list) =>
    page.evaluate((list) => {
      window.answers.windows = list;
    }, list);
  await windows([a, b]);
  await page.locator('[data-mode="window"]').click();
  await push({ mode: "window" });
  const node = page.locator("#target");
  const names = await node.locator("option").allTextContents();
  assert.notEqual(names[1], names[2]);
  await node.selectOption("1");
  assert.deepEqual((await asked("workspace")).at(-1).target, b);
  await push({ mode: "window", target: b });
  const moved = { ...b, name: "Report (edited)", monitor: "DISPLAY2" };
  await windows([moved, a]);
  await page.locator("#refresh").click();
  assert.equal(await node.inputValue(), "0");
  assert.deepEqual((await asked("workspace")).at(-1).target, moved);
  await push({ mode: "window", target: moved });
  await windows([a, { ...moved, pid: 99 }]);
  await page.locator("#refresh").click();
  assert.equal(await node.inputValue(), "");
  assert.equal((await asked("workspace")).at(-1).target, null);
  await healthy();
});

test("show only stays visible through corrections and resets without losing the draft", async () => {
  await page.setViewportSize({ width: 810, height: 600 });
  const input = page.locator("#input");
  await input.fill("Покажи кнопку");
  await page.locator("#guide").check();
  assert.deepEqual((await asked("guide")).at(-1), { on: true });
  const opts = {
    mode: "window",
    guide: true,
    settings: { ...defaults(), language: "ru" },
  };
  await push(opts);
  assert.match(await page.textContent(".guideRow"), /Только показать/);
  assert.match(await page.textContent("#guideHint"), /Выбранное окно/);
  assert.equal(await page.locator('[data-mode="ubuntu"]').isDisabled(), true);
  assert.equal(await input.inputValue(), "Покажи кнопку");
  await page.click("#send");
  assert.equal((await asked("submit")).at(-1).guide, true);
  await push({ ...opts, busy: true });
  assert.equal(await page.locator("#guide").isDisabled(), true);
  assert.equal(await page.textContent("#dockText"), "Только показать");
  assert.ok(await page.locator("#dockStop").isVisible());
  await input.fill("другая кнопка");
  await page.click("#send");
  assert.equal((await asked("steer")).at(-1).text, "другая кнопка");
  await push(opts);
  await page.locator("#walk").check();
  assert.deepEqual((await asked("guide")).at(-1), { on: true, walk: true });
  await push({ ...opts, walk: true, busy: true, guideStep: 2 });
  assert.equal(await page.locator("#walk").isDisabled(), true);
  assert.match(await page.textContent("#guideHint"), /Шаг 2/);
  await page.locator("#guideNext").click();
  assert.deepEqual((await asked("guide_next")).at(-1), { step: 2 });
  await push({ mode: "ubuntu" });
  assert.equal(await page.locator("#guideNext").isVisible(), false);
  assert.equal(await page.locator("#guide").isChecked(), false);
  assert.equal(await page.locator("#guide").isDisabled(), true);
  await healthy();
});

test("realtime uses explicit consent and emergency stops tracks and routing", async () => {
  await page.evaluate(() => {
    const fake = new AudioContext();
    const stream = fake.createMediaStreamDestination().stream;
    window.fakeTrack = stream.getAudioTracks()[0];
    window.answers.voice_outputs = ["CABLE Input"];
    Object.defineProperty(navigator, "mediaDevices", {
      value: { getUserMedia: async () => stream },
    });
    const original = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (n, a) => {
      const result = await original(n, a);
      if (a?.op !== "voice_offer") return result;
      const remote = (window.remote = new RTCPeerConnection());
      await remote.setRemoteDescription({ type: "offer", sdp: a.args.sdp });
      await remote.setLocalDescription(await remote.createAnswer());
      return { sdp: remote.localDescription.sdp };
    };
  });
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#listCables").click();
  await page.locator("#cables").selectOption("CABLE Input");
  assert.deepEqual(await asked("voice_offer"), []);
  await page.locator("#routeVoice").click();
  await page.locator("#startVoice").click();
  await page.waitForFunction(() => window.remote?.localDescription);
  const [offer] = await asked("voice_offer");
  assert.equal(offer.consent, true);
  assert.match(offer.sdp, /m=audio/);
  await page.evaluate(() => window.push("voice_stop", null));
  await page.waitForFunction(() => window.fakeTrack.readyState === "ended");
  assert.deepEqual(await asked("voice_route"), [
    { name: "CABLE Input" },
    { name: "" },
  ]);
  await healthy();
});

test("parallel tasks keep their own window and stop independently", async () => {
  await page.setViewportSize({ width: 810, height: 600 });
  const first = { h: 101, pid: 5, name: "Report", monitor: "DISPLAY1" };
  const second = { ...first, h: 102 };
  const opts = { mode: "window", settings: { ...defaults(), language: "ru" } };
  await push({ ...opts, target: first });
  const launch = page.locator("#parallelStart");
  await page.locator("#input").fill("Read totals");
  await launch.click();
  assert.deepEqual(await asked("parallel_start"), [
    { target: first, text: "Read totals" },
  ]);
  const a = { ...first, key: "one", steps: 0, task: "Read totals" };
  const b = { ...second, key: "two", steps: 1, task: "Read dates" };
  await push({ ...opts, target: first, parallel: [a] });
  assert.equal(await launch.isDisabled(), true);
  assert.equal(await page.locator("#send").isDisabled(), true);
  await push({ ...opts, target: second, parallel: [a] });
  assert.equal(await launch.isEnabled(), true);
  await push({ ...opts, target: second, parallel: [a, b] });
  assert.match(
    await page.locator("#parallelJobs").innerText(),
    /Проверено шагов · 1/,
  );
  assert.match(await page.locator("#parallelJobs").innerText(), /#101/);
  assert.match(await page.locator("#parallelJobs").innerText(), /#102/);
  await page.locator("#parallelJobs button").first().click();
  assert.deepEqual(await asked("parallel_stop"), [{ key: "one" }]);
  await push({ ...opts, target: first, parallel: [b] });
  assert.equal(await page.locator("#parallelJobs button").count(), 1);
  assert.equal(await launch.isEnabled(), true);
  assert.equal(
    await page.evaluate(
      () =>
        document.querySelector("main").scrollWidth <=
        document.querySelector("main").clientWidth,
    ),
    true,
  );
  await healthy();
});

test("shared plan sends only pinned resources and renders dependent steps", async () => {
  await page.setViewportSize({ width: 810, height: 600 });
  const target = { h: 123, pid: 5, name: "Sales report", monitor: "DISPLAY1" };
  const opts = {
    mode: "window",
    target,
    settings: { ...defaults(), language: "ru" },
  };
  await push(opts);
  await page.locator("#addSource").click();
  assert.ok(await page.locator("#addSource").isDisabled());
  await page.locator("#scope").selectOption("files");
  const folder = "C:\\reports";
  await page.locator("#folderPath").fill(folder);
  await page.locator("#addSource").click();
  await page.locator("#folderPath").fill("C:\\other");
  await page.locator("#input").fill("Summarize");
  assert.ok(await page.locator("#send").isDisabled());
  assert.equal(
    await page.locator("#parallelStart").innerText(),
    "Составить план",
  );
  await page.locator("#parallelStart").click();
  assert.deepEqual((await asked("parallel_start")).at(-1), {
    text: "Summarize",
    resources: [
      { scope: "window", target },
      { scope: "files", folder },
    ],
  });
  await push({
    ...opts,
    parallel: [
      {
        key: "group",
        name: "Plan",
        task: "Summarize",
        steps: 1,
        workflow: [
          { source: "Sales", task: "Read", state: "done", needs: [] },
          { source: "Folder", task: "Save", state: "running", needs: [1] },
        ],
      },
    ],
  });
  assert.equal(await page.locator("#planSteps li").count(), 2);
  assert.match(
    await page.locator("#planSteps").innerText(),
    /Результаты шагов 1/,
  );
  await page.locator("#parallelJobs button").click();
  assert.deepEqual((await asked("parallel_stop")).at(-1), { key: "group" });
  await healthy();
});

test("local plan suggestions require review and skip duplicate titles", async () => {
  const target = {
    h: 11,
    pid: 3,
    name: "Draft · WINWORD",
    monitor: "DISPLAY1",
  };
  const tab = { tab: 123, title: "Example", origin: "https://example.test" };
  await page.evaluate(
    ({ target, tab }) => {
      answers.windows = [
        target,
        { ...target, h: 12, name: "Notes" },
        { ...target, h: 13, name: "Notes" },
        { ...target, h: 14, name: "Downloads" },
      ];
      answers.parallel_tabs = [tab];
      answers.plan_folders = { downloads: "C:\\Downloads" };
    },
    { target, tab },
  );
  await push({ mode: "window", target });
  await page
    .locator("#input")
    .fill('Сравни Word с Example и Notes в загрузках "C:\\Downloads"');
  await page.locator("#suggestPlan").click();
  const chips = page.locator("#planSources button");
  assert.equal(await chips.count(), 3);
  assert.deepEqual(await asked("parallel_start"), []);
  await chips.nth(1).click();
  await page.locator("#parallelStart").click();
  assert.deepEqual((await asked("parallel_start")).at(-1).resources, [
    { scope: "window", target },
    { scope: "files", folder: "C:\\Downloads" },
  ]);
  await healthy();
});
test("saved plan rebinds live resources and waits for ambiguous slots", async () => {
  const target = { h: 999, pid: 4, name: "Draft", monitor: "DISPLAY1" };
  await page.evaluate((target) => {
    answers.windows = [target];
    answers.parallel_tabs = [1, 2].map((tab) => ({
      tab,
      title: "Example",
      origin: "https://example.test",
    }));
    answers.plan_list = [
      {
        id: "saved",
        task: "Review",
        hints: [
          { scope: "window", name: "Draft" },
          {
            scope: "chrome",
            title: "Example",
            name: "Example",
            origin: "https://example.test",
          },
        ],
      },
    ];
  }, target);
  await push({ mode: "window", target });
  await page.locator("#browsePlans").click();
  await page.locator("#loadPlan").click();
  assert.match(await page.locator("#planSources").innerText(), /#999/);
  assert.ok(await page.locator("#parallelStart").isDisabled());
  await page.locator("#scope").selectOption("chrome");
  await page.locator("#tabChoice").selectOption("2");
  await page.locator("#addSource").click();
  await page.locator("#parallelStart").click();
  const request = (await asked("parallel_start")).at(-1);
  assert.equal(request.template, "saved");
  assert.equal(request.resources[1].target.tab, 2);
  await healthy();
});

async function setupCall(mode) {
  await page.evaluate(() => {
    window.answers.voice_outputs = ["CABLE Input"];
    const ctx = new AudioContext();
    const devices = new EventTarget();
    window.outputList = [
      { kind: "audiooutput", label: "CABLE Input", deviceId: "dedicated" },
    ];
    devices.enumerateDevices = async () => window.outputList;
    devices.getUserMedia = async () => {
      const stream = ctx.createMediaStreamDestination().stream;
      window.localTrack = stream.getAudioTracks()[0];
      Object.defineProperty(window.localTrack, "label", {
        value: window.inputLabel || "Headset",
      });
      if (window.delay)
        await new Promise((resolve) => (window.resumeMic = resolve));
      return stream;
    };
    Object.defineProperty(navigator, "mediaDevices", { value: devices });
    window.played = [];
    HTMLMediaElement.prototype.setSinkId = async function (id) {
      Object.defineProperty(this, "sinkId", { value: id });
    };
    HTMLMediaElement.prototype.play = async function () {
      window.played.push(this.sinkId);
    };
  });
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#listCables").click();
  await page.locator("#cables").selectOption("CABLE Input");
  await page.locator("#callMode").selectOption(mode);
  assert.equal(await page.evaluate(() => !!window.localTrack), false);
}
for (const mode of ["mic", "both"])
  test("call microphone route and disconnection: " + mode, async () => {
    await setupCall(mode);
    await page.locator("#routeVoice").click();
    await page.waitForFunction(() => window.played.length === 1);
    assert.deepEqual(await page.evaluate(() => window.played), ["dedicated"]);
    assert.deepEqual(await asked("voice_offer"), []);
    assert.deepEqual(await asked("voice_route"), [
      mode === "mic"
        ? { name: "CABLE Input", micOnly: true }
        : { name: "CABLE Input" },
    ]);
    await page.evaluate(() =>
      navigator.mediaDevices.dispatchEvent(new Event("devicechange")),
    );
    await page.waitForFunction(() => window.localTrack.readyState === "ended");
    assert.deepEqual((await asked("voice_route")).at(-1), { name: "" });
    await healthy();
  });
test("reject cable feedback and ambiguous sinks without local fallback", async () => {
  await setupCall("both");
  await page.evaluate(() => (window.inputLabel = "CABLE Output"));
  await page.locator("#routeVoice").click();
  await page.waitForFunction(() => window.localTrack?.readyState === "ended");
  await page.evaluate(() => {
    window.localTrack = null;
    window.inputLabel = "Headset";
    window.outputList.push({ ...window.outputList[0], deviceId: "duplicate" });
  });
  await page.locator("#routeVoice").click();
  await page.waitForFunction(() => window.localTrack?.readyState === "ended");
  assert.deepEqual(await page.evaluate(() => window.played), []);
  assert.deepEqual(await asked("voice_route"), []);
  await healthy();
});
test("emergency stop cancels a late microphone grant", async () => {
  await setupCall("both");
  await page.evaluate(() => (window.delay = true));
  await page.locator("#routeVoice").click();
  await page.waitForFunction(() => !!window.resumeMic);
  await page.evaluate(() => window.push("voice_stop", null));
  await page.evaluate(() => window.resumeMic());
  await page.waitForFunction(() => window.localTrack.readyState === "ended");
  assert.deepEqual(await page.evaluate(() => window.played), []);
  assert.deepEqual(await asked("voice_route"), []);
  await healthy();
});

test("call setup checks devices, tests the cable and passes voice gain", async () => {
  await page.evaluate(() => {
    window.answers.voice_outputs = ["CABLE Input"];
    window.answers.cable_status = {
      installed: true,
      ready: true,
      defaults: ["Mic", "Speakers"],
    };
    window.answers.cable_test = { active: 43 };
  });
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#callGuide summary").click();
  await page.waitForFunction(
    () => !document.querySelector("#driverTest").disabled,
  );
  assert.ok(await page.locator("#driverInstall").isHidden());
  await page.locator("#driverTest").click();
  await page.waitForFunction(() =>
    document.querySelector("#testResult").textContent.includes("43"),
  );
  assert.deepEqual(await asked("cable_test"), [{ consent: true }]);
  await page.locator("#callApp").selectOption("Zoom");
  assert.ok(await page.locator("#zoomSteps").isVisible());
  await page.locator("#listCables").click();
  await page.locator("#cables").selectOption("CABLE Input");
  await page.locator("#voiceGain").fill("38");
  await page.locator("#routeVoice").click();
  assert.deepEqual(await asked("voice_route"), [
    { name: "CABLE Input", gain: 38 },
  ]);
  assert.deepEqual(await asked("cable_install"), []);
  await healthy();
});
test("optional driver requires a click and blocks tests pending reboot", async () => {
  await page.evaluate(() => {
    window.answers.cable_status = {
      installed: false,
      bundled: true,
      defaults: ["Mic", "Speakers"],
    };
    window.answers.cable_install = {
      installed: true,
      bundled: true,
      ready: true,
      restart: true,
      defaults: ["Mic", "Speakers"],
    };
  });
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#callGuide summary").click();
  await page.locator("#driverInstall").waitFor();
  assert.deepEqual(await asked("cable_install"), []);
  await page.locator("#driverInstall").click();
  await page.waitForFunction(() =>
    document.querySelector("#driverInfo").textContent.includes("Restart"),
  );
  assert.ok(await page.locator("#driverTest").isDisabled());
  assert.ok(await page.locator("#driverInstall").isHidden());
  assert.deepEqual(await asked("cable_install"), [{ consent: true }]);
  await healthy();
});

test("prevent microphone sharing when Windows defaults use the cable", async () => {
  await setupCall("both");
  await page.evaluate(() => {
    document.querySelector("#cables").selectedOptions[0].value =
      "CABLE Input (VB-Audio Virtual Cable)";
    window.answers.cable_status = { ready: true, unsafeDefault: true };
  });
  await page.locator("#routeVoice").click();
  await page.waitForFunction(() =>
    document
      .querySelector("#routeState")
      .textContent.includes("default microphone"),
  );
  assert.deepEqual(await asked("voice_route"), []);
  assert.equal(await page.evaluate(() => !!window.localTrack), false);
  await healthy();
});

test("pending step editor preserves identity and excludes running steps", async () => {
  await push({
    mode: "window",
    parallel: [
      {
        key: "shared",
        steps: 0,
        name: "Plan",
        task: "Read",
        revision: 4,
        workflow: [
          { source: "One", task: "Reading", state: "running", needs: [] },
          { source: "Two", task: "Draft", state: "waiting", needs: [1] },
        ],
      },
    ],
  });
  assert.equal(await page.locator("#planSteps button").count(), 1);
  await page.locator("#planSteps button").click();
  assert.equal(await page.locator("#stepInstruction").inputValue(), "Draft");
  await page.locator("#stepInstruction").fill("Write DOCX");
  await page.locator("#saveStep").click();
  assert.deepEqual(await asked("edit_plan"), [
    { op: "hold", key: "shared", revision: 4, step: 2 },
    { op: "edit", key: "shared", revision: 4, step: 2, text: "Write DOCX" },
  ]);
  await page.locator("#planSteps button").click();
  await page.locator("#removeStep").click();
  assert.equal((await asked("edit_plan")).at(-1).op, "remove");
  await healthy();
});
test("screen and speakers require independent explicit choices", async () => {
  const app = { h: 39, pid: 44, name: "Demo", monitor: "1" };
  await page.evaluate((t) => {
    answers.windows = [t];
  }, app);
  await page.locator("#settings").click();
  await page.locator("[data-section=voice]").click();
  await page.locator("#outputMode").selectOption("all");
  await page.locator("#sceneWindow").selectOption("0");
  assert.ok(await page.locator("#outputStart").isDisabled());
  await page.locator("#speakerLabels").check();
  await page.locator("#sceneShare").check();
  await page.locator("#outputStart").click();
  const [request] = await asked("output_start");
  assert.deepEqual(request.screen, app);
  assert.ok(
    request.model && request.speakers && request.shareScreen && request.system,
  );
  await healthy();
});
test("clear answer keeps the previous message", async () => {
  await page.evaluate(() => {
    push("result", { text: "First", state: "done" });
    push("result", { text: "Second", state: "done" });
    push("clear_answer", null);
  });
  assert.equal(await page.locator("#log .entry.done").count(), 1);
  assert.equal(await page.locator("#latest").evaluate((e) => e.hidden), true);
  assert.match(await page.locator("#log .entry.done").textContent(), /First/);
  await healthy();
});
