import "@fontsource-variable/onest";
import "./app.css";
import { cableLevel, stopVoice } from "./call";
// The language comes first: the stage reads the greeting from the page.
import { flat, rich } from "./rich";
import { language, setLanguage, tr } from "./lang";
import { appearing, setCaption, setMood, setWords } from "./stage";
import { flow } from "./flow";
import { play, promised, setVolume, type Sound } from "./sound";
import { dressed, wear, type Theme, type Wrong } from "./theme";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { coin, Wheel, type Face, type Model } from "./coins";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  createIcons,
  List,
  Pause,
  Play,
  Monitor,
  PanelsTopLeft,
  Box,
  Mic,
  Minus,
  Copy,
  SquarePen,
  SlidersHorizontal,
  Plug,
  Settings,
  RefreshCw,
  Square,
  ChevronDown,
  Trash2,
  X,
  QrCode,
  Pencil,
  Ear,
  AudioLines,
  Zap,
  ArrowUp,
  ChevronRight,
  Palette,
  Sparkles,
  MousePointer2,
  ShieldCheck,
  Brain,
} from "lucide";
import QRCode from "qrcode";
createIcons({
  icons: {
    List,
    Monitor,
    PanelsTopLeft,
    Box,
    Minus,
    Copy,
    SquarePen,
    SlidersHorizontal,
    Pause,
    Play,
    Mic,
    Plug,
    Settings,

    RefreshCw,
    Square,
    ChevronDown,
    Trash2,
    X,
    QrCode,
    Pencil,
    Ear,
    AudioLines,
    Zap,
    ArrowUp,
    ChevronRight,
    Palette,
    Sparkles,
    MousePointer2,
    ShieldCheck,
    Brain,
  },
});
const $ = <T extends HTMLElement = HTMLElement>(selector: string) =>
  document.querySelector<T>(selector)!;
const el = (id: string) => $("#" + id),
  field = (id: string) => $<HTMLInputElement>("#" + id),
  select = (id: string) => $<HTMLSelectElement>("#" + id);
const btn = (id: string) => $<HTMLButtonElement>("#" + id);
const text = (id: string, v: string) => (el(id).textContent = v);
const call = <T = unknown>(op: string, args: unknown = {}) =>
  invoke<T>("command", { op, args });
type Target = { h: number; pid: number; name: string; monitor: string };
type Options = {
  engine: string;
  hex_model: string;
  hex_language: string;
  model: string;
  wake: string;
  halt: string;
  language: string;
  [key: string]: boolean | string;
};
type OutputSession = {
  mode?: string;
  mic?: boolean;
  results?: string[];
  key: string;
  label: string;
  lines: string[];
  ready: boolean;
  asking: boolean;
};
let output: OutputSession | null = null;
type State = {
  draftPlan?: { id: string; task: string };
  speaking: boolean;
  guide: boolean;
  walk: boolean;
  guideStep: number;
  workspaces: number;
  parallel?: {
    key: string;
    name: string;
    task: string;
    steps: number;
    stopping?: boolean;
    revision?: number;
    workflow?: {
      task: string;
      source: string;
      state: string;
      needs: number[];
    }[];
    h?: number;
    pid?: number;
    tab?: number;
    folder?: string;
  }[];
  mode: string;
  auto: boolean;
  paused: boolean;
  /** The user may speak without the wake word now. */
  chat: boolean;
  named: boolean;
  /** A phrase is being judged: it may be not for Talking. */
  stray: boolean;
  busy: boolean;
  mic: string;
  models: string[];
  modelName: string;
  settings: Options;
  target: Target | null;
  session: string | null;
  usage: { used: number; size: number } | null;
  keys: { own: string; services: Service[] };
  direct: boolean;
  speech: boolean;
  built: boolean;
  speechSource: string;
  bridge: string;
  extension: string;
};
const modes: Record<string, string[]> = {
  computer: ["My Computer", "Windows and your Chrome · Automatic"],
  window: ["Single window", "Access to the selected Windows window only"],
  ubuntu: ["Ubuntu", "A temporary desktop without network access"],
};
const panel = $<HTMLDialogElement>("#panel"),
  leaving = $<HTMLDialogElement>("#leaving"),
  question = $<HTMLDialogElement>("#question"),
  input = $<HTMLTextAreaElement>("#input");
let state: State,
  targets: Target[] = [],
  source = "pc",
  dictated = "",
  message = "",
  words = "",
  ready = 0,
  dialog = "",
  key = "",
  saved = "",
  doing = "",
  finish = "",
  ended = 0;
function log(v: string, kind = "") {
  const row = document.createElement("div"),
    time = document.createElement("time"),
    content = document.createElement("span");
  row.className = "entry " + kind;
  time.textContent = new Date().toLocaleTimeString(
    language() === "ru" ? "ru-RU" : "en-GB",
  );
  const step = kind
    ? null
    : /^(?:Step|Шаг) (\d+)\/\d+ · (.*) · (?:action|действие) ([\d.]+) [sс] · (?:model|модель) ([\d.]+) [sс]$/s.exec(
        v,
      );
  if (step) {
    row.classList.add("step");
    const no = document.createElement("b"),
      spent = document.createElement("small");
    no.textContent = step[1];
    spent.textContent = tr("{} + {} s", step[3], step[4]);
    spent.title = tr("Action {} s, model reply {} s", step[3], step[4]);
    content.append(no, " " + step[2], spent);
  } else {
    if (
      /^(Automatically|Checking the type|Heard|Автоматически|Определяю|Услышал) /.test(
        v,
      )
    )
      row.classList.add("quiet");
    if (kind === "done") content.replaceChildren(rich(v));
    else content.textContent = v;
  }
  row.append(time, content);
  const list = el("log");
  list.append(row);
  while (list.childElementCount > 400) list.firstElementChild?.remove();
  list.scrollTop = list.scrollHeight;
  // The card keeps the task itself, not what is added to it.
  const added = kind === "task" && /^(Change|Уточнение) · /.test(v);
  if (["task", "say", "done", "error", "cancelled"].includes(kind) && !added) {
    const card = btn("latest");
    card.hidden = false;
    card.className = kind;
    card.querySelector("time")!.textContent = time.textContent.slice(0, 5);
    card.querySelector("b")!.textContent = {
      task: tr("Task"),
      say: tr("Reply"),
      done: tr("Done"),
      error: tr("Failed"),
      cancelled: tr("Stopped"),
    }[kind]!;
    card.querySelector("span")!.textContent = kind === "done" ? flat(v) : v;
  }
  return row;
}
function fail(e: unknown) {
  if (panel.open) text("message", String(e));
  else log(String(e), "error");
}
function on(id: string, fn: () => unknown, event = "click") {
  el(id).addEventListener(event, async () => {
    try {
      await fn();
    } catch (e) {
      fail(e);
      if (state) render(state);
    }
  });
}
function options(node: HTMLSelectElement, items: string[]) {
  node.replaceChildren(...items.map((v) => new Option(v, v)));
}
const mark = flow($("nav"));
function open(id: string, title: string) {
  dialog = id;
  for (const child of panel.querySelectorAll<HTMLElement>(
    ":scope > [id]:not(#message)",
  ))
    child.hidden = child.id !== id;
  text("message", "");
  text("panelTitle", title);
  if (!panel.open) {
    panel.showModal();
    void play("open");
  }
}
panel
  .querySelectorAll(".close")
  .forEach((b) => b.addEventListener("click", leave));
/** Closes the window, but asks first if Settings have changes to lose. */
function leave() {
  if (dialog !== "options" || !unsaved()) return panel.close();
  leaving.returnValue = "";
  leaving.showModal();
  void play("open");
}
/** The dark area around a window belongs to the window, only its box does not. */
function outside(e: MouseEvent) {
  const box = panel.getBoundingClientRect();
  return (
    e.target === panel &&
    (e.clientX < box.left ||
      e.clientX > box.right ||
      e.clientY < box.top ||
      e.clientY > box.bottom)
  );
}
// Selecting text may end outside, so the press has to begin there too.
let pressed = false;
panel.addEventListener("pointerdown", (e) => {
  pressed = e.button === 0 && outside(e);
});
panel.addEventListener("click", (e) => {
  if (pressed && dialog === "options" && outside(e)) leave();
  pressed = false;
});
// The browser lets a page hold back only the first Escape, but every key.
panel.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || dialog !== "options") return;
  e.preventDefault();
  if (!e.repeat) leave();
});
on("leaveBack", () => leaving.close());
on("leaveDrop", () => {
  leaving.close("drop");
  panel.close();
});
on("leaveSave", () => {
  leaving.close("save");
  form.requestSubmit();
});
leaving.addEventListener("close", () => {
  // Otherwise Settings close as well and make this sound themselves.
  if (!leaving.returnValue) void play("close");
});
panel.addEventListener("close", () => {
  if (panel.open) return;
  void play("close");
  if (dialog === "pinBox" && state.mic)
    void call("audio", { mode: "off" }).catch(fail);
  field("code").value = "";
  if (dialog === "sources") void call("closeDownload").catch(fail);
  dialog = "";
  el("qr").hidden = true;
});
const win = getCurrentWindow();
on("minWin", () => win.minimize());
on("maxWin", () => win.toggleMaximize());
on("closeWin", () => win.close());
async function syncFrame() {
  const max = await win.isMaximized();
  const b = btn("maxWin");
  b.classList.toggle("restore", max);
  b.ariaLabel = b.title = max ? tr("Restore") : tr("Maximize");
}
void win.onResized(syncFrame);
void syncFrame();
/** The line of a question that offers to answer by voice. */
function aloud() {
  const on = state.mic === "voice" || state.mic === "answer";
  const box = el("aloud");
  // A confirmation is given by a button only.
  box.hidden = field("answer").hidden || !state.speech;
  box.classList.toggle("live", on);
  box.classList.toggle("heard", on && !!words);
  box.querySelector("span")!.textContent = !on
    ? tr("You can answer by voice")
    : words || message || tr("Say your answer, I’m listening");
  btn("speak").hidden = on;
  field("answer").placeholder = box.hidden
    ? tr("Type your own option")
    : tr("Or type your own option");
}
function status() {
  if (!state) return;
  if (question.open) aloud();
  const phrase =
    words ||
    message ||
    (state.busy && state.mic !== "record"
      ? state.paused
        ? tr("Listening to you")
        : state.stray
          ? tr("I hear you")
          : doing || tr("Thinking it over")
      : state.mic === "record"
        ? tr("Speak, F8 to finish")
        : Date.now() < ended && finish
          ? finish
          : state.mic === "voice"
            ? Date.now() < ready
              ? tr("Listening for a command…")
              : state.chat
                ? tr("I’m listening, go on")
                : tr("Waiting for “{}”", state.settings.wake)
            : tr("What shall we do?"));
  const shown =
    question.open && state.busy ? tr("Your answer is needed") : phrase;
  if (words && shown === words) setWords(words);
  else setCaption(shown);
  setMood(
    question.open || state.paused
      ? "wait"
      : state.busy && !state.stray
        ? "work"
        : state.mic
          ? "listen"
          : "idle",
  );
}
setInterval(status, 300);
type BrowserTab = { tab: number; origin: string; title: string };
let browserTabs: BrowserTab[] = [];
let tabRequest = 0;
const scope = () =>
  state.mode === "window" ? select("scope").value : "window";
