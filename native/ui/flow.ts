// The mark of the chosen environment. It is a tab that grows out of the lower
// edge and flows from one button to another like a drop.
import { onLook } from "./theme";
type Edge = { at: number; goal: number; to: number; speed: number };
const NS = "http://www.w3.org/2000/svg";
export function flow(nav: HTMLElement) {
  const box = document.createElement("div"),
    fill = document.createElement("i"),
    svg = document.createElementNS(NS, "svg"),
    line = document.createElementNS(NS, "path");
  box.className = "flow";
  box.ariaHidden = "true";
  svg.append(line);
  box.append(fill, svg);
  nav.prepend(box);
  const left: Edge = { at: 0, goal: 0, to: 0, speed: 0 },
    right: Edge = { at: 0, goal: 0, to: 0, speed: 0 };
  let chosen: HTMLElement | null = null,
    ahead = 0,
    before = 0,
    frame = 0;
  function draw() {
    const h = box.clientHeight,
      // In motion the drop is lower and its feet are longer.
      haste = Math.min(
        1,
        (Math.abs(left.speed) + Math.abs(right.speed)) / 1650,
      ),
      top = 4 + haste * 4,
      l = left.at,
      r = right.at,
      round = parseFloat(getComputedStyle(nav).borderTopLeftRadius) || 0,
      // The foot takes a third of the height, the corner most of the rest.
      foot = (h - top) * 0.36 * Math.min(1, 0.35 + round / 20),
      far = foot * (1.35 + haste * 0.9),
      c = Math.max(0, Math.min(round - 3, h - top - foot, (r - l) / 2)),
      k = c * 0.45;
    const side =
      `M${l - far} ${h}C${l - far * 0.42} ${h} ${l} ${h - foot * 0.12} ${l} ${h - foot}` +
      `L${l} ${top + c}C${l} ${top + k} ${l + k} ${top} ${l + c} ${top}` +
      `L${r - c} ${top}C${r - k} ${top} ${r} ${top + k} ${r} ${top + c}` +
      `L${r} ${h - foot}C${r} ${h - foot * 0.12} ${r + far * 0.42} ${h} ${r + far} ${h}`;
    fill.style.clipPath = `path("${side}Z")`;
    line.setAttribute("d", side);
  }
  /** The edge in front hurries, the one behind lags: this is what looks liquid. */
  function pull(e: Edge, quick: boolean, dt: number) {
    // Critical damping: it slows down by itself and never swings past the button.
    const k = quick ? 104 : 47;
    // The aim itself moves off gently, so there is no jerk at the start.
    e.goal += (e.to - e.goal) * (1 - Math.exp(-dt / 0.073));
    e.speed += ((e.goal - e.at) * k - e.speed * 2 * Math.sqrt(k)) * dt;
    e.at += e.speed * dt;
  }
  function step(now: number) {
    let dt = Math.min(0.05, (now - before) / 1000);
    before = now;
    for (; dt > 0; dt -= 0.004) {
      pull(left, ahead < 0, Math.min(dt, 0.004));
      pull(right, ahead > 0, Math.min(dt, 0.004));
    }
    const still = [left, right].every(
      (e) => Math.abs(e.to - e.at) < 0.1 && Math.abs(e.speed) < 1,
    );
    if (still) return settle();
    draw();
    frame = requestAnimationFrame(step);
  }
  function settle() {
    cancelAnimationFrame(frame);
    frame = 0;
    for (const e of [left, right]) {
      e.at = e.goal = e.to;
      e.speed = 0;
    }
    draw();
  }
  function aim() {
    if (!chosen) return;
    left.to = chosen.offsetLeft;
    right.to = chosen.offsetLeft + chosen.offsetWidth;
  }
  // A new language or window size moves the buttons, not the choice.
  new ResizeObserver(() => {
    aim();
    if (!frame) settle();
  }).observe(nav);
  onLook(() => !frame && settle());
  return (next: HTMLElement | null) => {
    if (!next || next === chosen) return;
    const first = !chosen;
    chosen = next;
    aim();
    if (first || matchMedia("(prefers-reduced-motion: reduce)").matches)
      return settle();
    ahead = Math.sign(left.to - left.at);
    if (frame) return;
    before = performance.now();
    frame = requestAnimationFrame(step);
  };
}
