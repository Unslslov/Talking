import "@fontsource-variable/onest";
import "./app.css";
import "./overlay.css";
import { dressed } from "./theme";
import { rich } from "./rich";
import { setVolume } from "./sound";
import { setLanguage, tr } from "./lang";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
const $ = (s: string) => document.querySelector<HTMLElement>(s)!;
const clamp = (v: number, min: number, max: number) =>
  Math.max(min, Math.min(v, max));
let key = "",
  timer = 0,
  /** Milliseconds an answer has left. A question has no limit. */
  left: number | null = null,
  since = 0,
  over = false;
/** The time on screen grows with the text and stands while the mouse is here. */
function run() {
  clearTimeout(timer);
  if (left === null || over) return;
  since = Date.now();
  timer = window.setTimeout(() => close(), left);
}
function hold() {
  if (over) return;
  over = true;
  clearTimeout(timer);
  // After the mouse leaves there is a moment to come back.
  if (left !== null) left = Math.max(left - (Date.now() - since), 1500);
}
document.documentElement.addEventListener("mousemove", hold);
document.documentElement.addEventListener("mouseleave", () => {
  over = false;
  run();
});
async function close(reply = "") {
  clearTimeout(timer);
  left = null;
  over = false;
  await invoke("command", {
    op: key === "open" ? (reply ? "open" : "hide") : key ? "reply" : "hide",
    args: { text: reply, key },
  });
}
dressed(() => {});
$(".close").onclick = () => close();
$("#no").onclick = () => close();
$("#yes").onclick = () => close("yes");
$("#always").onclick = () => close("always");
$("#everything").onclick = () => close("all");
void listen<{
  text: string;
  key: string;
  title: string;
  language: string;
  volume: string;
  offer: { site: boolean } | null;
}>("notice", ({ payload }) => {
  over = false;
  key = payload.key;
  setLanguage(payload.language);
  setVolume(Number(payload.volume) || 0);
  $("h3").textContent =
    payload.title || (key ? tr("Allow this action?") : tr("Reply"));
  if (key) $("#body").textContent = payload.text;
  else $("#body").replaceChildren(rich(payload.text));
  $("#body").scrollTop = 0;
  // "open" only brings the main window forward, the answer is given there.
  const visit = key === "open";
  $("#no").hidden = visit;
  const offer = visit || !key ? null : payload.offer;
  $("#always").hidden = $("#everything").hidden = !offer;
  $("#everything").textContent = offer?.site
    ? tr("Everything on this site, always")
    : tr("Everything in this program, always");
  $("#yes").textContent = visit ? tr("Answer") : tr("Allow");
  $(".row").hidden = !key;
  left = key ? null : clamp(6000 + 60 * payload.text.length, 8000, 60000);
  run();
});
