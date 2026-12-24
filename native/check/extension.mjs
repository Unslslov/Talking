// The extension in a real Chromium. Its commands are called directly, without
// Talking and the native host.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import {
  cpSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, native, site } from "./lib.mjs";
const PAGES = {
  "/chat": `<title>Chat</title>
    <div id=log></div>
    <textarea placeholder="Message"></textarea><button id=send><svg></svg></button>
    <input type=submit value="Publish"><input type=password value="hunter2" aria-label="Password">
    <input autocomplete=one-time-code value="123456" aria-label="Code">
    <a href="/other">News</a><a href="#" id=share>Share</a><a role=button href="/other">Forward</a>
    <button disabled>Off</button>
    <script>send.onclick=()=>{log.textContent+='['+document.querySelector('textarea').value+']'}</script>`,
  "/other": `<title>Other</title><button onclick="this.textContent='Pressed'">Press</button>`,
  // Listens only to real presses and asks before it deletes.
  "/ask": `<title>Ask</title><button id=b>Clean up</button><p id=p>waiting</p>
    <script>b.onclick=e=>{if(e.isTrusted)p.textContent=confirm('Delete everything?')?'deleted':'kept'}</script>`,
  "/draft": `<title>Draft</title><textarea>saved</textarea>`,
};
let server, folder, context, worker;
/** One command, as Talking sends it. An error comes back as Talking gets it. */
const run = (action, more = {}) =>
  worker.evaluate(
    (q) => globalThis.run(q).catch((e) => ({ error: e.message })),
    { session: "check", action, ...more },
  );
const names = (view) =>
  view.controls.map((c) => c[1].replace(" [не на виду]", ""));
const id = (view, name) => {
  const row = view.controls.find((c) => c[1].includes(name));
  assert.ok(row, `${name} is not in ${JSON.stringify(view)}`);
  return row[0];
};
before(async () => {
  server = await site(PAGES);
  folder = mkdtempSync(join(tmpdir(), "talking-extension-"));
  const copy = join(folder, "extension");
  cpSync(join(native, "../chrome_extension"), copy, { recursive: true });
  // The user gives this access by hand, and a check has nobody to ask.
  const path = join(copy, "manifest.json");
  const manifest = JSON.parse(readFileSync(path, "utf8"));
  manifest.host_permissions = manifest.optional_host_permissions;
  delete manifest.optional_host_permissions;
  writeFileSync(path, JSON.stringify(manifest));
  context = await chromium.launchPersistentContext(join(folder, "profile"), {
    channel: "chromium",
    args: [`--disable-extensions-except=${copy}`, `--load-extension=${copy}`],
  });
  // Questions of a site are answered by the extension, not by the check.
  context.on("dialog", () => {});
  worker =
    context.serviceWorkers()[0] ??
    (await context.waitForEvent("serviceworker"));
  await worker.evaluate(() => {
    globalThis.run = run;
  });
});
after(async () => {
  await context?.close();
  server?.close();
  if (folder) rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
});

test("a page is described without secrets", async () => {
  const view = await run("open", { text: server.url + "/chat", new: true });
  const list = names(view);
  assert.equal(view.title, "Chat");
  assert.ok(list.includes("TEXTAREA Message"));
  // The caption of such a button is its value.
  assert.ok(list.includes("INPUT Publish"));
  assert.ok(list.includes("BUTTON"), "an icon has only its tag");
  assert.doesNotMatch(JSON.stringify(view), /hunter2|123456|Password|Code/);
  assert.ok(!list.some((v) => v.includes("Off")), "it cannot be pressed");
  // Only a link that opens a page looks like one.
  assert.ok(list.includes("A News"));
  assert.ok(list.includes("A Share [кнопка]"));
  assert.ok(list.includes("A Forward [кнопка]"));
});
test("a series writes and sends", async () => {
  const view = await run("open", { text: server.url + "/chat", new: true });
  const steps = [
    { action: "fill", id: id(view, "TEXTAREA"), text: "привет" },
    { action: "click", id: view.controls.find((c) => c[1] === "BUTTON")[0] },
  ];
  const after = await run("batch", { steps });
  assert.match(after.body, /\[привет\]/);
  assert.ok(names(after).includes("TEXTAREA Message [введено: привет]"));
});
test("an element of an old view is not pressed", async () => {
  const view = await run("open", { text: server.url + "/other", new: true });
  const press = id(view, "Press");
  await run("go", { text: server.url + "/chat" });
  const after = await run("click", { id: 90 });
  assert.match(after.status, /Страница изменилась/);
  await run("go", { text: server.url + "/other" });
  assert.ok(
    names(await run("click", { id: press })).includes("BUTTON Pressed"),
  );
});
test("a question of a site is refused until the user agrees", async () => {
  const view = await run("open", { text: server.url + "/ask", new: true });
  const button = id(view, "Clean up");
  const refused = await run("click", { id: button });
  assert.match(refused.status, /Delete everything\?.*Ответ: нет/s);
  assert.match(refused.body, /kept/);
  const agreed = await run("click", {
    id: id(refused, "Clean up"),
    real: true,
    accept: true,
  });
  assert.match(agreed.body, /deleted/);
});
test("a site that does not answer is told about, not thrown", async () => {
  const view = await run("open", { text: "http://127.0.0.1:9/", new: true });
  assert.match(view.problem, /не отвечает/);
  assert.deepEqual(view.controls, []);
});
test("unfinished text in the user's tab is not lost", async () => {
  const tab = await context.newPage();
  await tab.goto(server.url + "/draft");
  await tab.locator("textarea").fill("half of a letter");
  assert.equal((await run("find", { text: "Draft" })).title, "Draft");
  const refused = await run("go", { text: server.url + "/other" });
  assert.match(refused.error, /недописанный текст/);
  assert.equal(await tab.locator("textarea").inputValue(), "half of a letter");
});
test("unknown commands and addresses are refused", async () => {
  assert.match(
    (await run("evaluate", { text: "1" })).error,
    /Недоступная команда/,
  );
  for (const text of [
    "file:///etc/passwd",
    "javascript:alert(1)",
    "chrome://settings",
  ]) {
    const view = await run("open", { text, new: true });
    assert.ok(view.error || view.problem, text);
  }
});