const selectedTab = () =>
  browserTabs.find((t) => String(t.tab) === select("tabChoice").value);
async function loadTabs() {
  const request = ++tabRequest;
  const node = select("tabChoice");
  const old = node.value;
  browserTabs = [];
  node.replaceChildren(new Option(tr("Select a Chrome tab…"), ""));
  render(state);
  const tabs = await call<BrowserTab[]>("parallel_tabs");
  if (request !== tabRequest || scope() !== "chrome") return;
  browserTabs = tabs;
  for (const t of tabs)
    node.add(
      new Option(t.title + " · " + t.origin + " · #" + t.tab, String(t.tab)),
    );
  if (tabs.some((t) => String(t.tab) === old)) node.value = old;
  render(state);
}
type Source =
  | { scope: "window"; target: Target }
  | { scope: "chrome"; target: BrowserTab }
  | { scope: "files"; folder: string };
const sources: Source[] = [];
type Hint = { scope: Source["scope"]; name: string; origin: string };
type SavedPlan = { id: string; task: string; hints: Hint[] };
let template: SavedPlan | undefined;
let savedPlans: SavedPlan[] = [];
let matching = false;
let notice = "";
function planMenu(plans: SavedPlan[]) {
  savedPlans = plans;
  select("savedPlans").replaceChildren(
    ...plans.map((p) => new Option(p.task, p.id)),
  );
  for (const id of ["savedPlans", "loadPlan", "forgetPlan"])
    el(id).hidden = !plans.length;
  notice = plans.length ? "" : tr("No saved plans");
  render(state);
}
on("browsePlans", async () => planMenu(await call<SavedPlan[]>("plan_list")));
on("savePlan", async () => {
  const draft = state.draftPlan;
  if (draft) planMenu(await call<SavedPlan[]>("plan_save", { id: draft.id }));
});
on("forgetPlan", async () => {
  const id = select("savedPlans").value;
  if (template?.id === id) exitReplay();
  planMenu(await call<SavedPlan[]>("plan_forget", { id }));
});
function exitReplay() {
  template = undefined;
  notice = "";
  sources.length = 0;
  render(state);
}
on("cancelTemplate", exitReplay);
function planWords(v: string) {
  return (
    v
      .toLowerCase()
      .replace(/ё/g, "е")
      .match(/[\p{L}\d]+/gu) ?? []
  );
}
async function suggest(plan?: SavedPlan) {
  const task = plan?.task ?? input.value.trim();
  if (!task) {
    input.focus();
    return;
  }
  matching = true;
  render(state);
  try {
    const paths = /["«]([a-z]:\\[^"»\r\n]+)["»]|([a-z]:\\[^\s,;"»]+)/gi;
    const terms = new Set(planWords(task.replace(paths, " ")));
    const contains = (v: string) =>
      planWords(v).some((w) => w.length >= 3 && terms.has(w));
    const [windows, tabs, folders] = await Promise.all([
      call<Target[]>("windows"),
      !plan || plan.hints.some((h) => h.scope === "chrome")
        ? call<BrowserTab[]>("parallel_tabs").catch(() => null)
        : [],
      call<Record<string, string>>("plan_folders"),
    ]);
    if (
      state.mode !== "window" ||
      state.guide ||
      state.parallel?.length ||
      (!plan && task !== input.value.trim())
    )
      return;
    const candidates: Source[] = [
      ...(windows ?? []).map((target) => ({
        scope: "window" as const,
        target,
      })),
      ...(tabs ?? []).map((target) => ({ scope: "chrome" as const, target })),
    ];
    function add(source: Source) {
      if (
        sources.length < 6 &&
        !sources.some((s) => identityOf(s) === identityOf(source))
      )
        sources.push(source);
    }
    if (plan) {
      template = plan;
      input.value = task;
      sources.length = 0;
      for (const hint of plan.hints) {
        if (hint.scope === "files") {
          add({ scope: "files", folder: hint.name });
          continue;
        }
        const live = candidates.filter(
          (s) =>
            s.scope === hint.scope &&
            (s.scope === "window"
              ? s.target.name === hint.name
              : s.scope === "chrome" &&
                s.target.origin === hint.origin &&
                s.target.title === hint.name),
        );
        if (live.length !== 1) break;
        add(live[0]!);
      }
      return;
    }
    if (terms.has("word") || terms.has("ворд")) terms.add("winword");
    if (terms.has("блокнот")) terms.add("notepad");
    const found = candidates.filter((s) =>
      s.scope === "window"
        ? contains(s.target.name)
        : s.scope === "chrome" &&
          (contains(s.target.title) ||
            contains(
              s.target.origin
                .replace(/^https?:\/\/(www\.)?/, "")
                .split(".")
                .slice(0, -1)
                .join(" "),
            )),
    );
    const label = (s: Source) =>
      s.scope === "window"
        ? s.target.name
        : s.scope === "chrome"
          ? s.target.origin + " " + s.target.title
          : s.folder;
    for (const c of found)
      if (found.filter((s) => label(s) === label(c)).length === 1) add(c);
    for (const m of task.matchAll(paths))
      add({ scope: "files", folder: m[1] ?? m[2]! });
    if (/рабоч(?:ий стол|ем столе|его стола)/iu.test(task))
      terms.add("desktop");
    const aliases: Record<string, string> = {
      downloads: "downloads загрузки загрузках загрузок",
      desktop: "desktop",
      documents: "documents документы документах документов",
    };
    for (const [key, folder] of Object.entries(folders ?? {}))
      if (folder && contains(aliases[key] ?? ""))
        add({ scope: "files", folder });
    const folder = field("folderPath").value.trim();
    if (folder && contains(folder.split("\\").pop() ?? ""))
      add({ scope: "files", folder });
    notice =
      tr("Check the selection and add missing resources manually.") +
      (tabs ? "" : " " + tr("Chrome unavailable"));
  } finally {
    matching = false;
    render(state);
  }
}
on("suggestPlan", () => suggest());
on("loadPlan", () => {
  const plan = savedPlans.find((p) => p.id === select("savedPlans").value);
  if (plan) return suggest(plan);
});
function currentSource(): Source | undefined {
  if (scope() === "files") {
    const folder = field("folderPath").value.trim();
    return folder ? { scope: "files", folder } : undefined;
  }
  if (scope() === "chrome") {
    const target = selectedTab();
    return target ? { scope: "chrome", target } : undefined;
  }
  return state.target ? { scope: "window", target: state.target } : undefined;
}
function identityOf(s: Source) {
  if (s.scope === "files") return "f:" + s.folder.toLowerCase();
  if (s.scope === "chrome") return "t:" + s.target.tab;
  return "w:" + s.target.h;
}
function describeSource(s: Source) {
  if (s.scope === "files") return s.folder;
  if (s.scope === "chrome")
    return s.target.title + " · " + s.target.origin + " · #" + s.target.tab;
  return s.target.name + " · #" + s.target.h;
}
function sourceTray() {
  const tray = el("planSources");
  tray.hidden = !sources.length;
  tray.replaceChildren(
    ...sources.map((s, i) => {
      const remove = document.createElement("button");
      const name = describeSource(s);
      remove.type = "button";
      remove.disabled = launching;
      remove.textContent = i + 1 + " · " + name + " ×";
      remove.title = tr("Remove") + " · " + name;
      remove.onclick = () => {
        sources.splice(i, template ? sources.length : 1);
        render(state);
      };
      return remove;
    }),
  );
}
function render(next: State) {
  state = next;
  const { settings, mode, busy, mic, auto, usage } = state;
  setLanguage(settings.language);
  if (dialog === "options") {
    speechState();
    hexState();
  }
  text("area", tr(modes[mode][0]));
  text("subtitle", tr(modes[mode][1]));
  text("word", settings.wake);
  outputStatus();
  btn("silence").hidden = !state.speaking;
  btn("releaseSpaces").hidden = !state.workspaces;
  text(
    "releaseSpaces",
    tr("Disconnect MCP workspaces ({})", String(state.workspaces || 0)),
  );
  const plans = state.parallel ?? [];
  const parallel = plans.length > 0;
  const workflow = plans.find((p) => p.workflow);
  const hideTools = mode !== "window" || !!state.guide || parallel;
  if (hideTools) {
    sources.length = 0;
    template = undefined;
    notice = "";
  }
  el("planTools").hidden = hideTools;
  btn("cancelTemplate").hidden = !template;
  input.readOnly = !!template;
  btn("suggestPlan").hidden = !!template;
  btn("savePlan").hidden =
    !state.draftPlan || savedPlans.some((p) => p.id === state.draftPlan?.id);
  btn("savePlan").title =
    tr("Save task, steps and resource names locally") +
    " · " +
    (state.draftPlan?.task ?? "");
  for (const id of [
    "suggestPlan",
    "browsePlans",
    "loadPlan",
    "forgetPlan",
    "savePlan",
    "cancelTemplate",
  ])
    btn(id).disabled = matching || launching || busy;
  const nextHint = template?.hints[sources.length];
  text(
    "planHint",
    template
      ? nextHint
        ? tr("Add next resource") +
          " · " +
          nextHint.scope +
          " · " +
          nextHint.name
        : tr("Check resources before replay")
      : notice,
  );
  const composing = sources.length > 0 || !!template;
  sourceTray();
  el("planSteps").hidden = !workflow?.workflow?.length;
  el("stepButtons").replaceChildren();
  el("stepButtons").hidden = !workflow?.workflow?.some(
    (s) => s.state === "waiting",
  );
  const phases: Record<string, string> = {
    removed: "Removed",
    waiting: "Pending",
    running: "In progress",
    done: "Done",
    error: "Failed",
    skipped: "Skipped",
  };
  el("planSteps").replaceChildren(
    ...(workflow?.workflow ?? []).map((step, i) => {
      const li = document.createElement("li");
      li.dataset.phase = step.state;
      const needs = step.needs.length
        ? " · " + tr("Uses steps {}", step.needs.join(", "))
        : "";
      li.textContent =
        tr(phases[step.state]) +
        " · " +
        step.task +
        needs +
        " — " +
        step.source;
      if (step.state === "waiting" && workflow && !workflow.stopping) {
        const action = () => {
          const b = document.createElement("button");
          b.type = "button";
          b.textContent = tr("Edit step {}", "" + (i + 1));
          b.onclick = () =>
            openStep(
              workflow.key,
              workflow.revision ?? 0,
              i + 1,
              step.task,
              step.source,
            ).catch(fail);
          return b;
        };
        li.append(" ", action());
        el("stepButtons").append(action());
      }
      return li;
    }),
  );
  if (mode !== "window" || state.guide) select("scope").value = "window";
  const kind = scope();
  const extra = kind !== "window";
  select("scope").disabled = busy || !!state.guide;
  select("target").hidden = extra;
  select("tabChoice").hidden = kind !== "chrome";
  field("folderPath").hidden = kind !== "files";
  btn("refresh").hidden = kind === "files";
  const tab = selectedTab();
  const path = field("folderPath").value.trim();
  const taken =
    kind === "chrome"
      ? !tab || plans.some((p) => p.tab === tab.tab)
      : kind === "files"
        ? !path ||
          plans.some((p) => p.folder?.toLowerCase() === path.toLowerCase())
        : !state.target ||
          plans.some(
            (p) => p.h === state.target?.h && p.pid === state.target?.pid,
          );
  const candidate = currentSource();
  const blocked =
    busy ||
    !!state.guide ||
    mic === "record" ||
    !!workflow ||
    launching ||
    matching;
  btn("addSource").hidden = parallel || !!state.guide;
  btn("addSource").disabled =
    blocked ||
    taken ||
    (!!template && nextHint?.scope !== candidate?.scope) ||
    sources.length >= 6 ||
    !candidate ||
    sources.some((s) => identityOf(s) === identityOf(candidate));
  btn("parallelStart").disabled =
    blocked || !!nextHint || (!composing && taken);
  text(
    "parallelStart",
    tr(template ? "Replay plan" : composing ? "Build plan" : "Run in parallel"),
  );
  btn("parallelStart").title = tr(
    composing
      ? "Review the proposed steps before running"
      : "Run independently in the selected window, tab or folder",
  );
  el("targetBox").hidden = mode !== "window" || !!workflow;
  const jobs = el("parallelJobs");
  jobs.hidden = !parallel;
  jobs.replaceChildren(
    ...plans.map((p) => {
      const row = document.createElement("div");
      const title = document.createElement("span");
      const name = plans.some(
        (other) => other.key !== p.key && other.name === p.name,
      )
        ? p.name + " · #" + p.h
        : p.name;
      title.textContent = name + " · " + p.task;
      title.title = title.textContent;
      const steps = document.createElement("small");
      steps.textContent = p.workflow
        ? !p.workflow.length
          ? tr("Planning…")
          : p.workflow.every((v) => v.state === "done")
            ? tr("Combining results…")
            : tr("Completed · {}", p.steps + "/" + p.workflow.length)
        : tr("Verified steps · {}", String(p.steps));
      const stop = document.createElement("button");
      stop.disabled = !!p.stopping;
      stop.type = "button";
      stop.className = "small";
      stop.textContent = tr("Stop");
      stop.setAttribute("aria-label", tr("Stop task in {}", name));
      stop.onclick = () => {
        stop.disabled = true;
        void call("parallel_stop", { key: p.key }).catch((e) => {
          stop.disabled = false;
          fail(e);
        });
      };
      row.append(title, steps, stop);
      return row;
    }),
  );
  const guide = !!state.guide;
  const walk = guide && !!state.walk;
  const waiting = walk && busy && state.guideStep > 0;
  el("walkLabel").hidden = !guide;
  field("walk").checked = walk;
  field("walk").disabled = busy || !guide;
  btn("guideNext").hidden = !waiting;
  field("guide").checked = guide;
  field("guide").disabled =
    busy || parallel || composing || extra || mode === "ubuntu";
  text(
    "guideHint",
    extra
      ? tr("Parallel task · Each write requires approval")
      : mode === "ubuntu"
        ? tr("Available for Windows and Chrome")
        : waiting
          ? tr("Step {} · Your turn", String(state.guideStep))
          : walk
            ? tr("You perform each step")
            : guide
              ? mode === "window"
                ? tr("Selected window · No clicks or typing")
                : tr("Active Chrome tab · No clicks or typing")
              : tr("Explain and point for one task"),
  );
  field("auto").checked = auto;
  field("voice").checked = state.named;
  field("talk").checked = settings.talk === true;
  el("listenMode").title = tr("Listen for {}", settings.wake);
  text("autoLabel", auto ? tr("Auto") : tr("Ask"));
  el("automatic").title = auto
    ? el("warning").textContent!.trim()
    : tr("No confirmations");
  btn("micSetup").title = el("micLabel").textContent!;
  const submitLabel = busy ? tr("Refine") : guide ? tr("Show only") : tr("Run");
  btn("send").title = submitLabel + " · Ctrl + Enter";
  for (const b of document.querySelectorAll<HTMLButtonElement>("[data-mode]")) {
    b.disabled =
      busy ||
      (parallel && b.dataset.mode !== "window") ||
      (guide && b.dataset.mode === "ubuntu");
    b.setAttribute("aria-pressed", String(b.dataset.mode === mode));
    b.classList.toggle("selected", b.dataset.mode === mode);
    if (b.dataset.mode === mode) mark(b);
  }
  setVolume(Number(settings.volume));

  select("target").disabled = busy;
  btn("refresh").disabled = busy;
  $("#model > span").textContent = state.modelName;
  if (shownModel !== settings.model) {
    shownModel = settings.model;
    void badge();
  }
  btn("send").disabled = mic === "record" || parallel || extra || composing;
  text("sendLabel", submitLabel);
  input.placeholder = busy
    ? tr("Refine the task as it runs…")
    : guide
      ? tr("What should I show you?")
      : tr("Type a command or press F8…");
  btn("stop").disabled = !busy && !mic;
  // During a task the floating panel has its own stop.
  btn("stop").hidden = busy || mic !== "record";
  const { paused } = state;
  // Nothing has begun until the phrase turns out to be a request.
  el("dock").hidden = !busy || next.stray;
  el("dock").classList.toggle("paused", paused);
  document.body.classList.toggle("busy", busy);
  text(
    "dockText",
    paused
      ? tr("Listening to you")
      : walk
        ? tr("Step by step")
        : guide
          ? tr("Show only")
          : tr("Working"),
  );
  text("holdLabel", paused ? tr("Resume") : tr("Pause"));
  btn("record").classList.toggle("live", !!mic);
  btn("record").ariaLabel = btn("record").title =
    mic === "voice"
      ? tr("Stop listening")
      : mic === "record"
        ? tr("Finish dictation (F8)")
        : tr("Dictate (F8)");
  // Everything else may be opened and changed while Talking works.
  btn("reset").disabled = busy || parallel || mic === "record";
  field("voice").disabled = mic === "record";
  text(
    "session",
    state.direct
      ? tr("Direct connection")
      : state.session
        ? tr("Session {} · Compaction at 50%", state.session.slice(0, 7))
        : tr("New session"),
  );
  const pct = usage?.size ? (usage.used * 100) / usage.size : 0;
  text(
    "context",
    usage?.used && !usage.size
      ? tr("Context {} tokens", usage.used.toLocaleString(language()))
      : tr("Context {}%", pct.toFixed(1)),
  );
  $<HTMLProgressElement>("progress").value = pct;
  status();
}
let windowRequest = 0;
async function workspace(
  mode = state.mode,
  target = state.target,
  auto = state.auto,
) {
  windowRequest++;
  await call("workspace", {
    mode,
    target: mode === "window" ? target : null,
    auto,
  });
}
async function refresh() {
  const request = ++windowRequest;
  const list = await call<Target[]>("windows");
  if (request !== windowRequest || state.busy) return;
  const previous = state.mode === "window" ? state.target : null;
  const index = list.findIndex(
    (w) => w.h === previous?.h && w.pid === previous.pid,
  );
  const names = list.map((w) => w.name + " · " + w.monitor);
  const seen = new Set<string>(),
    repeated = new Set<string>();
  for (const name of names) {
    if (seen.has(name)) repeated.add(name);
    seen.add(name);
  }
  targets = list;
  const node = select("target");
  node.replaceChildren(
    new Option(tr("Select a window…"), ""),
    ...names.map(
      (name, i) =>
        new Option(
          repeated.has(name) ? name + " · #" + list[i].h : name,
          String(i),
        ),
    ),
  );
  node.selectedIndex = index + 1;
  await workspace("window", list[index] ?? null);
}
for (const b of document.querySelectorAll<HTMLButtonElement>("[data-mode]"))
  b.onclick = async () => {
    try {
      const mode = b.dataset.mode!;
      if (mode !== state.mode) void play("mode");
      if (mode === "window") await refresh();
      else await workspace(mode);
    } catch (e) {
      fail(e);
    }
  };
