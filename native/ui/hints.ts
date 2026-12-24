import "@fontsource-variable/onest";
import "./hints.css";
import { dressed } from "./theme";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
type Mark = {
  kind: "box" | "circle" | "arrow" | "line" | "text" | "path";
  points: [number, number][];
  label: string;
  color: string;
};
const svg = document.querySelector<SVGSVGElement>("#marks")!;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
/** How long one shape takes, in milliseconds. */
const PACE = 250;
let marks: Mark[] = [];
type Box = { x: number; y: number; w: number; h: number };
const clamp = (v: number, min: number, max: number) =>
  Math.max(min, Math.min(v, Math.max(min, max)));
const meet = (a: Box, b: Box) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
// Coordinates arrive as fractions of the monitor, so scale does not matter.
function draw(animate = false) {
  svg.replaceChildren();
  const W = innerWidth,
    H = innerHeight;
  const outlined = marks.filter(
    (m) => m.label && (m.kind === "box" || m.kind === "circle"),
  );
  const taken: Box[] = [];
  marks.forEach((m, i) => {
    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", m.color);
    svg.append(group);
    const add = (
      tag: string,
      attrs: Record<string, string | number>,
      content = "",
    ) => {
      const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
      for (const [k, v] of Object.entries(attrs))
        node.setAttribute(k, String(v));
      node.textContent = content;
      group.append(node);
      return node as SVGGraphicsElement;
    };
    const stroke = (d: string) =>
      add("path", { class: "ink", d, pathLength: 1 });
    const at = m.points.map(([x, y]) => [x * W, y * H] as const);
    /** Puts a label near a point, away from the labels that are already there. */
    const note = (words: string, x: number, y: number, dir: number) => {
      const label = add("text", {}, words);
      const w = label.getBBox().width + 24,
        h = 36;
      const box = {
        x: clamp(x - w / 2, 8, W - w - 8),
        y: clamp(dir > 0 ? y : dir < 0 ? y - h : y - h / 2, 8, H - h - 8),
        w,
        h,
      };
      for (let n = 0; n < 8 && taken.some((b) => meet(b, box)); n++)
        box.y = clamp(box.y + (dir || 1) * (h + 6), 8, H - h - 8);
      taken.push(box);
      add("rect", {
        class: "label",
        x: box.x,
        y: box.y,
        width: w,
        height: h,
        rx: 9,
      });
      label.setAttribute("x", String(box.x + 12));
      label.setAttribute("y", String(box.y + 24));
      group.append(label);
      return box;
    };
    const tip = (from: readonly number[], to: readonly number[]) => {
      const angle = Math.atan2(to[1] - from[1], to[0] - from[0]);
      const side = (turn: number) =>
        `${to[0] - 17 * Math.cos(angle + turn)} ${to[1] - 17 * Math.sin(angle + turn)}`;
      add("path", {
        class: "ink tip",
        d: `M${side(0.5)}L${to[0]} ${to[1]}L${side(-0.5)}`,
        pathLength: 1,
      });
    };
    const [a, b] = at;
    switch (m.kind) {
      case "box":
      case "circle": {
        const x = a[0] - 5,
          y = a[1] - 5,
          w = b[0] - a[0] + 10,
          h = b[1] - a[1] + 10,
          cx = x + w / 2;
        if (m.kind === "box") {
          const r = Math.min(8, w / 2, h / 2);
          stroke(
            `M${x + r} ${y}h${w - 2 * r}q${r} 0 ${r} ${r}v${h - 2 * r}q0 ${r} ${-r} ${r}h${2 * r - w}q${-r} 0 ${-r} ${-r}v${2 * r - h}q0 ${-r} ${r} ${-r}z`,
          );
        } else {
          // The ellipse goes around the area, not inside it.
          const rx = (w / 2) * 1.18,
            ry = (h / 2) * 1.18,
            cy = y + h / 2;
          stroke(
            `M${cx} ${cy - ry}a${rx} ${ry} 0 1 1 0 ${2 * ry}a${rx} ${ry} 0 1 1 0 ${-2 * ry}z`,
          );
        }
        if (!m.label) break;
        const gap = m.kind === "circle" ? h * 0.09 + 4 : 4,
          below = y + h + gap + 100 < H,
          dir = below ? 1 : -1,
          near = below ? y + h + gap : y - gap;
        const words =
          (outlined.length > 1 ? outlined.indexOf(m) + 1 + ". " : "") + m.label;
        const lx = clamp(cx, 8, W - 8),
          box = note(words, lx, near + 46 * dir, dir);
        const tail = below ? box.y : box.y + box.h;
        stroke(`M${lx} ${tail}L${lx} ${near}`);
        tip([lx, tail], [lx, near]);
        break;
      }
      case "arrow":
      case "line":
        stroke(`M${a[0]} ${a[1]}L${b[0]} ${b[1]}`);
        if (m.kind === "arrow") tip(a, b);
        if (m.label) note(m.label, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0);
        break;
      case "path": {
        stroke("M" + at.map((p) => p.join(" ")).join("L"));
        const end = at[at.length - 1];
        if (m.label) note(m.label, end[0], end[1] + 12, 1);
        break;
      }
      case "text":
        note(m.label, a[0], a[1], 0);
    }
    if (animate) {
      group.classList.add("appear");
      group.style.setProperty("--delay", i * PACE + "ms");
    }
  });
}
addEventListener("resize", () => {
  draw();
  settle();
});
void listen<Mark[] | null>("marks", ({ payload }) => {
  marks = payload ?? [];
  draw(!calm.matches);
  if (!payload) rest();
});
// The virtual pointer. Without a picture Talking draws its own arrow.
type Look = {
  src: string[];
  /** How long every frame stays, in milliseconds. */
  ms?: number[];
  x: number;
  y: number;
  w: number;
  h: number;
};
/** A set of cursors has pictures for other states too. */
type Skin = (Look & { roles?: Record<string, Look> }) | null;
const pointer = document.querySelector<HTMLElement>("#pointer")!,
  face = pointer.querySelector("span")!;
