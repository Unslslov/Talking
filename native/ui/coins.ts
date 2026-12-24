// A vertical loop of coins. The front one is the model being chosen.
export type Model = { id: string; name: string; service?: string };
export type Face = { src: string; own: boolean } | null;
import { look } from "./theme";
const METALS = [
  ["#ff8f7a", "#d23a2b", "#6d150f"],
  ["#d7a6ff", "#8a3ff0", "#3a1386"],
  ["#f3f2fa", "#a9a7bd", "#54526a"],
  ["#8fc0ff", "#2a6df0", "#0f2c80"],
  ["#ffe08a", "#e09a1c", "#7a4a06"],
  ["#8ff0c4", "#1fa870", "#0a5236"],
];
function hash(t: string) {
  let n = 0;
  for (const c of t
    .toLowerCase()
    .replace(/[^a-z]/g, "")
    .slice(0, 5))
    n = (n * 31 + c.charCodeAt(0)) >>> 0;
  return n;
}
/** Two letters for a coin without a picture. */
const letters = (name: string) =>
  (name.match(/[A-ZА-Я]/g) || [name[0] || "?"]).slice(0, 2).join("");
export function coin(model: Model, face: Face) {
  const el = document.createElement("div"),
    metals = look.coins?.length ? look.coins : METALS,
    [light, mid, dark] =
      metals[hash(model.id.replace(/^\w+:(.*\/)?/, "")) % metals.length];
  el.className = "coin";
  el.style.setProperty("--light", light);
  el.style.setProperty("--mid", mid);
  el.style.setProperty("--dark", dark);
  // Thin slices one behind another give the coin its thickness.
  for (let i = 0; i < 9; i++) {
    const edge = document.createElement("i");
    edge.style.transform = `translateZ(${i - 4}px)`;
    el.append(edge);
  }
  for (const side of ["front", "back"]) {
    const plate = document.createElement("span");
    plate.className = side;
    if (face) {
      const img = new Image();
      img.alt = "";
      img.src = face.src;
      img.onerror = () => plate.replaceChildren(letters(model.name));
      plate.append(img);
    } else plate.textContent = letters(model.name);
    el.append(plate);
  }
  return el;
}
export class Wheel {
  models: Model[] = [];
  private rows: { row: HTMLElement; coin: HTMLElement }[] = [];
  private at = 0;
  private goal = 0;
  private spin = 0;
  private alive = false;
  constructor(
    private box: HTMLElement,
    private changed: (m: Model) => void,
    private chosen: () => void,
    private passed: () => void,
  ) {
    box.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        this.nudge += e.deltaY / 100;
        const n = Math.trunc(this.nudge);
        if (n) {
          this.nudge -= n;
          this.go(this.goal + n);
        }
      },
      { passive: false },
    );
    box.addEventListener("keydown", (e) => {
      const n = { ArrowDown: 1, ArrowUp: -1, PageDown: 3, PageUp: -3 }[e.key];
      if (n) {
        e.preventDefault();
        this.go(this.goal + n);
      } else if (e.key === "Enter") {
        e.preventDefault();
        this.chosen();
      }
    });
  }
  private nudge = 0;
  private get ring() {
    return this.models.length >= 6;
  }
  private get index() {
    const n = this.models.length || 1;
    return ((this.goal % n) + n) % n;
  }
  get current() {
    return this.models[this.index];
  }
  private offset(i: number) {
    const d = i - this.at,
      n = this.models.length;
    return this.ring ? d - n * Math.round(d / n) : d;
  }
  /** Shows the coins and keeps the chosen one in front. */
  fill(models: Model[], id: string) {
    this.models = models;
    this.rows = models.map((m, i) => {
      const row = document.createElement("div"),
        name = document.createElement("b"),
        c = coin(m, null);
      row.className = "slot";
      row.role = "option";
      name.textContent = m.name;
      if (m.service) {
        const from = document.createElement("small");
        from.textContent = m.service;
        name.append(from);
      }
      row.append(c, name);
      row.onclick = () =>
        i === this.index
          ? this.chosen()
          : this.go(this.goal + Math.round(this.offset(i)));
      return { row, coin: c };
    });
    this.box.replaceChildren(...this.rows.map((r) => r.row));
    this.goal = this.at = Math.max(
      0,
      models.findIndex((m) => m.id === id),
    );
    this.go(this.goal);
  }
  face(id: string, face: Face) {
    const i = this.models.findIndex((m) => m.id === id);
    if (i < 0) return;
    const next = coin(this.models[i], face);
    this.rows[i].coin.replaceWith(next);
    this.rows[i].coin = next;
    this.place(performance.now());
  }
  go(i: number) {
    // A long list is a ring, a short one has ends.
    const next = this.ring
      ? i
      : Math.max(0, Math.min(this.models.length - 1, i));
    if (next !== this.goal) {
      this.spin += Math.sign(next - this.goal) * 360;
      this.passed();
    }
    this.goal = next;
    this.rows.forEach(
      (r, k) => (r.row.ariaSelected = String(k === this.index)),
    );
    if (this.current) this.changed(this.current);
  }
  run() {
    if (this.alive) return;
    this.alive = true;
    const step = (t: number) => {
      if (!this.alive) return;
      this.at += (this.goal - this.at) * 0.13;
      this.spin *= 0.9;
      this.place(t);
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }
  stop() {
    this.alive = false;
  }
  private place(t: number) {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    this.rows.forEach(({ row, coin }, i) => {
      const d = this.offset(i),
        far = Math.abs(d);
      row.hidden = far > 2.9;
      if (row.hidden) return;
      const wave = still ? 0 : Math.sin(t * 0.0013 + i);
      // Neighbours lean away along an arc, like a falling row of coins.
      row.style.transform = `translate(${-26 * far ** 1.6}px, ${d * 104 - Math.sign(d) * far ** 2 * 7}px) scale(${1 - 0.17 * far})`;
      row.style.opacity = String(Math.max(0, 1 - far * 0.33));
      row.style.zIndex = String(10 - Math.round(far));
      coin.style.transform = `rotateX(${d * -30 + (still ? 0 : this.spin * (1 - Math.min(1, far)))}deg) rotateY(${26 * wave - 16}deg) rotateZ(${d * -9}deg)`;
    });
  }
}