on(
  "target",
  () =>
    workspace("window", targets[select("target").selectedIndex - 1] ?? null),
  "change",
);
on(
  "scope",
  async () => {
    render(state);
    if (scope() === "chrome") await loadTabs();
  },
  "change",
);
on("tabChoice", () => render(state), "change");
on("folderPath", () => render(state), "input");
on("refresh", () => (scope() === "chrome" ? loadTabs() : refresh()));
const roles: Record<string, [string, string]> = {
  observer: [
    "Observer",
    "Local captions. Only a manual question sends them to the model.",
  ],
  assistant: [
    "Assistant",
    "Say “{}” with a question to send the conversation for an answer.",
  ],
  participant: [
    "Participant",
    "The model receives new speech and decides when to join in.",
  ],
  secretary: [
    "Secretary",
    "The model updates decisions, tasks and deadlines after pauses.",
  ],
  translator: [
    "Translator",
    "The model translates new speech into the interface language.",
  ],
};
let consentModel = "";
function dialogueControls() {
  const mode = select("dialogueMode").value;
  const auto = mode !== "observer";
  const mic = field("dialogueMic");
  if (mode === "assistant") mic.checked = true;
  mic.disabled = mode === "assistant";
  el("dialogueMicHelp").hidden = !mic.checked;
  el("dialogueVoiceBox").hidden = !["assistant", "participant"].includes(mode);
  el("dialogueConsent").hidden = !auto;
  if (consentModel !== state.settings.model) {
    consentModel = state.settings.model;
    field("sceneShare").checked = false;
    field("dialogueShare").checked = false;
  }
  text(
    "dialogueConsentText",
    tr(
      "Automatically send the last 20 lines and previous reply to {} for this session",
      consentModel,
    ),
  );
  text("dialogueHelp", tr(roles[mode][1], state.settings.wake));
  const scene = select("sceneWindow");
  scene.disabled = !!state.settings.no_image;
  if (scene.disabled) scene.value = "";
  el("sceneConsent").hidden = !scene.value;
  btn("outputStart").disabled =
    (!!scene.value && !field("sceneShare").checked) ||
    (auto && !field("dialogueShare").checked) ||
    (mic.checked && !state.chat);
}
for (const id of [
  "dialogueMode",
  "dialogueMic",
  "dialogueShare",
  "dialogueVoice",
]) {
  on(
    id,
    () => {
      if (id !== "dialogueShare") field("dialogueShare").checked = false;
      dialogueControls();
    },
    "change",
  );
}
on("openOutput", () => settings("voice"));
function outputStatus() {
  dialogueControls();
  btn("openOutput").hidden = !output;

  btn("stopOutput").hidden = !output;
  if (output) {
    const role = tr(roles[output.mode ?? "observer"][0]);
    text("openOutput", role + " · " + tr("View captions"));
    text("stopOutput", tr("Computer audio · Stop"));
    btn("stopOutput").title = output.label;
    text(
      "outputLabel",
      role +
        (output.mic ? " + " + tr("Microphone") : "") +
        " · " +
        tr(output.ready ? "Listening to {}" : "Connecting to {}", output.label),
    );
  }
}
function outputView(next: OutputSession | null) {
  if (output?.key !== next?.key) {
    field("dialogueShare").checked = false;
    field("dialogueVoice").checked = false;
    field("sceneShare").checked = false;
    select("sceneWindow").value = "";
    field("speakerLabels").checked = false;
    field("dialogueMic").checked = false;
    select("dialogueMode").value = "observer";
    text("outputAnswer", "");
    field("outputQuestion").value = "";
  }
  output = next;
  const results = el("dialogueResults");
  const content = next?.results?.join("\n\n") ?? "";
  if (results.textContent !== content) {
    results.textContent = content;
    results.scrollTop = results.scrollHeight;
  }
  results.hidden = !content;
  el("dialogueProgress").hidden = !next?.asking;
  outputStatus();
  el("outputSetup").hidden = !!next;
  el("outputLive").hidden = !next;
  const lines = el("outputLines");
  lines.textContent =
    next?.lines.join("\n") || (next ? tr("Waiting for speech…") : "");
  lines.scrollTop = lines.scrollHeight;
  btn("outputAsk").disabled = !next?.lines.length || next.asking;
}
let audioTargets: Target[] = [];
let sceneTargets: Target[] = [];
on(
  "sceneWindow",
  () => {
    field("sceneShare").checked = false;
    dialogueControls();
  },
  "change",
);
on("sceneShare", dialogueControls, "change");
async function outputApps() {
  const targets = (await call<Target[] | null>("windows")) ?? [];
  sceneTargets = targets;
  select("sceneWindow").replaceChildren(
    new Option(tr("No screen sharing"), ""),
    ...targets.map((t, i) => new Option(t.name, String(i))),
  );
  field("sceneShare").checked = false;
  dialogueControls();
  audioTargets = targets.filter(
    (v, i) => targets.findIndex((t) => t.pid === v.pid) === i,
  );
  el("outputWindows").replaceChildren(
    ...audioTargets.map((t, i) => {
      const label = document.createElement("label"),
        box = document.createElement("input");
      box.type = "checkbox";
      box.value = String(i);
      label.append(box, document.createTextNode(t.name + " · " + t.pid));
      return label;
    }),
  );
}
on(
  "outputMode",
  () => {
    el("appSources").hidden = select("outputMode").value === "all";
  },
  "change",
);
on("outputRefresh", outputApps);
on("outputStart", async () => {
  const windows = Array.from(
    document.querySelectorAll<HTMLInputElement>("#outputWindows input:checked"),
    (b) => audioTargets[Number(b.value)],
  );
  const mode = select("dialogueMode").value;
  const mic = field("dialogueMic").checked;
  const share = field("dialogueShare").checked;
  const speak =
    !el("dialogueVoiceBox").hidden && field("dialogueVoice").checked;
  await call("output_start", {
    ...(select("outputMode").value === "all" ? { system: true } : { windows }),
    ...(mic ? { mic } : {}),
    ...(field("speakerLabels").checked ? { speakers: true } : {}),
    ...(select("sceneWindow").value && field("sceneShare").checked
      ? {
          screen: sceneTargets[Number(select("sceneWindow").value)],
          shareScreen: true,
          model: consentModel,
        }
      : {}),
    ...(mode === "observer" ? {} : { mode, share, speak, model: consentModel }),
  });
});
for (const button of ["outputEnd", "stopOutput"])
  on(button, () => call("output_stop"));