/** Where the pointer is, in parts of the monitor. */
let spot = [0, 0];
function settle() {
  pointer.style.transform = `translate(${spot[0] * innerWidth}px, ${spot[1] * innerHeight}px)`;
}
let frames = 0,
  idle = 0,
  pause = 0,
  skin: Skin = null,
  worn: Look | null | undefined;
/** The state of the pointer that suits a step. */
const ROLES: Record<string, string> = {
  click: "hand",
  point: "hand",
  double: "hand",
  fill: "text",
  type: "text",
  drag: "move",
};
/** Puts on the picture for the state, or the arrow if the set has none. */
function wear(...roles: string[]) {
  const role = roles.find((v) => skin?.roles?.[v]);
  const look = role ? skin!.roles![role] : skin;
  if (look === worn) return;
  worn = look;
  clearTimeout(frames);
  if (!look) {
    face.innerHTML =
      '<svg width="30" height="34" viewBox="0 0 30 34"><path d="M2 2v25l7-6 4 10 5-2-4-10h9z" style="fill:var(--pointer)" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>';
    return;
  }
  const img = new Image();
  img.alt = "";
  // Cursor files are made in pixels of the screen, not of the page.
  const k = 1 / devicePixelRatio;
  if (look.w) img.style.width = look.w * k + "px";
  else img.style.maxWidth = img.style.maxHeight = "64px";
  img.style.left = -look.x * k + "px";
  img.style.top = -look.y * k + "px";
  face.replaceChildren(img);
  const step = (i: number) => {
    img.src = look.src[i];
    if (look.src.length > 1)
      frames = window.setTimeout(
        () => step((i + 1) % look.src.length),
        look.ms?.[i] ?? 100,
      );
  };
  step(0);
}
function hidePointer() {
  clearTimeout(idle);
  clearTimeout(pause);
  clearTimeout(frames);
  worn = undefined;
  pointer.hidden = true;
  rest();
}
/** The window is hidden while there is nothing to show. */
function rest() {
  if (!marks.length && pointer.hidden)
    void invoke("command", { op: "clearMarks", args: {} });
}
wear();
dressed(() => {});
void listen<Skin>("skin", ({ payload }) => {
  skin = payload;
  wear();
});
void listen<{ x: number; y: number; op: string; stay?: number } | null>(
  "pointer",
  ({ payload }) => {
    if (!payload) return hidePointer();
    pointer.hidden = false;
    spot = [payload.x, payload.y];
    settle();
    wear(ROLES[payload.op]);
    clearTimeout(pause);
    // The step is over, and the model is choosing the next one.
    if (payload.op !== "present")
      pause = window.setTimeout(() => wear("work", "wait"), 1300);
    pointer.classList.remove("press", "present");
    void pointer.offsetWidth;
    if (payload.op === "present") pointer.classList.add("present");
    else if (!["hover", "scroll"].includes(payload.op))
      pointer.classList.add("press");
    clearTimeout(idle);
    idle = window.setTimeout(hidePointer, payload.stay ?? 60000);
  },
);
