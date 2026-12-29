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
    await page.locator("#panel .close").first().click();
    await page.locator("#panel").waitFor({ state: "hidden" });
    await page.locator("#micSetup").click();
    await page.locator("#type").selectOption("wifi");
    await page.locator("#wifi").waitFor();
    await page.locator("#panel .close").first().click();
    await page.locator("#panel").waitFor({ state: "hidden" });
    await page.locator("#reset").click();
    const run = async (text, expected, limit = 80) => {
      const { task_id } = await tool("run_task", { text });
      for (let i = 0; i < limit; i++) {
        await wait(180);
        const job = await tool("task_result", { task_id });
        if (job.state !== "running") {
          assert.equal(job.text, expected);
          // The ACP fixture sends usage_update for context only.
          assert.ok(job.metrics.calls.length > 0);
          assert.equal(job.metrics.known, 0);
          assert.equal(job.metrics.tokens, null);
          assert.ok(job.metrics.calls.every((c) => c.kind === "harness"));
          if (text === "test-form") {
            assert.ok(job.metrics.captured > 0);
            assert.ok(job.metrics.sent > 0);
          }
          console.log(expected);
          return;
        }
      }
      throw Error(
        "timeout " +
          text +
          " · " +
          (await page.locator("#log .entry").last().textContent()),
      );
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
    assert.ok(Array.isArray(result.metrics.calls));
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
    let guideTab, series, releaseFill;
    const pendingFill = new Promise((resolve) => (releaseFill = resolve));
    chrome.stdout.on("data", (buf) => {
      const q = JSON.parse(buf.subarray(4));
      if (series) series.push(q.request);
      const body = Buffer.from(
        JSON.stringify({
          id: q.id,
          result:
            q.request.action === "guide_tab"
              ? guideTab
              : q.request.more
                ? { partial: true }
                : {
                    version: manifest.version,
                    guide: true,
                    url: "about:blank",
                    controls: series
                      ? [
                          [0, "INPUT"],
                          [1, "BUTTON Apply"],
                        ]
                      : [],
                    viewStamp: "fixture-view",
                    tabs: [],
                  },
        }),
      );
      const header = Buffer.alloc(4);
      header.writeUInt32LE(body.length);
      const reply = () => chrome.stdin.write(Buffer.concat([header, body]));
      if (series && q.request.action === "fill") pendingFill.then(reply);
      else reply();
    });
    await page.locator("#auto").check();
    await wait(250);
    await run("test-web", "Chrome OK");
    series = [];
    const editing = await tool("run_task", { text: "test-web-series" });
    for (let i = 0; i < 80 && !series.some((q) => q.action === "fill"); i++)
      await wait(100);
    assert.equal(
      series.find((q) => q.action === "fill")?.expectedView,
      "fixture-view",
      JSON.stringify(series),
    );
    await page.locator("#input").fill("другой вариант");
    await page.locator("#send").click();
    await wait(350);
    releaseFill();
    for (let i = 0; i < 80; i++) {
      await wait(150);
      if ((await tool("task_result", editing)).state !== "running") break;
    }
    assert.equal((await tool("task_result", editing)).text, "Series cancelled");
    assert.equal(
      series.some((q) => ["click", "batch"].includes(q.action)),
      false,
    );
    series = undefined;
    console.log("Chrome correction OK");
    await page.locator("[data-mode=computer]").click();
    if (process.argv.includes("--guide-chrome")) {
      const isolated = await chromium.launch({
        headless: false,
        args: [
          "--force-renderer-accessibility=complete",
          "--window-position=20,20",
          "--window-size=700,580",
        ],
      });
      try {
        const site = await isolated.newPage();
        await site.setContent(
          '<title>Talking Guide Only</title><button onclick="document.title=123">Verify</button>',
        );
        guideTab = {
          id: 123,
          document: "isolated",
          title: "Talking Guide Only",
        };
        await page.locator("#guide").check();
        await site.bringToFront();
        // Keep only this disposable test window visible. The agent itself
        // must never lift an obscured window while guiding.
        const session = await isolated.newBrowserCDPSession();
        const { processInfo } = await session.send("SystemInfo.getProcessInfo");
        const pid = processInfo.find((p) => p.type === "browser").id;
        assert.ok(Number.isInteger(pid));
        require("node:child_process").execFileSync(
          "powershell.exe",
          [
            "-NoProfile",
            "-Command",
            `Add-Type -Name GuideTest -Namespace Fixture -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr h, System.IntPtr order,int x,int y,int w,int height,uint flags);'
          $w=Get-Process -Id ${pid}
          if ($w.MainWindowTitle -notlike 'Talking Guide Only*') { throw 'Fixture missing' }
          if (![Fixture.GuideTest]::SetWindowPos($w.MainWindowHandle,[IntPtr](-1),0,0,0,0,19)) { throw 'Fixture not visible' }`,
          ],
          { windowsHide: true },
        );
        await wait(500);
        const task = await tool("run_task", { text: "guide-chrome" });
        let report;
        for (let i = 0; i < 100; i++) {
          await wait(150);
          report = await tool("task_result", task);
          if (report.state !== "running") break;
        }
        assert.equal(report.text, "Guide OK", JSON.stringify(report));
        assert.equal(await site.title(), guideTab.title);
        const hints = browser
          .contexts()[0]
          .pages()
          .find((p) => p.url().includes("hints"));
        await hints
          .locator("svg g")
          .first()
          .waitFor({ state: "attached", timeout: 3000 });
        guideTab = { ...guideTab, id: 124, document: "replaced" };
        await hints
          .locator("svg g")
          .first()
          .waitFor({ state: "detached", timeout: 3000 });
        await site.setContent(`<title>Talking Guide Only</title>
          <button onclick="this.hidden=true;document.querySelector('div').hidden=false">Open options</button>
          <div hidden role="menu"><button onclick="document.title=123">Apply options</button></div>`);
        await page.locator("#guide").check();
        await page.locator("#walk").check();
        await wait(250);
        await site.bringToFront();
        const walkthrough = await tool("run_task", { text: "walk-options" });
        for (const n of [1, 2]) {
          for (let i = 0; i < 80 && (await tool("status")).guideStep !== n; i++)
            await wait(150);
          assert.equal(
            (await tool("status")).guideStep,
            n,
            JSON.stringify(await tool("task_result", walkthrough)),
          );
          await hints.locator("svg g").first().waitFor({ state: "attached" });
          if (n === 1) await site.getByText("Open options").click();
        }
        assert.equal(await site.title(), guideTab.title);
        guideTab = { ...guideTab, id: 125, document: "another" };
        for (let i = 0; i < 60; i++) {
          await wait(150);
          report = await tool("task_result", walkthrough);
          if (report.state !== "running") break;
        }
        assert.equal(report.state, "error");
        assert.equal(report.metrics.captured, 0);
        await hints.locator("svg g").first().waitFor({ state: "detached" });
        console.log("Chrome walkthrough and tab switch OK");
      } finally {
        await isolated.close();
      }
    }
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
    const changed = await tool("task_result", steer);
    assert.equal(changed.text, "Steer OK");
    assert.ok(changed.metrics.calls.some((c) => c.purpose === "remark"));
    let formHandle;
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
            `$other=New-Object Windows.Forms.Form
          $other.Text=$form.Text
          $idle=New-Object Windows.Forms.Button
          $idle.Text='Idle'
          $idle.Top=40
          $idle.Add_Click({[Console]::WriteLine('idle-click')})
          $form.Controls.Add($idle)
          $menu=New-Object Windows.Forms.Button
          $menu.Text='Menu'
          $menu.Top=80
          $form.Controls.Add($menu)
          $timer=New-Object Windows.Forms.Timer
          $timer.Interval=650
          $timer.Add_Tick({$timer.Stop();$menu.Text='Preferences'})
          $menu.Add_Click({[Console]::WriteLine('menu-click');$timer.Start()})
          $stepButton=New-Object Windows.Forms.Button
          $stepButton.Top=120
          $stepButton.Width=125
          $stepButton.Text='Open options'
          $stepButton.Add_Click({
            [Console]::WriteLine('step-click')
            if ($stepButton.Text -eq 'Open options') {$stepButton.Text='Apply options'}
            else {$stepButton.Text='Saved'}
          })
          $form.Controls.Add($stepButton)
          $option=New-Object Windows.Forms.CheckBox
          $option.Top=155
          $option.Text='Enabled'
          $form.Controls.Add($option)
          $userTimer=New-Object Windows.Forms.Timer
          $userTimer.Interval=100
          $userTimer.Add_Tick({
            if ([IO.File]::Exists($env:TALKING_TEST_STEP)) {
              $request=[IO.File]::ReadAllText($env:TALKING_TEST_STEP)
              [IO.File]::Delete($env:TALKING_TEST_STEP)
              if ($request -eq 'reset') {$stepButton.Text='Open options'} elseif ($request -eq 'check') {$option.Checked=$true} else {$stepButton.PerformClick()}
            }
          })
          $userTimer.Start()
          $form.StartPosition='Manual'
          $form.Location=New-Object Drawing.Point(28,85)
          $form.TopMost=$true
          $form.Add_Shown({
            $form.ShowInTaskbar=$true
            $form.Visible=$true
            $other.StartPosition='Manual'
            $other.Location=New-Object Drawing.Point(28,410)
            $other.Show()
            $form.TopMost=$true
            $form.BringToFront()
            [Console]::WriteLine($form.Handle)
          })
          [void]$form.ShowDialog()`,
          ),
      ],
      {
        windowsHide: true,
        env: {
          ...process.env,
          TALKING_TEST_STEP: path.join(temp, "user-step"),
        },
      },
    );
    const clicks = [];
    form.stdout.on("data", (d) => {
      const value = d.toString().trim();
      if (value.endsWith("-click")) clicks.push(value);
      else formHandle = Number(value);
    });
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
    const twins = (
      await page.locator("#target option").allTextContents()
    ).filter((t) => t.includes("Talking Test Only"));
    assert.equal(twins.length, 2);
    const target = twins.find((t) => t.endsWith("#" + formHandle));
    assert.ok(target, "identical windows have distinct handles");
    await page.locator("#target").selectOption({ label: target });
    await wait(200);
    await page.locator("#refresh").click();
    await wait(200);
    const selected = (await tool("status")).target;
    assert.equal(selected.pid, form.pid);
    assert.equal(selected.h, formHandle);
    const capture = require("node:child_process").spawnSync(
      path.join(dir, "talking.exe"),
      ["--capture=" + selected.h],
      { env, windowsHide: true, timeout: 8000 },
    );
    assert.equal(capture.stdout.subarray(1, 4).toString(), "PNG");
    for (const text of ["guide-refuse", "guide-correction", "guide-show"]) {
      await page.locator("#guide").check();
      await wait(200);
      assert.equal((await tool("status")).guide, true);
      const job = await tool("run_task", { text });
      if (text === "guide-correction") {
        await wait(400);
        assert.equal((await tool("status")).guide, true);
        await page.locator("#input").fill("нажми сам");
        await page.locator("#send").click();
      }
      let result;
      for (let n = 0; n < 100; n++) {
        await wait(160);
        result = await tool("task_result", job);
        if (result.state !== "running") break;
      }
      assert.equal(
        result.state,
        text === "guide-show" ? "done" : "error",
        JSON.stringify(result),
      );
      assert.equal(result.metrics.calls[0].purpose, "guide");
      assert.equal(result.metrics.captured, 0);
      assert.equal(result.metrics.sent, 0);
      if (text === "guide-show") assert.equal(result.text, "Guide OK");
      else
        assert.match(
          result.text,
          /only explain and point|можно только объяснить/,
        );
      assert.equal((await tool("status")).guide, false);
    }
    const marks = browser
      .contexts()[0]
      .pages()
      .find((p) => p.url().includes("hints"));
    await marks
      .locator("svg g")
      .first()
      .waitFor({ state: "attached", timeout: 3000 });
    const wipe = await tool("run_task", { text: "убери рисунок" });
    assert.equal((await tool("task_result", wipe)).metrics.calls.length, 0);
    await marks
      .locator("svg g")
      .first()
      .waitFor({ state: "detached", timeout: 3000 });
    console.log("Guide read-only OK");
    const loop = await tool("run_task", { text: "test-form-loop" });
    let outcome;
    for (let n = 0; n < 100; n++) {
      await wait(180);
      outcome = await tool("task_result", loop);
      if (outcome.state !== "running") break;
    }
    assert.equal(outcome.state, "error", JSON.stringify(outcome));
    assert.match(
      outcome.text,
      /interface did not change|Интерфейс не изменился/,
    );
    assert.deepEqual(clicks, ["idle-click"]);
    await run("test-form-delay", "Menu OK");
    assert.deepEqual(clicks, ["idle-click", "menu-click"]);
    console.log("Loop and delayed menu OK");
    const beginWalk = async (text) => {
      await page.locator("#guide").check();
      await page.locator("#walk").check();
      for (let i = 0; i < 30 && !(await tool("status")).walk; i++)
        await wait(100);
      assert.equal((await tool("status")).walk, true);
      const job = await tool("run_task", { text });
      await page.locator("#guideNext").waitFor({ timeout: 10000 });
      return job;
    };
    const finishWalk = async (job) => {
      for (let i = 0; i < 90; i++) {
        const r = await tool("task_result", job);
        if (r.state !== "running") return r;
        await wait(120);
      }
      throw Error(
        "Walk timeout " +
          (await page.locator("#log").textContent()).slice(-800),
      );
    };
    const arrow = marks.locator("svg g").first();
    const cancelled = await beginWalk("walk-stop");
    await arrow.waitFor({ state: "attached" });
    await tool("cancel_task");
    assert.equal((await finishWalk(cancelled)).state, "cancelled");
    await arrow.waitFor({ state: "detached" });
    const manual = await beginWalk("walk-manual");
    await page.locator("#guideNext").click();
    await page.locator("#answer").fill("Confirmed locally");
    await page.locator("#allow").click();
    assert.equal((await finishWalk(manual)).text, "Manual OK");
    const checkbox = await beginWalk("walk-check");
    await arrow.waitFor({ state: "attached" });
    fs.writeFileSync(path.join(temp, "user-step"), "check");
    assert.equal((await finishWalk(checkbox)).text, "Toggle OK");
    const guided = await beginWalk("walk-options");
    for (const n of [1, 2]) {
      for (let i = 0; i < 90 && (await tool("status")).guideStep !== n; i++)
        await wait(120);
      assert.equal((await tool("status")).guideStep, n);
      await arrow.waitFor({ state: "attached" });
      assert.equal(clicks.filter((c) => c === "step-click").length, n - 1);
      fs.writeFileSync(path.join(temp, "user-step"), "");
    }
    const completed = await finishWalk(guided);
    assert.equal(completed.text, "Walk OK");
    assert.equal(completed.metrics.captured, 0);
    assert.equal(
      completed.metrics.calls.filter((c) => c.purpose === "guide").length,
      3,
    );
    assert.equal(clicks.filter((c) => c === "step-click").length, 2);
    assert.equal((await tool("status")).walk, false);
    await arrow.waitFor({ state: "detached" });
    console.log("Step-by-step, manual check and stop OK");
    const memoryFile = path.join(temp, "Talking", "lessons.json");
    assert.equal(fs.existsSync(memoryFile), false);
    await page.locator("#latest").click();
    await page.locator(".saveRoute").click();
    await page
      .getByText("Saved in Memory", { exact: true })
      .waitFor({ timeout: 10000 });
    const memory = JSON.parse(fs.readFileSync(memoryFile, "utf8"));
    assert.equal(memory.length, 1);
    assert.equal(memory[0].how, "Open options → Apply options");
    assert.doesNotMatch(
      JSON.stringify(memory),
      /walk-options|Talking Test Only|Confirmed locally/,
    );
    await page.locator("#closeJournal").click();
    const openMemory = async () => {
      await page.locator("#settings").click();
      await page.locator('[data-section="memory"]').click();
    };
    fs.writeFileSync(path.join(temp, "user-step"), "reset");
    await openMemory();
    await page.locator("#lessons").getByText("Show steps").click();
    for (const n of [1, 2]) {
      for (let i = 0; i < 60 && (await tool("status")).guideStep !== n; i++)
        await wait(100);
      assert.equal((await tool("status")).guideStep, n);
      assert.equal(clicks.filter((c) => c === "step-click").length, n + 1);
      await arrow.waitFor({ state: "attached" });
      fs.writeFileSync(path.join(temp, "user-step"), "");
    }
    await page
      .locator("#latest")
      .getByText(/End of walkthrough/)
      .waitFor({ timeout: 8000 });
    assert.equal(clicks.filter((c) => c === "step-click").length, 4);
    await openMemory();
    await page.locator("#lessons").getByText("Forget").click();
    await page.locator("#emptyMemory").waitFor();
    assert.deepEqual(JSON.parse(fs.readFileSync(memoryFile, "utf8")), []);
    await page.locator("#panel .close").first().click();
    console.log("Save, replay and forget OK");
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