on("outputAsk", async () => {
  if (!output) return;
  const question = field("outputQuestion").value.trim();
  if (!question) {
    field("outputQuestion").focus();
    return;
  }
  const reply = await call<{ key: string; text: string }>("output_ask", {
    key: output.key,
    lines: output.lines,
    question,
  });
  if (output?.key === reply.key) text("outputAnswer", reply.text);
});
on("silence", () => call("silence"));
on("releaseSpaces", () => call("release_spaces"));
on("guideNext", () => call("guide_next", { step: state.guideStep }));
on(
  "walk",
  async () => {
    try {
      await call("guide", { on: true, walk: field("walk").checked });
    } catch (error) {
      field("walk").checked = !!state.walk;
      throw error;
    }
  },
  "change",
);
on(
  "guide",
  async () => {
    const node = field("guide");
    try {
      await call("guide", { on: node.checked });
    } catch (error) {
      node.checked = !!state.guide;
      throw error;
    }
  },
  "change",
);
on(
  "auto",
  () => workspace(state.mode, state.target, field("auto").checked),
  "change",
);
/** Voice needs a speech model. Without it the way to get one opens. */
function voiceless() {
  if (state.speech) return false;
  render(state);
  void settings("voice", true).catch(fail);
  return true;
}
async function audio(mode: string) {
  if (mode !== "off" && voiceless()) return;
  ready = 0;
  message = words = "";
  return call("audio", { mode, source });
}
/** Two reasons to listen, each with its own switch. Neither needs the other. */
for (const [id, what] of [
  ["voice", "name"],
  ["talk", "talk"],
])
  on(
    id,
    async () => {
      const on = field(id).checked;
      if (on && voiceless()) return;
      ready = 0;
      message = words = "";
      await call("listen", { what, on, source });
    },
    "change",
  );
on("record", () => audio(state.mic === "voice" ? "off" : "record"));
on("stop", () =>
  // Dictation during a task is dropped alone, the task goes on.
  state.busy && state.mic !== "record" ? call("cancel") : audio("off"),
);
on("hold", () => call(state.paused ? "resume" : "hold"));
on("dockStop", () => call("cancel"));
let launching = false;
on("addSource", () => {
  const source = currentSource();
  if (source && !btn("addSource").disabled) {
    sources.push(source);
    render(state);
  }
});
async function runParallel() {
  const v = input.value.trim();
  if (!v) {
    input.focus();
    return;
  }
  if (launching || btn("parallelStart").disabled) return;
  launching = true;
  try {
    const kind = scope();
    const args =
      kind === "chrome"
        ? { scope: kind, target: selectedTab() }
        : kind === "files"
          ? { scope: kind, folder: field("folderPath").value.trim() }
          : { target: state.target };
    const resources = sources.slice();
    render(state);
    await call("parallel_start", {
      text: v,
      ...(resources.length ? { resources } : args),
      ...(template ? { template: template.id } : {}),
    });
    template = undefined;
    notice = "";
    sources.length = 0;
    if (input.value.trim() === v) input.value = "";
    dictated = "";
  } finally {
    launching = false;
    render(state);
  }
}
on("parallelStart", runParallel);
on("send", async () => {
  if (state.parallel?.length) return;
  const v = input.value.trim();
  if (!v) {
    input.focus();
    return;
  }
  if (state.busy) await call("steer", { text: v });
  else {
    promised();
    await call("submit", {
      text: v,
      voice: v === dictated,
      guide: field("guide").checked,
      walk: field("walk").checked,
    });
  }
  if (input.value.trim() === v) input.value = "";
  dictated = "";
});
on("clear", () => el("log").replaceChildren());
on("reset", async () => {
  await call("reset");
  el("log").replaceChildren();
  btn("latest").hidden = true;
  el("preview").hidden = true;
  log(tr("New session. The history of the previous one is not passed on."));
});
document.addEventListener("keydown", (e) => {
  if (question.open) {
    if (e.key === "Enter" && e.target === field("answer")) btn("allow").click();
    // Any letter goes to the field, though the caret is not there at first.
    else if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.altKey)
      if (!field("answer").hidden) field("answer").focus();
    return;
  }
  if (panel.open || models.open || e.repeat) return;
  if (e.key === "F8" && state.mic !== "voice") {
    e.preventDefault();
    btn("record").click();
  }
  if (e.ctrlKey && e.key === "Enter") {
    e.preventDefault();
    btn(
      scope() !== "window" ||
        state.parallel?.length ||
        template ||
        sources.length
        ? "parallelStart"
        : "send",
    ).click();
  }
  if (e.key === "Escape") btn("stop").click();
});
const form = $<HTMLFormElement>("#settingsForm");
const visited = new Set<string>();
function category(key: string) {
  for (const section of document.querySelectorAll<HTMLElement>(
    "#options [data-page]",
  ))
    section.hidden = section.dataset.page !== key;
  for (const button of document.querySelectorAll<HTMLButtonElement>(
    "[data-section]",
  )) {
    const current = button.dataset.section === key;
    button.ariaPressed = String(current);
    if (current) text("sectionTitle", button.textContent!.trim());
  }
  if (!visited.has(key)) {
    visited.add(key);
    if (key === "voice" && !output) void outputApps().catch(fail);
    if (key === "voice" && state.settings.engine === "hex") void hexLoad();
    if (key === "connections")
      void call<Terminal>("terminal").then(terminal, fail);
  }
  $(".settingsBody").scrollTop = 0;
}
for (const button of document.querySelectorAll<HTMLButtonElement>(
  "[data-section]",
))
  button.onclick = () => category(button.dataset.section!);
form.addEventListener(
  "invalid",
  (event) => {
    const section = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-page]",
    );
    if (section?.hidden) category(section.dataset.page!);
  },
  true,
);

// ---- themes
let worn: Theme = null,
  tried: Theme = null;
