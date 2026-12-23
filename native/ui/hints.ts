import "@fontsource-variable/onest";
import "./hints.css";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
type Mark = { x: number; y: number; w: number; h: number; label: string };
const svg = document.querySelector<SVGSVGElement>("#marks")!;
let marks: Mark[] = [],
  timer = 0;
function add(tag: string, attrs: Record<string, string | number>) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  svg.append(node);
  return node as SVGGraphicsElement;
}
const clamp = (v: number, min: number, max: number) =>
  Math.max(min, Math.min(v, Math.max(min, max)));
// Coordinates arrive as fractions of the monitor, so scale does not matter.
function draw() {
  svg.replaceChildren();
  const W = innerWidth,
    H = innerHeight;
  marks.forEach((m, i) => {
    const x = m.x * W - 5,
      y = m.y * H - 5,
      w = m.w * W + 10,
      h = m.h * H + 10;
    add("rect", { class: "box", x, y, width: w, height: h, rx: 8 });
    const label = add("text", {});
    label.textContent =
      (marks.length > 1 ? i + 1 + ". " : "") + (m.label || "Здесь");
    const size = label.getBBox(),
      bw = size.width + 24,
      bh = 36,
      below = y + h + 60 + bh < H;
    const cx = clamp(x + w / 2, 8, W - 8),
      tip = below ? y + h + 4 : y - 4,
      tail = below ? tip + 46 : tip - 46,
      dir = below ? 1 : -1;
    const bx = clamp(cx - bw / 2, 8, W - bw - 8),
      by = clamp(below ? tail : tail - bh, 8, H - bh - 8);
    add("path", {
      class: "arrow",
      d: `M${cx} ${tail}L${cx} ${tip}M${cx - 11} ${tip + 13 * dir}L${cx} ${tip}L${cx + 11} ${tip + 13 * dir}`,
    });
    add("rect", { class: "label", x: bx, y: by, width: bw, height: bh, rx: 9 });
    label.setAttribute("x", String(bx + 12));
    label.setAttribute("y", String(by + 24));
    svg.append(label);
  });
}
addEventListener("resize", draw);
void listen<Mark[]>("marks", ({ payload }) => {
  clearTimeout(timer);
  marks = payload;
  draw();
  timer = window.setTimeout(() => {
    marks = [];
    draw();
    rest();
  }, 15000);
});
// The virtual pointer. Without a picture Talking draws its own arrow.
type Skin = {
  src: string[];
  x: number;
  y: number;
  w: number;
  h: number;
} | null;
const pointer = document.querySelector<HTMLElement>("#pointer")!,
  face = pointer.querySelector("span")!;
let frames = 0,
  idle = 0;
function wear(skin: Skin) {
  clearInterval(frames);
  if (!skin) {
    face.innerHTML =
      '<svg width="30" height="34" viewBox="0 0 30 34"><path d="M2 2v25l7-6 4 10 5-2-4-10h9z" fill="#5a48f5" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>';
    return;
  }
  const img = new Image();
  img.alt = "";
  img.src = skin.src[0];
  // Cursor files are made in pixels of the screen, not of the page.
  const k = 1 / devicePixelRatio;
  if (skin.w) img.style.width = skin.w * k + "px";
  else img.style.maxWidth = img.style.maxHeight = "64px";
  img.style.left = -skin.x * k + "px";
  img.style.top = -skin.y * k + "px";
  face.replaceChildren(img);
  let i = 0;
  if (skin.src.length > 1)
    frames = window.setInterval(
      () => (img.src = skin.src[++i % skin.src.length]),
      100,
    );
}
function hidePointer() {
  clearTimeout(idle);
  pointer.hidden = true;
  rest();
}
/** The window is hidden while there is nothing to show. */
function rest() {
  if (!marks.length && pointer.hidden)
    void invoke("command", { op: "clearMarks", args: {} });
}
wear(null);
void listen<Skin>("skin", ({ payload }) => wear(payload));
void listen<{ x: number; y: number; op: string } | null>(
  "pointer",
  ({ payload }) => {
    if (!payload) return hidePointer();
    pointer.hidden = false;
    pointer.style.transform = `translate(${payload.x * innerWidth}px, ${payload.y * innerHeight}px)`;
    pointer.classList.remove("press");
    void pointer.offsetWidth;
    if (!["hover", "scroll"].includes(payload.op))
      pointer.classList.add("press");
    clearTimeout(idle);
    idle = window.setTimeout(hidePointer, 60000);
  },
);
