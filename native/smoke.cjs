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
    assert.equal((await rpc("tools/list")).tools.length, 30);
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
    await page.click("[data-section=voice]");
    await page.locator("#listCables").click();
    await page.waitForFunction(
      () =>
        document.querySelector("#cables").options.length > 1 ||
        document.querySelector("#routeState").textContent.length > 0,
    );
    const outputs = await page.locator("#cables option").count();
    if (outputs === 1)
      assert.equal(
        await page.locator("#routeState").textContent(),
        "No virtual cable found",
      );
    assert.equal(await page.locator("#cables").inputValue(), "");
    assert.equal(await page.locator("#endVoice").isVisible(), false);
    console.log("Virtual output discovery OK", outputs - 1);
    // Explicit, local-only diagnostic. Run outside calls with a dedicated cable.
    if (process.argv.includes("--cable-check")) {
      await page.locator("#callGuide summary").click();
      await page.waitForFunction(
        () => document.querySelector("#driverInfo").textContent.length > 0,
      );
      const info = await page.locator("#driverInfo").innerText();
      assert.match(info, /VB-CABLE is ready/);
      assert.ok(await page.locator("#driverInstall").isHidden());
      await page.locator("#driverTest").click();
      await page.waitForFunction(
        () => document.querySelector("#testPeak").value > 0,
        null,
        { timeout: 8500 },
      );
      await page.waitForFunction(
        () =>
          document
            .querySelector("#testResult")
            .textContent.includes("confirmed"),
        null,
        { timeout: 8500 },
      );
      console.log(await page.locator("#testResult").innerText());
      await page
        .locator("#cables")
        .selectOption("CABLE Input (VB-Audio Virtual Cable)");
      await page.locator("#routeVoice").click();
      await page.waitForFunction(() =>
        document
          .querySelector("#routeState")
          .textContent.includes("CABLE Input"),
      );
      await page.locator("#stopVoice").click();
      await page.locator("#stopVoice").waitFor({ state: "hidden" });
      await page.locator("#routeVoice").click();
      await page.waitForFunction(() =>
        document
          .querySelector("#routeState")
          .textContent.includes("CABLE Input"),
      );
      await page.locator("#options button.primary").click();
      await page.locator("#panel").waitFor({ state: "hidden" });
      await page.locator("#endVoice").click();
      await page.locator("#endVoice").waitFor({ state: "hidden" });
      console.log("Cable wizard, signal meter and stop OK");
      return;
    }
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
    const scopedTab = {
      tab: 123,
      title: "Example",
      origin: "https://example.test",
      document: "doc-123",
    };
    let fieldValue = "";
    function scopedReply(q) {
      if (q.action === "parallel_tabs") return { tabs: [scopedTab] };
      if (q.action === "parallel_bind") return scopedTab;
      assert.equal(q.tab, 123);
      assert.equal(q.document, "doc-123");
      if (q.op === "fill") {
        assert.equal(q.stamp, "stamp-123");
        fieldValue = q.text;
        return { ...scopedTab, verified: true };
      }
      assert.equal(q.op, "inspect");
      return {
        ...scopedTab,
        stamp: "stamp-123",
        body: "Example",
        controls: [[0, "INPUT Query"]],
      };
    }
    const pendingFill = new Promise((resolve) => (releaseFill = resolve));
    chrome.stdout.on("data", (buf) => {
      const q = JSON.parse(buf.subarray(4));
      if (series) series.push(q.request);
      const body = Buffer.from(
        JSON.stringify({
          id: q.id,
          result: q.request.action.startsWith("parallel_")
            ? scopedReply(q.request)
            : q.request.action === "guide_tab"
              ? guideTab
              : q.request.more
                ? { partial: true, valueVerified: true }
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
          # The system menu exposes thread-dependent UIA runtime IDs.
          # Keep the fixture focused on its own controls.
          $form.ControlBox=$false
          $other.ControlBox=$false
          $other.Text=$form.Text
          $editor=New-Object Windows.Forms.TextBox
          $editor.AccessibleName='Test entry'
          $editor.Add_MouseWheel({param($sender,$eventArgs) [Console]::WriteLine("gesture wheel " + $eventArgs.Delta)})
          $other.Controls.Add($editor)
          $private=New-Object Windows.Forms.TextBox
          $private.UseSystemPasswordChar=$true
          $private.Top=45
          $private.Text='hidden-fixture'
          $private.AccessibleName='Secret entry'
          $other.Controls.Add($private)
          $idle=New-Object Windows.Forms.Button
          $idle.Text='Idle'
          $idle.Top=40
          $idle.Add_Click({[Console]::WriteLine('idle-click')})
          $idle.Add_MouseDown({param($sender,$eventArgs) [Console]::WriteLine("gesture idle " + $eventArgs.Button)})
          $form.Controls.Add($idle)
          $menu=New-Object Windows.Forms.Button
          $menu.Text='Menu'
          $menu.Top=80
          $form.Controls.Add($menu)
          $timer=New-Object Windows.Forms.Timer
          $timer.Interval=650
          $timer.Add_Tick({$timer.Stop();$menu.Text='Preferences'})
          $menu.Add_Click({[Console]::WriteLine('menu-click');$timer.Start()})
          $query=New-Object Windows.Forms.TextBox
          $query.Top=190
          $query.AccessibleName='Query'
          $form.Controls.Add($query)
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
              if ($request -eq 'selection') {
                [Console]::WriteLine("gesture selected [" + $editor.SelectedText + "]")
                $editor.Select(3,0)
              } elseif ($request -eq 'reset') {$stepButton.Text='Open options'} elseif ($request -eq 'check') {$option.Checked=$true} else {$stepButton.PerformClick()}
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
    const gestures = [];
    require("node:readline")
      .createInterface({ input: form.stdout })
      .on("line", (value) => {
        if (value.startsWith("gesture ")) return gestures.push(value);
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
    {
      const launch = async (value) => {
        await page.locator("#input").fill(value);
        await page.locator("#parallelStart").click();
        await page
          .locator("#question")
          .getByText(new RegExp(value))
          .first()
          .waitFor();
        await page.locator("#allow").click();
        await page.locator("#question").waitFor({ state: "hidden" });
      };
      await launch("desktop cancel");
      assert.ok(await page.locator("#parallelStart").isDisabled());
      assert.equal((await tool("list_workspaces")).workspaces.length, 0);
      await page
        .locator("#target")
        .selectOption({ label: twins.find((t) => t !== target) });
      await launch("desktop finish");
      const jobs = page.locator("#parallelJobs>div");
      assert.equal(await jobs.count(), 2);
      await jobs
        .filter({ hasText: "desktop cancel" })
        .locator("button")
        .click();
      await page.locator("#latest.cancelled").waitFor();
      await page.locator("#parallelJobs").waitFor({ state: "hidden" });
      await page
        .locator("#latest.done")
        .getByText(/desktop finish/)
        .waitFor();
      await page.locator("#target").selectOption({ label: target });
      await wait(250);
      console.log("Parallel desktop jobs and independent cancellation OK");
      const folder = path.join(temp, "parallel-folder");
      fs.mkdirSync(folder);
      fs.writeFileSync(path.join(folder, "notes.txt"), "test note");
      await page.locator("#scope").selectOption("files");
      await page.locator("#folderPath").fill(folder);
      await launch("Check blocked");
      await page
        .locator("#latest.error")
        .getByText(/File editing is disabled/)
        .waitFor();
      await page.locator("#parallelJobs").waitFor({ state: "hidden" });
      assert.ok(!fs.existsSync(path.join(folder, "blocked.txt")));
      const setEditBlocked = async (no_edit) => {
        const request = tool("update_settings", { changes: { no_edit } });
        await page.locator("#allow").click();
        assert.equal((await request).applied, true);
        await page.locator("#question").waitFor({ state: "hidden" });
      };
      await setEditBlocked(false);
      await page.locator("#scope").selectOption("chrome");
      await page.locator("#tabChoice").selectOption("123");
      await launch("Check tab");
      await page.locator("#scope").selectOption("files");
      await page.locator("#folderPath").fill(folder);
      await launch("Check folder");
      const remaining = ["notes.txt", "result.txt", "parallel input"];
      while (remaining.length) {
        await page.waitForFunction(
          (labels) => {
            const dialog = document.querySelector("#question");
            return (
              (dialog.open &&
                labels.some((label) => dialog.innerText.includes(label))) ||
              document.querySelector("#parallelJobs").hidden
            );
          },
          remaining,
          { timeout: 12000 },
        );
        const approval = await page.locator("#question").innerText();
        const match = remaining.findIndex((label) => approval.includes(label));
        assert.ok(match >= 0, await page.locator("#log").textContent());
        console.log("Reviewing", remaining.splice(match, 1)[0]);
        await page.locator("#allow").click();
      }
      await page
        .locator("#parallelJobs")
        .waitFor({ state: "hidden", timeout: 12000 });
      assert.equal(fieldValue, "parallel input");
      assert.equal(
        fs.readFileSync(path.join(folder, "result.txt"), "utf8"),
        "TEST NOTE",
      );
      assert.equal(
        fs.readFileSync(path.join(folder, "notes.txt"), "utf8"),
        "test note",
      );
      await page.locator("#scope").selectOption("window");
      await page.locator("#addSource").click();
      await page
        .locator("#input")
        .fill('Create a joint report from Example in "' + folder + '"');
      await page.locator("#suggestPlan").click();
      await page
        .locator("#planSources button")
        .nth(2)
        .waitFor({ timeout: 5000 });
      assert.equal(await page.locator("#planSources button").count(), 3);
      async function runJoint(output, replay) {
        await page.locator("#parallelStart").click();
        const reviews = [
          ...(replay ? [] : ["Send the task and resource names"]),
          "Run the plan",
          "Send window",
          "Send page text",
          "Send file names",
          ...(replay ? [] : ["Send failed step", "Approve replacement step"]),
          "joint.txt",
        ];
        while (reviews.length) {
          await page.waitForFunction(
            (labels) => {
              const dialog = document.querySelector("#question");
              return (
                dialog.open &&
                labels.some((label) => dialog.innerText.includes(label))
              );
            },
            reviews,
            { timeout: 12000 },
          );
          const approval = await page.locator("#question").innerText();
          const pos = reviews.findIndex((label) => approval.includes(label));
          const label = reviews.splice(pos, 1)[0];
          console.log("Plan review", label);
          if (replay && label === "Run the plan") {
            await page.locator("#stepButtons button").nth(2).click();
            await page
              .locator("#stepInstruction")
              .fill("Write edited joint report");
            await page.locator("#saveStep").click();
            await page.locator("#editStep").waitFor({ state: "hidden" });
            reviews.push("Apply plan changes");
          }
          if (label === "Apply plan changes")
            assert.ok(approval.includes("Write edited joint report"));
          if (label === "Approve replacement step") {
            assert.match(approval, /Try existing report.*Write joint report/);
            reviews.push("Send file names");
          }
          if (label === "Send file names") {
            assert.ok(
              approval.includes(
                reviews.includes("Send failed step")
                  ? "Try existing report"
                  : replay
                    ? "Write edited joint report"
                    : "Write joint report",
              ),
            );
          }
          if (label === "Run the plan") {
            assert.ok(
              approval.includes("Uses results from steps [1, 2]"),
              approval,
            );
            assert.ok(!fs.existsSync(path.join(output, "joint.txt")));
          }
          if (label === "joint.txt")
            assert.ok(approval.includes("Read window / Example"));
          await page.locator("#allow").click();
        }
        await page
          .locator("#parallelJobs")
          .waitFor({ state: "hidden", timeout: 12000 });
        await page
          .locator("#latest.done")
          .getByText(/Joint report complete/)
          .waitFor({ timeout: 10000 });
        assert.equal(
          fs.readFileSync(path.join(output, "joint.txt"), "utf8"),
          "Read window / Example",
        );
      }
      await runJoint(folder, false);
      assert.equal(
        fs.readFileSync(path.join(folder, "notes.txt"), "utf8"),
        "test note",
      );
      await page.locator("#savePlan").click();
      await page.locator("#loadPlan").waitFor();
      const libraryFile = path.join(temp, "Talking", "plans.json");
      const stored = JSON.parse(fs.readFileSync(libraryFile, "utf8"));
      assert.equal(stored[0].steps[2].task, "Write joint report");
      assert.doesNotMatch(
        JSON.stringify(stored),
        /doc-123|Read window \/ Example|Report written/,
      );
      await page.locator("#loadPlan").click();
      await page.locator("#cancelTemplate").waitFor();
      if (await page.locator("#planSources button").count())
        await page.locator("#planSources button").first().click();
      await page.locator("#scope").selectOption("window");
      await page.locator("#addSource").click();
      await page.locator("#scope").selectOption("chrome");
      await page.locator("#tabChoice").selectOption("123");
      await page.locator("#addSource").click();
      const second = path.join(temp, "replay");
      fs.mkdirSync(second);
      await page.locator("#scope").selectOption("files");
      await page.locator("#folderPath").fill(second);
      await page.locator("#addSource").click();
      await runJoint(second, true);
      await page.locator("#forgetPlan").click();
      await page.locator("#loadPlan").waitFor({ state: "hidden" });
      assert.deepEqual(JSON.parse(fs.readFileSync(libraryFile, "utf8")), []);
      console.log("Plan matching, repair, replay and deletion OK");
      await page.locator("#scope").selectOption("window");
      console.log("Joint window, tab and file plan OK");
      await setEditBlocked(true);
      console.log("Parallel Chrome and folder plans OK");
    }
    {
      const twins = (await tool("list_windows")).windows.filter(
        (w) => w.pid === form.pid,
      );
      assert.equal(twins.length, 2);
      const bind = ({ h, pid }) => tool("create_workspace", { h, pid });
      const { workspace } = await bind(selected);
      const other = await bind(twins.find((w) => w.h !== selected.h));
      assert.equal((await tool("list_workspaces")).workspaces.length, 2);
      await page.locator("#releaseSpaces").waitFor();
      const plans = [];
      for (const [w, text] of [
        [workspace, "parallel one"],
        [other.workspace, "parallel two"],
      ]) {
        const ticket = await tool("plan_window", { workspace: w, text });
        plans.push([ticket, text]);
        await page
          .locator("#question")
          .getByText(new RegExp(text))
          .first()
          .waitFor();
        await page.locator("#allow").click();
      }
      for (const [ticket] of plans)
        assert.equal(
          (await tool("window_plan_status", ticket)).state,
          "running",
        );
      await assert.rejects(
        tool("window_plan_status", { workspace, plan: plans[1][0].plan }),
        /Unknown plan/,
      );
      await assert.rejects(
        tool("plan_window", { workspace, text: "collision" }),
        /busy/,
      );
      await page
        .locator("#question")
        .getByText(/verified planner value/)
        .first()
        .waitFor();
      await page.locator("#allow").click();
      for (const [ticket, text] of plans) {
        let result;
        for (let i = 0; i < 100; i++) {
          result = await tool("window_plan_status", ticket);
          if (result.state !== "running") break;
          await wait(100);
        }
        assert.equal(result.state, "done", JSON.stringify(result));
        assert.equal(result.text, text);
        assert.equal(result.steps, text === "parallel one" ? 1 : 0);
      }
      const outsider = require("node:child_process").spawnSync(
        path.join(dir, "talking-bridge.exe"),
        ["--mcp"],
        {
          env,
          windowsHide: true,
          encoding: "utf8",
          timeout: 5000,
          input:
            JSON.stringify({
              jsonrpc: "2.0",
              id: 1,
              method: "tools/call",
              params: { name: "inspect_window", arguments: { workspace } },
            }) + "\n",
        },
      );
      assert.equal(JSON.parse(outsider.stdout).result.isError, true);
      const inspect = () => tool("inspect_window", { workspace });
      const snap = await inspect();
      const open = snap.controls.find((c) => c.name === "Open options");
      assert.ok(open.actions.includes("click"));
      const { cursor } = await tool("create_cursor", {
        workspace,
        x: 50,
        y: 55,
      });
      const secondPointer = await tool("create_cursor", {
        workspace,
        x: 90,
        y: 100,
      });
      await tool("move_cursor", { workspace, cursor, x: 75, y: 65 });
      const active = (await tool("list_workspaces")).workspaces.find(
        (w) => w.workspace === workspace,
      );
      assert.deepEqual(
        active.cursors.map((c) => c.x).sort((a, b) => a - b),
        [75, 90],
      );
      const layer = browser
        .contexts()[0]
        .pages()
        .find((p) => p.url().includes("agents.html"));
      await layer.locator("body > div").nth(1).waitFor({ state: "attached" });
      await assert.rejects(
        tool("move_cursor", {
          workspace: other.workspace,
          cursor,
          x: 12,
          y: 12,
        }),
      );
      await assert.rejects(
        tool("move_cursor", { workspace, cursor, x: -1, y: 0 }),
      );
      await tool("destroy_cursor", { workspace, cursor: secondPointer.cursor });
      assert.equal(
        (
          await tool("watch_window", {
            workspace,
            revision: snap.revision,
            timeout_ms: 250,
          })
        ).changed,
        false,
      );
      const press = (revision) =>
        tool("window_action", {
          workspace,
          revision,
          element: open.element,
          action: "click",
          cursor,
        });
      const preview = await tool("window_action", {
        workspace,
        revision: snap.revision,
        action: "click",
        element: open.element,
        dry_run: true,
      });
      assert.equal(preview.dispatched, false);
      assert.equal(preview.target.name, "Open options");
      assert.ok((await tool("list_tasks")).tasks.length > 0);
      const denied = assert.rejects(press(snap.revision));
      await page.locator("#deny").click();
      await denied;
      assert.equal(clicks.length, 0);
      const before = await inspect();
      const approved = tool("window_action", {
        workspace,
        revision: before.revision,
        action: "click",
        element: open.element,
        cursor,
        expect: "Apply options",
      });
      const [approvedResult] = await Promise.all([
        approved,
        page.locator("#allow").click(),
      ]);
      assert.equal(approvedResult.outcome, "verified");
      await assert.rejects(press(before.revision));
      await wait(300);
      assert.deepEqual(clicks, ["step-click"]);
      const changedView = await inspect();
      assert.ok(changedView.controls.some((c) => c.name === "Apply options"));
      const watching = tool("watch_window", {
        workspace,
        revision: changedView.revision,
        timeout_ms: 3000,
      });
      await wait(300);
      fs.writeFileSync(path.join(temp, "user-step"), "reset");
      const fresh = await watching;
      assert.ok(
        fresh.changed && fresh.controls.some((c) => c.name === "Open options"),
      );
      await assert.rejects(press(changedView.revision));
      const idle = fresh.controls.find((c) => c.name === "Idle").bounds;
      await tool("move_cursor", {
        workspace,
        cursor,
        x: idle.x + 8,
        y: idle.y + 8,
      });
      const gesture = {
        workspace,
        cursor,
        revision: fresh.revision,
        action: "point",
      };
      assert.match(
        (await tool("window_action", { ...gesture, dry_run: true })).gesture,
        /Idle/,
      );
      assert.equal(gestures.length, 0);
      await assert.rejects(
        tool("window_action", {
          ...gesture,
          dry_run: true,
          action: "drag",
          x2: -1,
          y2: 40,
        }),
      );
      await assert.rejects(
        tool("window_action", {
          ...gesture,
          dry_run: true,
          action: "scroll",
          dy: 0,
        }),
      );
      const pendingPoint = tool("window_action", gesture);
      const [pendingPointResult] = await Promise.all([
        pendingPoint,
        page.locator("#allow").click(),
      ]);
      assert.equal(pendingPointResult.dispatched, true);
      assert.deepEqual(gestures, ["gesture idle Left"]);
      await assert.rejects(tool("window_action", gesture));
      const otherView = () =>
        tool("inspect_window", { workspace: other.workspace });
      const start = await otherView();
      assert.doesNotMatch(JSON.stringify(start), /Secret entry|hidden-fixture/);
      const entry = start.controls.find((c) => c.actions.includes("fill"));
      assert.ok(entry, JSON.stringify(start));
      const otherAction = async (view, action, fields = {}) => {
        const pending = tool("window_action", {
          workspace: other.workspace,
          revision: view.revision,
          action,
          ...fields,
        });
        const [result] = await Promise.all([
          pending.catch((cause) => {
            throw new Error("Window action failed: " + action, { cause });
          }),
          page.locator("#allow").click(),
        ]);
        return result;
      };
      assert.equal(
        (
          await otherAction(start, "fill", {
            element: entry.element,
            text: "fixture",
          })
        ).dispatched,
        true,
      );
      const { x, y, height } = entry.bounds;
      const rowY = y + Math.floor(height / 2);
      const pointer = await tool("create_cursor", {
        workspace: other.workspace,
        x: x + 2,
        y: rowY,
      });
      const drag = { cursor: pointer.cursor, x2: x + 70, y2: rowY };
      const ready = await otherView();
      await assert.rejects(
        tool("window_action", {
          workspace: other.workspace,
          revision: ready.revision,
          action: "point",
          cursor,
          dry_run: true,
        }),
      );
      // Check the selection held by the field after dispatch. MouseUp can
      // also fire on capture loss and does not prove a range was selected.
      const attempts = Number(process.env.TALKING_DRAG_TRIALS || 3);
      assert.ok(Number.isInteger(attempts) && attempts > 0);
      const selections = () =>
        gestures.filter((v) => v.startsWith("gesture selected "));
      for (let n = 0; n < attempts; n++) {
        const reverse = n % 2 === 1;
        const x1 = reverse ? drag.x2 : x + 2;
        const x2 = reverse ? x + 2 : drag.x2;
        if (n)
          await tool("move_cursor", {
            workspace: other.workspace,
            cursor: pointer.cursor,
            x: x1,
            y: rowY,
          });
        const current = n ? await otherView() : ready;
        const result = await otherAction(current, "drag", {
          ...drag,
          x2,
        }).catch(async (error) => {
          console.log(
            "Trial",
            n + 1,
            JSON.stringify(current),
            JSON.stringify(await otherView()),
          );
          throw error;
        });
        assert.equal(result.dispatched, true);
        assert.equal(result.outcome, "verified");
        fs.writeFileSync(path.join(temp, "user-step"), "selection");
        for (let i = 0; i < 80 && selections().length <= n; i++) await wait(25);
        assert.equal(selections().length, n + 1);
      }
      console.log("Verified text selections", selections().length);
      assert.deepEqual(
        selections(),
        Array(attempts).fill("gesture selected [fixture]"),
        JSON.stringify(gestures),
      );
      assert.equal(
        (
          await otherAction(await otherView(), "scroll", {
            cursor: pointer.cursor,
            dy: 1,
          })
        ).dispatched,
        true,
      );
      assert.ok(
        gestures.includes("gesture wheel -120"),
        JSON.stringify(gestures),
      );
      const positions = (await tool("list_workspaces")).workspaces;
      assert.equal(
        positions.find((w) => w.workspace === workspace).cursors[0].x,
        idle.x + 8,
      );
      assert.equal(
        positions.find((w) => w.workspace === other.workspace).cursors[0].x,
        attempts % 2 ? drag.x2 : x + 2,
      );
      await tool("close_workspace", { workspace });
      console.log("Coordinate click, text selection, scroll and isolation OK");
      assert.equal(
        (await otherAction(await otherView(), "minimize")).outcome,
        "verified",
      );
      assert.equal(
        (await otherAction(await otherView(), "restore")).outcome,
        "verified",
      );
      await page.locator("#releaseSpaces").click();
      await page.locator("#releaseSpaces").waitFor({ state: "hidden" });
      await assert.rejects(otherView());
      await layer.locator("body > div").first().waitFor({ state: "detached" });
      await assert.rejects(inspect());
      assert.equal((await tool("list_workspaces")).workspaces.length, 0);
      clicks.length = 0;
      console.log(
        "MCP workspaces, cursor separation, snapshots, watch and stale actions OK",
      );
    }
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
      /Cannot verify the action. Stopped before repeating it|Результат действия не подтверждён. Повтор остановлен/,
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
    const resetWalk = async () => {
      const file = path.join(temp, "user-step");
      fs.writeFileSync(file, "reset");
      for (let i = 0; i < 100 && fs.existsSync(file); i++) await wait(25);
      assert.ok(!fs.existsSync(file), "Fixture did not process reset");
    };
    await resetWalk();
    await openMemory();
    await page.locator("#lessons").getByText("Show steps").click();
    for (const n of [1, 2]) {
      for (let i = 0; i < 60 && (await tool("status")).guideStep !== n; i++)
        await wait(100);
      assert.equal(
        (await tool("status")).guideStep,
        n,
        await page.locator("#latest").textContent(),
      );
      assert.equal(clicks.filter((c) => c === "step-click").length, n + 1);
      await arrow.waitFor({ state: "attached" });
      fs.writeFileSync(path.join(temp, "user-step"), "");
    }
    await page
      .locator("#latest")
      .getByText(/End of walkthrough/)
      .waitFor({ timeout: 8000 });
    assert.equal(clicks.filter((c) => c === "step-click").length, 4);
    const execute = async () => {
      await resetWalk();

      await openMemory();
      await page.locator("#lessons").getByText("Run steps").click();
      await page
        .locator("#question")
        .getByText(/Run step 1\/2/)
        .first()
        .waitFor();
    };
    await execute();
    await page.locator("#deny").click();
    await page.locator("#deny").waitFor({ state: "hidden" });
    assert.equal(clicks.filter((c) => c === "step-click").length, 4);
    await execute();
    fs.writeFileSync(path.join(temp, "user-step"), "");
    for (
      let i = 0;
      i < 40 && clicks.filter((c) => c === "step-click").length === 4;
      i++
    )
      await wait(100);
    await page.locator("#allow").click();
    await page
      .locator("#latest")
      .getByText(/control is missing or ambiguous/)
      .waitFor();
    assert.equal(clicks.filter((c) => c === "step-click").length, 5);
    await execute();
    await page.locator("#allow").click();
    await page
      .locator("#question")
      .getByText(/Run step 2\/2/)
      .first()
      .waitFor();
    await page.locator("#allow").click();
    await page
      .locator("#latest")
      .getByText(/Steps completed/)
      .waitFor({ timeout: 8000 });
    assert.equal(clicks.filter((c) => c === "step-click").length, 7);
    assert.equal((await tool("status")).walk, false);
    await openMemory();
    await resetWalk();
    await page.locator(".routeActions summary").click();
    await page
      .getByPlaceholder("Fill first · field label")
      .first()
      .fill("Query");
    await page
      .getByPlaceholder("Only if visible · exact label")
      .nth(1)
      .fill("Missing");
    await page.getByText("Save run settings").click();
    await page.getByPlaceholder("Value for this run").fill("ephemeral-test");
    await page.locator("#lessons").getByText("Run steps").click();
    for (const pattern of [/Fill field/, /Run step 1/]) {
      await page.locator("#question").getByText(pattern).first().waitFor();
      await page.locator("#allow").click();
    }
    await page
      .locator("#latest")
      .getByText(/Steps completed/)
      .waitFor();
    assert.equal(clicks.filter((c) => c === "step-click").length, 8);
    assert.ok(!fs.readFileSync(memoryFile, "utf8").includes("ephemeral-test"));
    await openMemory();
    await page.locator("#lessons").getByText("Forget").click();
    await page.locator("#emptyMemory").waitFor();
    assert.deepEqual(JSON.parse(fs.readFileSync(memoryFile, "utf8")), []);
    await page.locator("#panel .close").first().click();
    console.log(
      "Save, replay, deny, reject stale approval, execute and forget OK",
    );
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