function problems(list: Wrong) {
  const words = list
    .slice(0, 4)
    .map((v) => tr(...v))
    .join(" · ");
  if (dialog === "options") text("lookText", words);
  else if (words) log(tr("Theme · {}", words), "error");
}
dressed((wrong, theme) => {
  worn = theme;
  problems(wrong);
  // An agent that has made this theme corrects it by these words.
  void call("worn", {
    id: theme?.id ?? "dark",
    wrong: wrong.map((v) => tr(...v)),
  }).catch(() => {});
  if (state) void badge();
});
async function looks(id: string) {
  type Item = { id: string; name: string; author: string | null };
  const list = await call<Item[] | null>("themes");
  select("look").replaceChildren(
    new Option("Talking", "dark"),
    ...(list ?? []).map(
      (v) => new Option(v.name + (v.author ? " · " + v.author : ""), v.id),
    ),
  );
  select("look").value = id;
  if (!select("look").value) select("look").value = "dark";
}
/** Shows a theme before it is saved. Closing Settings brings the old one back. */
async function tryOn(id: string) {
  const theme = await call<Theme>("theme", { id });
  if (dialog !== "options") return;
  tried = theme;
  problems(wear(theme));
  void badge();
}
function slide() {
  const v = field("volume");
  v.style.setProperty("--part", v.value + "%");
}
on("volume", slide, "input");
on(
  "volume",
  () => {
    setVolume(Number(field("volume").value));
    void play("done");
  },
  "change",
);
on("look", () => tryOn(select("look").value), "change");
on("openThemes", () => call("openThemes", { id: select("look").value }));
on("addTheme", () => field("themeFile").click());
async function added(id: string) {
  await looks(id);
  await tryOn(id);
}
on(
  "themeFile",
  async () => {
    const file = field("themeFile").files?.[0];
    if (!file) return;
    const data = await encode(file, 24 << 20);
    field("themeFile").value = "";
    await added(
      (await call<{ id: string }>("installTheme", { name: file.name, data }))
        .id,
    );
  },
  "change",
);
on("newTheme", async () => {
  const { id } = await call<{ id: string }>("newTheme", {
    name: tr("My theme"),
  });
  await added(id);
  text(
    "lookText",
    tr("Press Save, then edit the files: every change is shown at once"),
  );
});
panel.addEventListener("close", () => {
  text("lookText", "");
  setVolume(Number(state.settings.volume));
  if (document.documentElement.dataset.theme === (worn?.id ?? "dark")) return;
  wear(worn);
  void badge();
});
// A theme may hide everything, so there is always a way back.
document.addEventListener(
  "keydown",
  (e) => {
    if (!e.ctrlKey || !e.altKey || e.code !== "KeyT" || e.repeat) return;
    e.preventDefault();
    wear(null);
    void call("save", { ...state.settings, theme: "dark" }).catch(fail);
  },
  true,
);
for (const [k, v] of Object.entries({
  background: "Own mouse: leave my mouse and focus alone",
  live: "Keep watching the working window",
  pause: "Ask before paying, deleting and changing access",
  ask_new: "Ask before sending messages where I have not allowed it",
  no_delete: "Forbid deleting files",
  no_edit: "Forbid editing files",
  no_send: "Forbid sending messages",
  no_launch: "Forbid starting programs",
  no_image: "Forbid screenshots of Windows windows",
})) {
  const l = document.createElement("label"),
    c = document.createElement("input");
  l.className = "toggle";
  // The language may already be chosen, and then the page is not translated again.
  l.textContent = tr(v);
  c.type = "checkbox";
  c.name = k;
  l.append(c);
  el(["background", "live"].includes(k) ? "controls" : "limits").append(l);
}
/** The settings as they were when the window with them was opened. */
let before: Options;
/** What the fields showed at that moment. */
let filled: Record<string, string | boolean> = {};
function values() {
  const all: Record<string, string | boolean> = {};
  for (const node of form.querySelectorAll<
    HTMLInputElement | HTMLSelectElement
  >("input[name],select[name]"))
    all[node.name] =
      node instanceof HTMLInputElement && node.type === "checkbox"
        ? node.checked
        : node.value;
  return all;
}
const unsaved = () =>
  Object.entries(values()).some(([k, v]) => v !== filled[k]);
async function settings(page = "general", missing = false) {
  before = { ...state.settings };
  await looks(String(state.settings.theme));
  for (const [k, v] of Object.entries(state.settings)) {
    // Not every setting has a field here: Conversation has its own switch.
    const node = form.elements.namedItem(k) as HTMLInputElement | null;
    if (!node) continue;
    if (typeof v === "boolean") node.checked = v;
    else node.value = v;
  }
  slide();
  filled = values();
  visited.clear();
  initConnections();
  category(page);
  open("options", tr("Settings"));
  if (missing) {
    if (state.settings.engine === "hex")
      text("speechText", tr("Choose a model of Hex and press Use"));
    else {
      text("speechText", tr("Voice needs these files. Press Download"));
      btn("speech").focus();
    }
  }
  void preview();
  drawLessons(await call<Lesson[]>("lessons"));
  text("trustText", "");
  drawTrust(await call<Trusted[]>("trusted"));
}
/** Rows with a button that takes them away. */
function entries<T extends { id: number; place: string }>(
  id: string,
  all: T[],
  words: (v: T) => string,
  drop: string,
  gone: (v: T) => unknown,
  extra?: (v: T) => HTMLElement | null,
) {
  el(id)
    .querySelector("ul")!
    .replaceChildren(
      ...all.map((v) => {
        const row = document.createElement("li"),
          text = document.createElement("span"),
          place = document.createElement("small"),
          button = document.createElement("button");
        place.textContent = v.place;
        text.append(place, words(v));
        button.type = "button";
        button.textContent = tr(drop);
        button.onclick = () => gone(v);
        row.append(text);
        const action = extra?.(v);
        if (action) row.append(action);
        row.append(button);
        return row;
      }),
    );
}
type Trusted = { id: number; place: string; what: string };
const RIGHTS: Record<string, string> = {
  send: "Sending messages",
  delete: "Deleting",
  all: "Everything except paying and access",
};
function drawTrust(all: Trusted[]) {
  entries(
    "trust",
    all,
    (v) => tr(RIGHTS[v.what] ?? v.what),
    "Take away",
    async (v) => drawTrust(await call<Trusted[]>("distrust", { id: v.id })),
  );
}
on("trustAdd", async () => {
  text("trustText", "");
  try {
    const place = field("trustPlace").value,
      what = select("trustWhat").value;
    drawTrust(await call<Trusted[]>("trust", { place, what }));
    field("trustPlace").value = "";
  } catch (e) {
    text("trustText", String(e));
  }
});
field("trustPlace").addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  // Enter would save the settings and close them.
  e.preventDefault();
  btn("trustAdd").click();
});
type RouteRule = { field: string; when: string; otherwise: number };
type Lesson = {
  id: number;
  place: string;
  how: string;
  route?: string;
  steps?: [string, string, unknown][];
  rules?: RouteRule[];
};
function routeEditor(v: Lesson, actions: HTMLElement) {
  const details = document.createElement("details"),
    summary = document.createElement("summary");
  summary.textContent = tr("Run settings");
  details.append(summary);
  const fields: HTMLInputElement[] = [];
  const controls = (v.steps ?? []).map((step, i) => {
    const rule = v.rules?.[i];
    const label = document.createElement("strong");
    label.textContent = i + 1 + " · " + step[1];
    const input = (title: string, value = "") => {
      const node = document.createElement("input");
      node.maxLength = 48;
      node.value = value;
      node.placeholder = tr(title);
      node.autocomplete = "off";
      node.setAttribute("aria-label", tr(title));
      return node;
    };
    const field = input("Fill first · field label", rule?.field),
      when = input("Only if visible · exact label", rule?.when);
    const jump = document.createElement("select");
    for (let n = i + 2; n <= (v.steps?.length ?? 0) + 1; n++)
      jump.add(
        new Option(
          n === v.steps!.length + 1
            ? tr("Otherwise finish")
            : tr("Otherwise go to step {}", n),
          String(n),
        ),
      );
    jump.value = String(rule?.otherwise ?? i + 2);
    details.append(label, field, when, jump);
    const value = input("Value for this run");
    fields.push(value);
    if (rule?.field) {
      value.maxLength = 500;
      const box = document.createElement("label");
      box.append(i + 1 + " · " + rule.field, value);
      actions.append(box);
    }
    return () => ({
      field: field.value.trim(),
      when: when.value.trim(),
      otherwise: Number(jump.value),
    });
  });
  const save = document.createElement("button");
  save.type = "button";
  save.textContent = tr("Save run settings");
  save.onclick = async () => {
    try {
      drawLessons(
        await call<Lesson[]>("route_rules", {
          route: v.route,
          rules: controls.map((f) => f()),
        }),
      );
    } catch (e) {
      fail(e);
    }
  };
  const help = document.createElement("small");
  help.textContent = tr(
    "Leave labels blank for ordinary clicks. Values are used once. Never enter secrets.",
  );
  details.append(help, save);
  if (controls.length) actions.append(details);
  return () =>
    fields.map((f) => {
      const value = f.value;
      f.value = "";
      return value;
    });
}
function drawLessons(all: Lesson[]) {
  el("lessons").hidden = !all.length;
  el("emptyMemory").hidden = !!all.length;
  entries(
    "lessons",
    all,
    (v) => (v.route ? tr("Walkthrough · {}", v.how) : v.how),
    "Forget",
    async (v) =>
      drawLessons(await call<Lesson[]>("forget", { id: v.id, route: v.route })),
    (v) => {
      if (!v.route) return null;
      const actions = document.createElement("div");
      actions.className = "routeActions";
      const args = routeEditor(v, actions);
      for (const run of [false, true]) {
        const show = document.createElement("button");
        show.type = "button";
        show.textContent = tr(run ? "Run steps" : "Show steps");
        show.disabled =
          state.busy || state.mode === "ubuntu" || (run && state.guide);
        show.onclick = async () => {
          if (unsaved()) {
            leave();
            return;
          }
          panel.close();
          try {
            await call(run ? "execute_route" : "replay", {
              route: v.route,
              ...(run && v.rules ? { rules: v.rules, values: args() } : {}),
            });
          } catch (e) {
            fail(e);
          }
        };
        actions.append(show);
      }
      return actions;
    },
  );
}
type Look = { src: string[]; ms?: number[]; w: number };
type Skin =
  | (Look & { roles?: Record<string, Look>; sets?: string[]; set?: string })
  | null;
