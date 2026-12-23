import "@fontsource-variable/onest";
import "./style.css";
import "./overlay.css";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
const $ = (s: string) => document.querySelector<HTMLElement>(s)!;
let key = "",
  timer = 0;
async function close(yes = false) {
  clearTimeout(timer);
  await invoke("command", {
    op: key === "open" ? (yes ? "open" : "hide") : key ? "reply" : "hide",
    args: { text: yes ? "yes" : "", key },
  });
}
$(".close").onclick = () => close();
$("#no").onclick = () => close();
$("#yes").onclick = () => close(true);
void listen<{ text: string; key: string; title: string }>(
  "notice",
  ({ payload }) => {
    clearTimeout(timer);
    key = payload.key;
    $("h3").textContent =
      payload.title || (key ? "Разрешить действие?" : "Ответ");
    $("#body").textContent = payload.text;
    $("#body").scrollTop = 0;
    // "open" only brings the main window forward, the answer is given there.
    const visit = key === "open";
    $("#no").hidden = visit;
    $("#yes").textContent = visit ? "Ответить" : "Разрешить";
    $(".row").hidden = !key;
    if (!key) timer = window.setTimeout(() => close(), 22000);
  },
);
