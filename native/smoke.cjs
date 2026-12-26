// Launch only a private test WebView with disposable settings.
const { chromium } = require("playwright-core");
const { spawn } = require("node:child_process");
const fs = require("node:fs"),
  path = require("node:path"),
  assert = require("node:assert/strict");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function main() {
  const base = fs.realpathSync(path.join(__dirname, "target"));
  const temp = fs.mkdtempSync(path.join(base, "talking-check-"));
  const original = path.join(__dirname, "target", process.argv[2] || "debug");
  const dir = fs.mkdtempSync(path.join(__dirname, "target", "fixture-"));
  for (const name of ["talking.exe", "talking-bridge.exe"])
    fs.copyFileSync(path.join(original, name), path.join(dir, name));
  fs.mkdirSync(path.join(dir, "native", "src"), { recursive: true });
  fs.mkdirSync(path.join(dir, "native", "ui"));
  fs.mkdirSync(path.join(dir, "native", "prompts"));
  fs.mkdirSync(path.join(dir, "chrome_extension"));
  fs.copyFileSync(
    path.join(__dirname, "../chrome_extension/manifest.json"),
    path.join(dir, "chrome_extension/manifest.json"),
  );
  fs.writeFileSync(path.join(dir, "native/Cargo.toml"), "");
  fs.writeFileSync(path.join(dir, "native/src/main.rs"), "fn main() {}\n");
  fs.writeFileSync(
    path.join(dir, "native/acp.sh"),
    "exec python3 fixture.py\n",
  );
  fs.copyFileSync(
    path.join(__dirname, "fixture.py"),
    path.join(dir, "fixture.py"),
  );
  fs.writeFileSync(
    path.join(dir, "runner.sh"),
    'if [[ "$1" == desktop ]]; then cd ../../..; exec bash runner.sh desktop; fi\nexec python3 fixture.py\n',
  );
  const env = {
    ...process.env,
    LOCALAPPDATA: temp,
    WEBVIEW2_USER_DATA_FOLDER: path.join(temp, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0",
  };
  const exe = spawn(path.join(dir, "talking.exe"), [], {
    env,
    windowsHide: true,
  });
  let browser, bridge, form, chrome;
  try {
    const active = path.join(
      env.WEBVIEW2_USER_DATA_FOLDER,
      "EBWebView",
      "DevToolsActivePort",
    );
    for (let i = 0; i < 100 && !fs.existsSync(active); i++) {
      if (exe.exitCode != null) throw Error("early exit " + exe.exitCode);
      await wait(150);
    }
    if (!fs.existsSync(active)) {
      console.log(
        fs.readdirSync(temp),
        fs.readdirSync(env.WEBVIEW2_USER_DATA_FOLDER),
      );
      throw Error("WebView did not start");
    }
    const port = fs.readFileSync(active, "utf8").split("\n")[0].trim();
    browser = await chromium.connectOverCDP("http://127.0.0.1:" + port);
    // Both WebViews may initially report about:blank. Identify the main UI
    // by its controls once navigation has finished.
    let page;
    for (let i = 0; i < 100 && !page; i++) {
      for (const candidate of browser.contexts()[0].pages()) {
        if (
          await candidate
            .locator("#log")
            .count()
            .catch(() => 0)
        ) {
          page = candidate;
          break;
        }
      }
      if (!page) await wait(100);
    }
    assert.ok(page, "Main Talking WebView did not load");
    page.setDefaultTimeout(5000);
    page.on("pageerror", (err) => console.error(err.message));
    await page.locator("#log .entry").first().waitFor({ state: "attached" });
    await page.waitForFunction(
      () => document.querySelector("#status span")?.style.opacity === "1",
    );
    await page.mouse.move(10, 80);
    await page.locator("#input").focus();
    assert.equal(
      await page
        .locator("#input")
        .evaluate((e) => getComputedStyle(e).outlineStyle),
      "none",
    );
    assert.ok(await page.locator(".composer:focus-within").count());
    await wait(350);
    await page.screenshot({ path: "target/window.png" });
    await page.locator("#maxWin").click();
    await page.locator("#maxWin.restore").waitFor();
    await page.locator("#maxWin").click();
    await page.locator("#maxWin:not(.restore)").waitFor();
    assert.match(await page.locator("#log").textContent(), /F8/);
    bridge = spawn(path.join(dir, "talking-bridge.exe"), ["--mcp"], {
      env,
      windowsHide: true,
    });
    const reader = require("node:readline")
      .createInterface({ input: bridge.stdout })
      [Symbol.asyncIterator]();
    let i = 0;
    async function rpc(method, params) {
      bridge.stdin.write(
        JSON.stringify({ jsonrpc: "2.0", id: ++i, method, params }) + "\n",
      );
      const msg = JSON.parse((await reader.next()).value);
      assert.equal(msg.id, i);
      if (msg.result?.isError) throw Error(msg.result.content[0].text);
      return msg.result;
    }
    const tool = async (name, args = {}) =>
      (await rpc("tools/call", { name, arguments: args })).structuredContent;
    await rpc("initialize", { protocolVersion: "2025-11-25" });
    assert.equal((await rpc("tools/list")).tools.length, 17);
    assert.equal((await tool("status")).auto, false);
    assert.ok((await tool("list_sources")).files["native/src/main.rs"]);
    await assert.rejects(tool("read_source", { path: "../private" }));
    const settings = tool("update_settings", { changes: { wake: "Комета" } });
    await page.locator("#allow").click();
    assert.equal((await settings).applied, true);
    assert.equal(await page.locator("#word").textContent(), "Комета");
    const rejected = tool("update_settings", {
      changes: { wake: "Отказ" },
    }).then(
      () => false,
      (e) => {
        console.log("MCP decision", e.message);
        return /did not allow this step/.test(e.message);
      },
    );
    await page.locator("#deny").click();
    assert.ok(await rejected);
    assert.equal((await tool("status")).settings.wake, "Комета");
    await page.click("#micSetup");
    await page.locator("#editWake").click();
    await page.locator("#wakeInput").fill("Орбита");
    await page.locator("#haltInput").fill("Орбита, отбой");
    await page.locator("#phrases button").click();
    await page.locator("#phrases").waitFor({ state: "hidden" });
    assert.equal(await page.locator("#word").textContent(), "Орбита");
    assert.equal(await page.locator("#voice").isChecked(), false);
    await page.locator("#settings").click();
    await page.click("[data-section=permissions]");
    await page.locator("[name=no_edit]").check();
    await page.locator("#options button.primary").click();
    await page.locator("#options").waitFor({ state: "hidden" });
    assert.equal((await tool("status")).settings.no_edit, true);
    // English comes first. The choice is applied at once and stored.
    assert.equal(await page.locator("#sendLabel").textContent(), "Run");
    for (const [language, label] of [
      ["ru", "Выполнить"],
      ["en", "Run"],
    ]) {
      await page.locator("#settings").click();
      await page.locator("[name=language]").selectOption(language);
      await page.locator("#options button.primary").click();
      await page.locator("#options").waitFor({ state: "hidden" });
      await page.locator("#sendLabel").getByText(label).waitFor();
      const file = path.join(temp, "Talking", "settings.json");
      assert.equal(JSON.parse(fs.readFileSync(file)).language, language);
    }
    assert.equal((await tool("status")).settings.halt, "Орбита, отбой");
    await assert.rejects(
      tool("edit_source", {
        path: "native/src/main.rs",
        old: "not-present",
        new: "",
      }),
      /forbidden/,
    );
    await page.locator("[data-mode=window]").click();
    await page.locator("#targetBox").waitFor();
    await page.locator("[data-mode=ubuntu]").click();
    await page.waitForFunction(
      () => document.querySelector("#area").textContent === "Ubuntu",
    );
    assert.equal((await tool("status")).mode, "ubuntu");
    await page.locator("[data-mode=computer]").click();
    await page.locator("#integrations").click();
    assert.match(
      await page.locator("#config").textContent(),
      /talking-bridge.exe/,
    );
    await page.keyboard.press("Escape");
    await page.locator("#micSetup").click();
    await page.locator("#type").selectOption("wifi");
    await page.locator("#wifi").waitFor();
    await page.keyboard.press("Escape");
    await page.locator("#reset").click();
    const run = async (text, expected, limit = 80) => {
      const { task_id } = await tool("run_task", { text });
      for (let i = 0; i < limit; i++) {
        await wait(180);
        const job = await tool("task_result", { task_id });
        if (job.state !== "running") {
          assert.equal(job.text, expected);
          console.log(expected);
          return;
        }
      }
      throw Error("timeout " + text);
    };
    await run("hello", "Local OK");
    const job = await tool("run_task", { text: "slow-task" });
    assert.ok((await tool("cancel_task")).stop_requested);
    let result;
    for (let n = 0; n < 60; n++) {
      result = await tool("task_result", job);
      if (result.state !== "running") break;
      await wait(150);
    }
    assert.equal(result.state, "cancelled");
    const manifest = JSON.parse(
      fs.readFileSync(path.join(dir, "chrome_extension/manifest.json"), "utf8"),
    );
    const id = require("node:crypto")
      .createHash("sha256")
      .update(Buffer.from(manifest.key, "base64"))
      .digest("hex")
      .slice(0, 32)
      .replace(/./g, (x) => String.fromCharCode(97 + parseInt(x, 16)));
    chrome = spawn(
      path.join(dir, "talking-bridge.exe"),
      ["chrome-extension://" + id + "/"],
      { env, windowsHide: true },
    );
    chrome.stdout.on("data", (buf) => {
      const q = JSON.parse(buf.subarray(4));
      const body = Buffer.from(
        JSON.stringify({
          id: q.id,
          result: { url: "about:blank", controls: [], tabs: [] },
        }),
      );
      const header = Buffer.alloc(4);
      header.writeUInt32LE(body.length);
      chrome.stdin.write(Buffer.concat([header, body]));
    });
    await page.locator("#auto").check();
    await wait(250);
    await run("test-web", "Chrome OK");
    await page.locator("[data-mode=computer]").click();
    const asked = await tool("run_task", { text: "test-ask" });
    await page
      .locator("#question h2")
      .getByText("Your help is needed")
      .waitFor();
    await page.locator("#answer").fill("синий");
    await page.locator("#allow").click();
    for (let i = 0; i < 80; i++) {
      await wait(150);
      if ((await tool("task_result", asked)).state !== "running") break;
    }
    assert.equal((await tool("task_result", asked)).text, "Ask OK");
    const steer = await tool("run_task", { text: "test-steer" });
    await wait(900);
    await page.locator("#hold").click();
    await page.locator("#holdLabel").getByText("Resume").waitFor();
    assert.equal((await tool("status")).paused, true);
    await page.locator("#input").fill("другой вариант");
    await page.locator("#send").click();
    for (let i = 0; i < 80; i++) {
      await wait(150);
      if ((await tool("task_result", steer)).state !== "running") break;
    }
    assert.equal((await tool("task_result", steer)).text, "Steer OK");
    form = spawn(
      "powershell.exe",
      [
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-Command",
        fs
          .readFileSync(path.join(__dirname, "../test-window.ps1"), "utf8")
          .replace(
            "[void]$form.ShowDialog()",
            "$form.Add_Shown({$form.ShowInTaskbar=$true; $form.Visible=$true; [Console]::WriteLine($form.Handle) }); [void]$form.ShowDialog()",
          ),
      ],
      { windowsHide: true },
    );
    form.stdout.on("data", (d) => console.log("form handle", d.toString()));
    form.stderr.on("data", (d) => console.log(d.toString()));
    await wait(2500);
    await page.locator("[data-mode=window]").click();
    for (let n = 0; n < 10; n++) {
      await wait(350);
      if (
        (await page.locator("#target option").allTextContents()).some((t) =>
          t.includes("Talking Test Only"),
        )
      )
        break;
      if (n === 9)
        throw Error(
          "test form missing " +
            form.exitCode +
            " " +
            (await page.locator("#target option").count()),
        );

      await page.locator("#refresh").click();
    }
    const target = (
      await page.locator("#target option").allTextContents()
    ).find((t) => t.includes("Talking Test Only"));
    await page.locator("#target").selectOption({ label: target });
    await wait(200);
    const selected = (await tool("status")).target;
    assert.equal(selected.pid, form.pid);
    const capture = require("node:child_process").spawnSync(
      path.join(dir, "talking.exe"),
      ["--capture=" + selected.h],
      { env, windowsHide: true, timeout: 8000 },
    );
    assert.equal(capture.stdout.subarray(1, 4).toString(), "PNG");
    await run("test-form", "Windows OK");
    if (process.argv.includes("--vm")) {
      await page.locator("[data-mode=ubuntu]").click();
      await wait(200);
      await run("test-ubuntu", "Ubuntu OK", 850);
      await page.locator("#journal").click();
      await page.locator("#preview").click();
      await page.waitForFunction(
        () => document.querySelector("#viewer img").naturalWidth > 0,
      );
    }
    const second = spawn(path.join(dir, "talking.exe"), [], {
      env,
      windowsHide: true,
    });
    await new Promise((ok, fail) => {
      const timeout = setTimeout(() => {
        second.kill();
        fail(Error("Second instance"));
      }, 3500);
      second.on("exit", () => {
        clearTimeout(timeout);
        ok();
      });
    });
    assert.equal((await tool("status")).connected, true);
    const overlay = browser
      .contexts()[0]
      .pages()
      .find((p) => p.url().includes("overlay"));
    if (overlay)
      console.log("overlay", await overlay.locator("#body").innerText());
    if (overlay)
      await overlay.evaluate(() => document.querySelector(".close").click());
    await wait(650);
    const closing = spawn(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "$p=Get-Process -Id " +
          exe.pid +
          "; $p.MainWindowTitle; if($p.MainWindowTitle -eq 'Talking'){$p.CloseMainWindow()}",
      ],
      { windowsHide: true },
    );
    closing.stdout.on("data", (b) => console.log("close", b.toString()));
    closing.stderr.on("data", (b) => console.error(b.toString()));
    await new Promise((resolve) => closing.on("exit", resolve));
    for (let i = 0; i < 60 && exe.exitCode === null; i++) await wait(100);
    assert.equal(exe.exitCode, 0);
    assert.ok(!fs.existsSync(path.join(temp, "Talking", "native-mcp.json")));
    console.log("Tauri UI and MCP smoke OK");
  } finally {
    form?.kill();
    chrome?.kill();
    bridge?.kill();
    await browser?.close();
    exe.kill();
    await wait(500);
    for (const folder of [dir, temp]) {
      try {
        const verified = fs.realpathSync(folder);
        assert.equal(path.dirname(verified), base);
        assert.match(
          path.basename(verified),
          /^(fixture|talking-check)-[\w-]{6}$/,
        );
        fs.rmSync(verified, { recursive: true, force: true, maxRetries: 3 });
      } catch {
        console.warn("Temporary fixture still in use");
      }
    }
  }
}
main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