let shown: number[] = [];
function drawSkin(skin: Skin) {
  shown.forEach(clearTimeout);
  shown = [];
  const box = el("cursorView"),
    sets = select("cursorSet");
  box.replaceChildren();
  box.classList.toggle("set", !!skin?.roles);
  sets.hidden = (skin?.sets?.length ?? 0) < 2;
  options(sets, skin?.sets ?? []);
  if (skin?.set) sets.value = skin.set;
  if (select("cursorKind").value === "off") return;
  if (!skin) {
    box.textContent =
      select("cursorKind").value === "file" ? tr("No file") : "➤";
    return;
  }
  for (const look of [skin, ...Object.values(skin.roles ?? {})]) {
    const img = new Image(),
      n = shown.push(0) - 1;
    img.alt = "";
    box.append(img);
    const step = (i: number) => {
      img.src = look.src[i];
      if (look.src.length > 1)
        shown[n] = window.setTimeout(
          () => step((i + 1) % look.src.length),
          look.ms?.[i] ?? 100,
        );
    };
    step(0);
  }
}
async function preview() {
  drawSkin(await call<Skin>("skin", { kind: select("cursorKind").value }));
}
on("cursorKind", preview, "change");
on(
  "cursorSet",
  async () =>
    drawSkin(
      await call<Skin>("cursorSet", { name: select("cursorSet").value }),
    ),
  "change",
);
on("cursorPick", () => field("cursorFile").click());
on(
  "cursorFile",
  async () => {
    const file = field("cursorFile").files?.[0];
    if (!file) return;
    const data = await encode(file, 30 << 20);
    field("cursorFile").value = "";
    const skin = await call<Skin>("cursor", {
      name: file.name,
      data,
    });
    select("cursorKind").value = "file";
    drawSkin(skin);
    text("message", tr("The cursor is loaded. Press Save"));
  },
  "change",
);
type Service = { id: string; name: string; saved: boolean };
/** Beginnings of keys that tell which service has given them. */
const PREFIXES: [RegExp, string][] = [
  [/^sk-ant-/, "anthropic"],
  [/^sk-or-/, "openrouter"],
  [/^sk-(proj|svcacct|admin)-/, "openai"],
  [/^AIza/, "google"],
  [/^xai-/, "xai"],
  [/^gsk_/, "groq"],
];
async function setKey(key: string, url = "") {
  btn("saveKey").disabled = true;
  text("keyText", key || url ? tr("Checking…") : "");
  try {
    const { models } = await call<{ models: number | null }>("key", {
      service: select("service").value,
      key,
      url,
    });
    field("apiKey").value = "";
    text(
      "keyText",
      !key && !url
        ? tr("The key is removed")
        : models
          ? tr(
              "Saved. Models found: {}. Choose one under the input field",
              models,
            )
          : tr("Saved, but the service did not give a list of models"),
    );
  } catch (e) {
    text("keyText", String(e));
  } finally {
    btn("saveKey").disabled = false;
    keyState();
  }
}
function keyState() {
  const list = select("service"),
    { services, own } = state.keys,
    label = (v: Service) => v.name + (v.saved ? " ✓" : "");
  if (list.options.length !== services.length)
    list.replaceChildren(...services.map((v) => new Option(label(v), v.id)));
  services.forEach((v, i) => (list.options[i].text = label(v)));
  const now = services.find((v) => v.id === list.value)!,
    mine = now.id === "own";
  field("apiUrl").hidden = !mine;
  if (mine && !field("apiUrl").value) field("apiUrl").value = own;
  field("apiKey").placeholder = now.saved
    ? tr("The key is saved")
    : mine
      ? tr("Key, if the server needs one")
      : tr("Key");
  btn("dropKey").disabled = !now.saved;
}
on(
  "service",
  () => {
    text("keyText", "");
    keyState();
  },
  "change",
);
on(
  "apiKey",
  () => {
    const v = field("apiKey").value.trim(),
      id = PREFIXES.find(([start]) => start.test(v))?.[1];
    // A key for the user's own server may look like any other.
    if (!id || ["own", id].includes(select("service").value)) return;
    select("service").value = id;
    keyState();
  },
  "input",
);
on("saveKey", async () => {
  const v = field("apiKey").value.trim(),
    url = select("service").value === "own" ? field("apiUrl").value.trim() : "";
  if (!v && !url) return text("keyText", tr("Paste a key"));
  await setKey(v, url);
});
on("dropKey", () => {
  field("apiUrl").value = "";
  return setKey("");
});
// Keys that Harness, OpenCode or Windows already keep on this computer.
type Found = {
  keys: { name: string; from: string; saved: boolean }[];
  other: string[];
};
function rows(list: [string, string][]) {
  el("foundKeys").replaceChildren(
    ...list.map(([name, note]) => {
      const row = document.createElement("div"),
        b = document.createElement("b"),
        small = document.createElement("small");
      row.className = "part ok";
      b.textContent = name;
      small.textContent = note;
      row.append(b, small);
      return row;
    }),
  );
}
on("findKeys", async () => {
  btn("findKeys").disabled = true;
  btn("addKeys").hidden = true;
  rows([]);
  text("keyText", tr("Looking in DeepSeek Harness, OpenCode and Windows…"));
  try {
    const { keys, other } = await call<Found>("findKeys");
    const fresh = keys.filter((v) => !v.saved).length;
    rows(
      keys.map((v) => [
        v.name,
        v.from + (v.saved ? " · " + tr("already in Talking") : ""),
      ]),
    );
    text(
      "keyText",
      [
        keys.length ? "" : tr("No keys were found"),
        other.length
          ? tr("Talking does not know these yet: {}", other.join(", "))
          : "",
      ]
        .filter(Boolean)
        .join(". "),
    );
    text("addKeys", tr("Add keys: {}", fresh));
    btn("addKeys").hidden = !fresh;
  } finally {
    btn("findKeys").disabled = false;
  }
});
on("addKeys", async () => {
  btn("addKeys").disabled = true;
  text("keyText", tr("Checking…"));
  try {
    const list =
      await call<
        { name: string; ok: boolean; models?: number | null; text?: string }[]
      >("addKeys");
    rows(
      list.map((v) => [
        (v.ok ? "✓ " : "○ ") + v.name,
        v.ok ? (v.models ? tr("Models: {}", v.models) : "") : v.text!,
      ]),
    );
    text("keyText", tr("Choose a model on the coin under the input field"));
    void play("coin");
  } finally {
    btn("addKeys").hidden = true;
    btn("addKeys").disabled = false;
  }
});
type Health = { rows: { name: string; ok: boolean; text: string }[] };
on("check", async () => {
  btn("check").disabled = true;
  text("message", tr("Checking…"));
  try {
    const { rows } = await call<Health>("health");
    el("health").replaceChildren(
      ...rows.map((r) => {
        const row = document.createElement("div"),
          name = document.createElement("b"),
          note = document.createElement("small");
        row.className = r.ok ? "part ok" : "part";
        name.textContent = (r.ok ? "✓ " : "○ ") + r.name;
        note.textContent = r.text;
        row.append(name, note);
        return row;
      }),
    );
    text("message", "");
  } finally {
    btn("check").disabled = false;
  }
});
on("settings", settings);
// ---- choosing a model
let shownModel = "";
const faces = new Map<string, Face>();
async function face(id: string) {
  if (!faces.has(id))
    faces.set(id, await call<Face>("modelImage", { model: id }));
  return faces.get(id)!;
}
async function badge() {
  const id = shownModel,
    m = { id, name: state.modelName };
  el("modelIcon").replaceChildren(coin(m, null));
  const f = await face(id).catch(() => null);
  if (f && id === shownModel) el("modelIcon").replaceChildren(coin(m, f));
}
const models = $<HTMLDialogElement>("#models");
const wheel = new Wheel(
  el("wheel"),
  (m) => {
    btn("coinReset").hidden = !faces.get(m.id)?.own;
    // Pictures are loaded only for the coins in sight.
    const i = wheel.models.indexOf(m);
    const n = wheel.models.length,
      sight = [0, 1, -1, 2, -2, 3, -3].map(
        (k) => wheel.models[(i + k + n) % n],
      );
    for (const near of new Set(sight.filter(Boolean)))
      if (!faces.has(near.id))
        void face(near.id)
          .then((f) => {
            if (f) wheel.face(near.id, f);
            btn("coinReset").hidden = !faces.get(wheel.current.id)?.own;
          })
          .catch(() => faces.set(near.id, null));
      else if (!drawn.has(near.id)) {
        drawn.add(near.id);
        wheel.face(near.id, faces.get(near.id)!);
      }
  },
  () => btn("coinUse").click(),
  () => void play("chip"),
);
const drawn = new Set<string>();
let every: Model[] = [];
/** A service may have hundreds of models, and that many coins are too heavy. */
function found(): Model[] {
  const words = field("find").value.toLowerCase().split(/\s+/).filter(Boolean);
  const list = every.filter((m) => {
    const all = `${m.id} ${m.name} ${m.service}`.toLowerCase();
    return words.every((w) => all.includes(w));
  });
  // The user's own server may know models that it does not list.
  const id = field("find").value.trim();
  if (
    !list.length &&
    /^[\w.\/:@+~-]+$/.test(id) &&
    state.keys.services.some((v) => v.id === "own" && v.saved)
  )
    return [{ id: "own:" + id, name: id, service: tr("Your own server") }];
  const at = list.findIndex((m) => m.id === state.settings.model);
  return at < 60
    ? list.slice(0, 60)
    : [...list.slice(0, 3), list[at], ...list.slice(3, 59)];
}
function show(id?: string) {
  drawn.clear();
  const list = found();
  wheel.fill(list, id ?? state.settings.model);
  btn("coinUse").disabled = btn("coinImage").disabled = !list.length;
  text("coinMessage", list.length ? "" : tr("Nothing found"));
}
on("model", async () => {
  every = state.models.map((m) => ({ id: m, name: m, service: "OpenCode" }));
  field("find").value = "";
  field("find").hidden = true;
  wheel.models = [];
  show();
  models.returnValue = "";
  models.showModal();
  void play("stack");
  wheel.run();
  el("wheel").focus();
  const all = await call<Model[]>("models");
  // The full list comes from the network, so it replaces the short one later.
  if (models.open && all.length !== every.length) {
    const id = wheel.current?.id;
    every = all;
    field("find").hidden = all.length < 12;
    show(id === every[0].id ? undefined : id);
  }
});
on("find", () => show(), "input");
field("find").addEventListener("keydown", (e) => {
  if (e.key === "Enter" && wheel.current) btn("coinUse").click();
  else if (e.key === "ArrowDown" || e.key === "ArrowUp") el("wheel").focus();
  else return;
  e.preventDefault();
});
models.addEventListener("close", () => {
  wheel.stop();
  // A chosen model already answers with a coin.
  if (models.returnValue !== "chosen") void play("close");
});
models.querySelector(".close")!.addEventListener("click", () => models.close());
on("coinUse", async () => {
  promised();
  try {
    await call("save", { ...state.settings, model: wheel.current.id });
    void play("coin");
    models.close("chosen");
    log(tr("Model · {}", wheel.current.name));
  } catch (e) {
    text("coinMessage", String(e));
  }
});
async function setFace(data: string) {
  const { id } = wheel.current;
  try {
    const f = await call<Face>("setModelImage", { model: id, data });
    faces.set(id, f);
    wheel.face(id, f);
    btn("coinReset").hidden = !f?.own;
    text("coinMessage", "");
    if (id === shownModel) void badge();
  } catch (e) {
    text("coinMessage", String(e));
  }
}
async function encode(file: File, most = 2_000_000) {
  if (file.size > most)
    throw Error(tr("The file must be up to {} MB", Math.round(most / 1e6)));
  let data = "";
  for (const b of new Uint8Array(await file.arrayBuffer()))
    data += String.fromCharCode(b);
  return btoa(data);
}
on("coinImage", () => field("coinFile").click());
on(
  "coinFile",
  async () => {
    const file = field("coinFile").files?.[0];
    field("coinFile").value = "";
    if (!file) return;
    try {
      await setFace(await encode(file));
    } catch (e) {
      text("coinMessage", String(e));
    }
  },
  "change",
);
on("coinReset", () => setFace(""));
// ---- journal
function journal(show: boolean) {
  document.body.classList.toggle("journal", show);
  el("drawer").inert = !show;
  btn("journal").ariaPressed = String(show);
}
on("journal", () => journal(!document.body.classList.contains("journal")));
on("closeJournal", () => journal(false));
on("latest", () => journal(true));
form.onsubmit = async (e) => {
  e.preventDefault();
  const now = values();
  // Talking may have changed something itself while Settings were open.
  const changed = Object.entries(now).filter(([k, v]) => v !== before[k]);
  try {
    await call("save", { ...state.settings, ...Object.fromEntries(changed) });
    if (now.theme !== before.theme) worn = tried;
    panel.close();
    log(tr("Settings are saved"));
  } catch (e) {
    fail(e);
  }
};
on("editWake", () => {
  field("wakeInput").value = state.settings.wake;
  field("haltInput").value = state.settings.halt;
  open("phrases", tr("Voice phrases"));
  field("wakeInput").select();
});
$<HTMLFormElement>("#phrases").onsubmit = async (e) => {
  e.preventDefault();
  try {
    await call("save", {
      ...state.settings,
      wake: field("wakeInput").value,
      halt: field("haltInput").value,
    });
    panel.close();
    log(
      tr(
        "Wake word “{}”, stop phrase “{}”",
        state.settings.wake,
        state.settings.halt,
      ),
    );
  } catch (err) {
    fail(err);
  }
};
function config() {
  const exe = state.bridge,
    format = select("format").value;
  const command =
    format === "WSL"
      ? "/mnt/" + exe[0].toLowerCase() + exe.slice(2).replaceAll("\\", "/")
      : exe;
  text(
    "config",
    format === "Codex"
      ? "[mcp_servers.talking]\ncommand = " +
          JSON.stringify(exe) +
          '\nargs = ["--mcp"]\ntool_timeout_sec = 120'
      : JSON.stringify(
          { mcpServers: { talking: { command, args: ["--mcp"] } } },
          null,
          2,
        ),
  );
}
let loading = -1;
function speechState() {
  const b = btn("speech"),
    bar = $<HTMLProgressElement>("#speechPart");
  bar.hidden = loading < 0;
  bar.value = Math.max(0, loading);
  b.disabled = state.built;
  b.textContent =
    loading >= 0
      ? tr("Stop · {}%", loading)
      : state.built
        ? tr("Downloaded")
        : tr("Download");
  btn("speechUse").disabled = loading >= 0;
  btn("speechBack").hidden = !state.speechSource;
  btn("speechBack").disabled = loading >= 0;
  text(
    "speechOwn",
    state.speechSource ? tr("In use: {}", state.speechSource) : "",
  );
}
// ---- Hex, the second way to recognize speech
type HexModel = {
  id: string;
  name: string;
  installed: boolean;
  bytes: number | null;
  languages: string[];
  auto: boolean;
};
let hexModels: HexModel[] = [];
/** Whisper knows almost any language and does not list them. */
const LANGUAGES =
  "ru en uk be kk uz tr de fr es it pt pl cs nl sv fi el ro bg sr he ar fa hi zh ja ko vi th id".split(
    " ",
  );
