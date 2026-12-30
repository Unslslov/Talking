import { chromium, native } from "./lib.mjs";
import { readFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
const ext = join(native, "../chrome_extension"),
  dist = join(native, "../store");
const logo = readFileSync(join(native, "icons/logo.svg"), "utf8");
const manifest = JSON.parse(readFileSync(join(ext, "manifest.json")));
const browser = await chromium.launch();
const canvas = await browser.newPage();
const css =
  '<style>*{box-sizing:border-box}body{margin:0;background:radial-gradient(ellipse at 75% 30%,#39324f,#101226 80%);color:#fafaff;font:22px "Segoe UI",sans-serif}main{display:flex;align-items:center;justify-content:center;height:100vh;gap:12%}h1{font-size:62px;line-height:1.04;letter-spacing:-2px;margin:26px 0}section{width:440px}p{color:#d4d0e7;font-size:26px;line-height:1.4}img{border-radius:16px;box-shadow:0 12px 64px #090b18}svg{width:88px}b{font-size:34px;letter-spacing:-1px}</style>';
try {
  mkdirSync(join(ext, "icons"), { recursive: true });
  for (const size of [16, 32, 48, 128]) {
    await canvas.setViewportSize({ width: size, height: size });
    await canvas.setContent(
      "<style>body{margin:0;display:grid;place-items:center;height:100vh}svg{width:88%}</style>" +
        logo,
    );
    await canvas.screenshot({
      path: join(ext, "icons", size + ".png"),
      omitBackground: true,
    });
  }
  await canvas.setViewportSize({ width: 440, height: 280 });
  await canvas.setContent(css + "<main>" + logo + "<b>Talking</b></main>");
  await canvas.screenshot({ path: join(dist, "promo.png") });
  for (const lang of ["en", "ru"]) {
    const profile = mkdtempSync(join(tmpdir(), "talking-store-"));
    const ctx = await chromium.launchPersistentContext(profile, {
      channel: "chromium",
      locale: lang,
      args: [
        "--lang=" + lang,
        "--disable-extensions-except=" + ext,
        "--load-extension=" + ext,
      ],
    });
    try {
      const worker =
        ctx.serviceWorkers()[0] ??
        (await ctx.waitForEvent("serviceworker", { timeout: 8000 }));
      const popup = await ctx.newPage();
      await popup.setViewportSize({ width: 334, height: 480 });
      await popup.goto(
        new URL(worker.url()).origin.replace(
          "null",
          worker.url().split("/worker.js")[0],
        ) + "/popup.html",
      );
      await popup.waitForSelector("button:enabled");
      const heading = await popup.locator("h1").innerText();
      const messages = JSON.parse(
        readFileSync(join(ext, "_locales", lang, "messages.json")),
      );
      assert.equal(heading, messages.name.message);
      const height = await popup
        .locator("button")
        .evaluate((e) => Math.ceil(e.getBoundingClientRect().bottom + 20));
      const shot = await popup.screenshot({
        clip: { x: 0, y: 0, width: 334, height },
      });
      await canvas.setViewportSize({ width: 1280, height: 800 });
      const title = lang === "ru" ? "Твой Chrome" : "Your Chrome";
      const text =
        lang === "ru"
          ? "Подключи профиль к Talking для Windows. Доступ к сайтам можно отключить в любой момент."
          : "Connect your profile to Talking for Windows. Turn off website access whenever you choose.";
      await canvas.setContent(
        css +
          "<main><section>" +
          logo +
          "<h1>" +
          title +
          "</h1><p>" +
          text +
          '</p></section><img src="data:image/png;base64,' +
          shot.toString("base64") +
          '"></main>',
      );
      await canvas.screenshot({ path: join(dist, "access-" + lang + ".png") });
    } finally {
      await ctx.close();
      rmSync(profile, { recursive: true, force: true });
    }
  }
} finally {
  await browser.close();
}
console.log("Verified extension popup", manifest.version);