function hexState() {
  const hex = select("engine").value === "hex",
    now = state.settings;
  el("builtBox").hidden = hex;
  el("hexBox").hidden = !hex;
  const active = now.engine === "hex";
  const name = hexModels.find((m) => m.id === now.hex_model)?.name;
  text("hexNow", active ? tr("In use: {}", name ?? now.hex_model) : "");
  const bar = $<HTMLProgressElement>("#hexPart");
  bar.hidden = loading < 0;
  bar.value = Math.max(0, loading);
  btn("hexUse").hidden = !hexModels.length;
  btn("hexUse").textContent =
    loading >= 0 ? tr("Stop · {}%", loading) : tr("Use");
  btn("hexCheck").disabled = loading >= 0;
}
function hexLanguages() {
  const m = hexModels.find((v) => v.id === select("hexModel").value);
  if (!m) return;
  const names = new Intl.DisplayNames(language(), { type: "language" }),
    list = m.languages.includes("*") ? LANGUAGES : m.languages,
    first = ["ru", "en"].filter((v) => list.includes(v)),
    rest = list.filter((v) => !first.includes(v) && v !== "auto"),
    items = [...first, ...rest].map((v) => new Option(names.of(v) ?? v, v));
  if (m.auto) items.unshift(new Option(tr("Detect"), "auto"));
  select("hexLanguage").replaceChildren(...items);
  const wanted = [state.settings.hex_language, "auto", language(), "en"];
  const found = wanted.find((v) => items.some((o) => o.value === v));
  if (found) select("hexLanguage").value = found;
}
async function hexLoad() {
  text("speechText", tr("Checking…"));
  btn("hexCheck").disabled = true;
  try {
    const v = await call<{ found: boolean; models: HexModel[] }>("hexModels");
    hexModels = v.models;
    el("hexMissing").hidden = v.found;
    el("hexFound").hidden = !v.found;
    select("hexModel").replaceChildren(
      ...v.models.map((m) => {
        const size = m.bytes ? Math.round(m.bytes / 1e6) + " MB" : "";
        return new Option(
          [m.name, m.installed ? tr("downloaded") : size]
            .filter(Boolean)
            .join(" · "),
          m.id,
        );
      }),
    );
    const wanted = [state.settings.hex_model, "whisper_large_v3_turbo"];
    const found = wanted.find((id) => v.models.some((m) => m.id === id));
    if (found) select("hexModel").value = found;
    hexLanguages();
    text("speechText", "");
  } catch (e) {
    text("speechText", String(e));
  } finally {
    hexState();
  }
}
on(
  "engine",
  async () => {
    text("speechText", "");
    hexState();
    if (select("engine").value === "hex") return hexLoad();
    // Hex starts working only after its model is ready, this one at once.
    if (state.settings.engine === "hex")
      await call("save", { ...state.settings, engine: "built" });
  },
  "change",
);
on("hexModel", hexLanguages, "change");
on("hexCheck", hexLoad);
on("hexUse", () => {
  text("speechText", "");
  return call("hexUse", {
    model: select("hexModel").value,
    language: select("hexLanguage").value,
  }).catch((e) => text("speechText", String(e)));
});
on("speechUse", async () => {
  const source = field("speechFrom").value.trim();
  text("speechText", source ? "" : tr("Enter a link or a folder"));
  if (source)
    await call("installSpeech", { source }).catch((e) =>
      text("speechText", String(e)),
    );
});
on("speechBack", async () => {
  await call("dropSpeech");
  text("speechText", tr("The standard model is back"));
});
on("speech", () => {
  text("speechText", "");
  return call("installSpeech");
});
function initConnections() {
  text("ext", state.extension);
  config();
  keyState();
  speechState();
  select("engine").value = state.settings.engine;
  hexState();
  text("speechText", "");

  text("keyText", "");
  rows([]);
  btn("addKeys").hidden = true;
  text("terminalText", "");
}
on("integrations", () => settings("connections"));
on("format", config, "change");
on("copy", async () => {
  await navigator.clipboard.writeText(el("config").textContent || "");
  text("message", tr("Copied"));
});
type Terminal = { ready: boolean };
function terminal({ ready }: Terminal) {
  text("terminalSetup", ready ? tr("Set up again") : tr("Set up"));
  btn("terminalRemove").hidden = !ready;
}
for (const [id, wait, done] of [
  [
    "terminalSetup",
    "Setting up and testing. Allow it in the Windows window…",
    "The terminal has passed the test and is on",
  ],
  ["terminalRemove", "Removing…", "The user and its rules are removed"],
])
  on(id, async () => {
    const both = [btn("terminalSetup"), btn("terminalRemove")];
    for (const b of both) b.disabled = true;
    text("terminalText", tr(wait));
    try {
      terminal(await call<Terminal>(id));
      text("terminalText", tr(done));
    } catch (e) {
      text("terminalText", String(e));
    } finally {
      for (const b of both) b.disabled = false;
    }
  });
on("register", async () => text("message", await call<string>("register")));
on("ping", async () =>
  text(
    "message",
    (await call<{ connected: boolean }>("chrome", { action: "ping" })).connected
      ? tr("Chrome is connected")
      : tr("No connection"),
  ),
);
async function devices() {
  options(select("device"), await call<string[]>("devices"));
}
async function type() {
  const t = select("type").value;
  el("wifi").hidden = t !== "wifi";
  el("adb").hidden = t !== "adb";
  text("message", "");
  btn("use").textContent =
    t === "wifi" ? tr("Get a PIN and listen") : tr("Select");
  if (t === "wifi")
    options(select("address"), await call<string[]>("addresses"));
  if (t === "adb") await devices();
}
on("micSetup", async () => {
  open("sources", tr("Microphone"));
  select("type").value = source.split(":")[0];
  await type();
});
on("type", type, "change");
on("devices", devices);
on("pair", async () => {
  try {
    text(
      "message",
      await call<string>("pair", {
        host: field("host").value,
        pin: field("code").value,
      }),
    );
  } finally {
    field("code").value = "";
  }
});
on("connect", async () => {
  const addr = await call<string>("connect", { host: field("host").value });
  await devices();
  select("device").value = addr;
});
on("download", async () => {
  const url = await call<string>("download", { host: select("address").value });
  await QRCode.toCanvas($("#qr canvas"), url, { width: 180 });
  el("qr").hidden = false;
});
on("use", async () => {
  const type = select("type").value,
    id = select(type === "wifi" ? "address" : "device").value;
  if (type !== "pc" && !id) throw Error(tr("Select an address or a device"));
  source = type === "pc" ? "pc" : type + ":" + id;
  text(
    "micLabel",
    type === "pc"
      ? tr("PC microphone")
      : type === "adb"
        ? "Android · ADB"
        : tr("Phone · Wi-Fi"),
  );
  btn("micSetup").title = el("micLabel").textContent!;
  const on = state.mic;
  panel.close();
  // Listening goes on from the new place.
  if (on === "voice") {
    await audio("off");
    for (let i = 0; i < 60 && state.mic; i++)
      await new Promise((r) => setTimeout(r, 50));
  }
  if (type === "wifi" || on === "voice") await audio("voice");
});
on("preview", () => open("viewer", "Ubuntu"));
on("saveFile", () => {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([saved], { type: "text/plain;charset=utf-8" }),
  );
  link.download = "Result.txt";
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
});
const editor = $<HTMLDialogElement>("#editStep");
const instruction = $<HTMLTextAreaElement>("#stepInstruction");
let editing: { key: string; revision: number; step: number } | undefined;
async function openStep(
  key: string,
  revision: number,
  step: number,
  task: string,
  source: string,
) {
  if (editing) return;
  editing = { key, revision, step };
  try {
    await call("edit_plan", { ...editing, op: "hold" });
    instruction.value = task;
    text("stepScope", step + " · " + source);
    text("stepError", "");
    editor.showModal();
    instruction.focus();
  } catch (e) {
    editing = undefined;
    throw e;
  }
}
async function finishStep(op: string) {
  if (!editing) return;
  try {
    await call("edit_plan", { ...editing, op, text: instruction.value.trim() });
  } catch (e) {
    if (op !== "resume") {
      text("stepError", String(e));
      return;
    }
  }
  editing = undefined;
  editor.close();
}
on("saveStep", () => finishStep("edit"));
on("removeStep", () => finishStep("remove"));
on("leaveStep", () => finishStep("resume"));
editor.oncancel = (e) => {
  e.preventDefault();
  void finishStep("resume");
};
async function reply(v: string) {
  await call("reply", { key, text: v });
  // The keyed dismiss event closes only the corresponding prompt.
}
on("allow", () => {
  if (field("answer").hidden) return reply("yes");
  const v = field("answer").value.trim();
  // An empty answer would cancel the task.
  if (v) return reply(v);
  field("answer").focus();
});
on("deny", () => reply(""));
on("always", () => reply("always"));
on("everything", () => reply("all"));
on("speak", () => audio("answer"));
/** The user types instead of speaking, so the microphone is not needed. */
on(
  "answer",
  () => {
    if (state.mic === "answer") return audio("off");
  },
  "input",
);
question.oncancel = (e) => {
  e.preventDefault();
  btn("deny").click();
};
type TaskMetrics = {
  ms: number;
  captured: number;
  sent: number;
  known: number;
  tokens: number | null;
  calls: {
    kind: string;
    purpose: string;
    first: number | null;
    ms: number | null;
    tokens: number | null;
    image: boolean;
  }[];
};
function logMetrics(m: TaskMetrics) {
  const count = m.calls.length;
  const tokens =
    m.tokens === null
      ? tr("unavailable")
      : m.tokens.toLocaleString(language()) +
        (m.known < count ? tr(" ({} of {} requests)", m.known, count) : "");
  const line = tr(
    "{} s · Requests {} · Frames captured {} · Images sent {} · Tokens {}",
    (m.ms / 1000).toLocaleString(language(), { maximumFractionDigits: 2 }),
    count,
    m.captured,
    m.sent,
    tokens,
  );
  const row = log(line, "quiet");
  if (!count) return;
  const details = document.createElement("details");
  const summary = document.createElement("summary");
  summary.textContent = line;
  details.append(summary);
  const labels: Record<string, string> = {
    guide: "Show only",
    route: "Routing",
    early: "Early routing",
    control: "App control",
    step: "Task step",
    remark: "Voice or text change",
    risk: "Risk check",
    lessons: "Lesson check",
  };
  m.calls.forEach((call, i) => {
    const part = document.createElement("div");
    part.textContent =
      tr(
        "#{} {} · First text {} ms · Total {} ms · Tokens {}",
        i + 1,
        (call.kind === "direct" ? "Direct" : "Harness") +
          (labels[call.purpose] ? " · " + tr(labels[call.purpose]) : ""),
        call.first ?? "—",
        call.ms ?? "—",
        call.tokens ?? "—",
      ) + (call.image ? tr(" · Image") : "");
    details.append(part);
  });
  row.querySelector("span")!.replaceChildren(details);
}
type EventData = {
  state: State;
  task: string;
  log: string;
  say: string;
  result: { state: string; text: string; metrics?: TaskMetrics };
  parallel_result: { name: string; task: string; text: string; state: string };
  cable_level: number;
  clear_answer: null;
  voice_stop: null;
  listening: string | null;
  hearing: string;
  install: { part?: number; done?: boolean; ok?: boolean; text?: string };
  ready: null;
  output: OutputSession | null;
  dictation: string;
  frame: { saved: string | null; image: string };
  pin: { pin: string; host: string };
  paired: null;
  now: string;
  ask: {
    key: string;
    message: string;
    choices: string[] | null;
    labels: string[] | null;
    title: string;
    offer: { place: string; site: boolean } | null;
  };
  route: { route: string; place: string; how: string };
  learned: { id: number; text: string };
  dismiss: string;
};
const ENDS: Record<string, Sound> = { error: "error", cancelled: "stop" };
type EventMessage = {
  [K in keyof EventData]: { kind: K; data: EventData[K] };
}[keyof EventData];
async function init() {
  await listen<EventMessage>("talking", ({ payload }) => {
    const { kind, data } = payload;
    switch (kind) {
      case "parallel_result":
        log(
          [data.name, data.task, data.text].filter(Boolean).join(" · "),
          data.state,
        );
        break;
      case "output":
        outputView(data);
        break;
      case "state":
        render(data);
        break;
      case "task":
        el("log")
          .querySelectorAll(".saveRoute:not(:disabled)")
          .forEach((b) => b.remove());
        log(data, "task");
        // What is added to a running task is not a new start.
        if (!/^(Change|Уточнение) · /.test(data)) {
          doing = "";
          void play("run");
        }
        ready = 0;
        if (state.mode === "ubuntu") el("preview").hidden = true;
        break;
      case "log":
        log(data);
        break;
      case "say":
        log(data, "say");
        break;
      case "now":
        doing = data;
        status();
        break;
      case "result":
        if (data.state === "ignored") {
          status();
          break;
        }
        log(data.text, data.state);
        if (data.metrics) logMetrics(data.metrics);
        void play(ENDS[data.state] ?? "done");
        ended = Date.now() + 5000;
        finish = data.state === "done" ? tr("Done") : "";
        status();
        break;
      case "cable_level":
        cableLevel(data);
        break;
      case "clear_answer": {
        const card = btn("latest");
        if (
          !card.hidden &&
          (card.classList.contains("done") || card.classList.contains("say"))
        ) {
          const replies = el("log").querySelectorAll(".entry.done,.entry.say");
          replies.item(replies.length - 1)?.remove();
          card.hidden = true;
          card.querySelector("span")!.textContent = "";
        }
        text("outputAnswer", "");
        break;
      }
      case "voice_stop":
        void stopVoice();
        break;
      case "listening":
        message = data || "";
        words = "";
        status();
        break;
      case "hearing":
        words = data;
        status();
        break;
      case "install":
        loading = data.done ? -1 : (data.part ?? 0);
        speechState();
        hexState();
        if (data.done) {
          const v = data.ok ? tr("Voice is ready") : data.text!;
          if (dialog === "options") text("speechText", v);
          else log(v, data.ok ? "" : "error");
        }
        break;
      case "ready":
        ready = Date.now() + 8000;
        break;
      case "dictation":
        input.value = (input.value + " " + data).trim();
        dictated = input.value;
        input.focus();
        break;
      case "frame":
        saved = data.saved ?? "";
        text("saved", saved);
        btn("saveFile").disabled = !saved;
        $<HTMLImageElement>("#viewer img").src =
          "data:image/png;base64," + data.image;
        el("preview").hidden = false;
        break;
      case "pin":
        text("ip", data.host);
        text("digits", data.pin);
        open("pinBox", tr("Wi-Fi connection"));
        break;
      case "paired":
        if (dialog === "pinBox") {
          dialog = "";
          panel.close();
          text("digits", "");
        }
        break;
      case "ask": {
        key = data.key;
        $("#question h2").textContent =
          data.title ||
          (data.choices ? tr("Clarify the command") : tr("Allow this action?"));
        $("#question pre").textContent = data.message;
        field("answer").hidden = !data.choices;
        field("answer").value = "";
        btn("always").hidden = btn("everything").hidden = !data.offer;
        text(
          "everything",
          data.offer?.site
            ? tr("Everything on this site, always")
            : tr("Everything in this program, always"),
        );
        text("allow", data.choices ? tr("Answer") : tr("Allow"));
        el("choices").replaceChildren(
          ...(data.choices || []).map((v, i) => {
            const b = document.createElement("button");
            b.textContent = data.labels?.[i] ?? v;
            b.onclick = () => reply(v).catch(fail);
            return b;
          }),
        );
        question.showModal();
        // The user may be looking at another window.
        void play("ask", performance.now());
        words = message = "";
        status();
        // Voice comes first. The caret would say "type here".
        if (!data.choices) btn("deny").focus();
        else if (el("aloud").hidden) field("answer").focus();
        else question.focus();
        break;
      }
      case "route": {
        btn("latest").querySelector("b")!.textContent = tr("Save steps?");
        const row = log(
          tr("Did these steps work? {} · {}", data.place, data.how),
          "learned",
        );
        const save = document.createElement("button");
        save.className = "saveRoute";
        save.textContent = tr("Yes, check and save");
        const note = document.createElement("small");
        note.textContent = tr(
          "The model checks these labels before saving. Skip if they contain private information.",
        );
        note.style.display = "block";
        save.onclick = async () => {
          save.disabled = true;
          try {
            await call("save_route", { route: data.route });
            save.textContent = tr("Saved in Memory");
            if (!state.busy)
              btn("latest").querySelector("b")!.textContent = tr("Done");
            note.remove();
          } catch (e) {
            save.disabled = false;
            fail(e);
          }
        };
        row.lastElementChild!.append(note, save);
        el("log").scrollTop = el("log").scrollHeight;
        break;
      }
      case "learned": {
        const row = log(data.text),
          drop = document.createElement("button");
        drop.textContent = tr("Forget");
        drop.onclick = async () => {
          drop.disabled = true;
          try {
            await call("forget", { id: data.id });
            drop.textContent = tr("Forgotten");
          } catch (e) {
            fail(e);
          }
        };
        row.classList.add("learned");
        row.lastElementChild!.append(drop);
        break;
      }
      case "dismiss":
        if (data === key) {
          question.close();
          status();
        }
        break;
    }
  });
  render(await call<State>("status"));
  outputView(await call<OutputSession | null>("output_state"));
  void appearing.then((at) => play("launch", at));
  log(tr("F8 to dictate and check the text. Ctrl + Enter to run."));
}
void init().catch(fail);
