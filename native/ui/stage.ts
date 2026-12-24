import { lens } from "./light";
import { look, onLook } from "./theme";
type Mood = "idle" | "listen" | "work" | "wait";
const hero = document.querySelector<HTMLElement>(".hero")!;
const sphere = document.getElementById("orb")!;
const stage = document.querySelector<HTMLCanvasElement>("#stage")!;
const mist = document.querySelector<HTMLCanvasElement>("#vapor")!;
const ctx = mist.getContext("2d")!;
const mask = document.createElement("canvas");
const ink = mask.getContext("2d", { willReadFrequently: true })!;
const status = document.getElementById("status")!;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
let mood: Mood = "idle",
  next = status.textContent!,
  active = next;
let draw = lens(stage, look);
const text = document.createElement("span");
text.textContent = active;
status.replaceChildren(text);
let started = 0,
  previous = 0,
  phase = 0,
  steady = 0,
  energy = 0,
  hearing = 0,
  dirty = true;
let holdUntil = 0,
  swapped = false,
  change = 0,
  intro = true,
  animating = true,
  request = 0;
let mx = 0,
  my = 0,
  radius = 0,
  lineY = 0,
  dpr = 1;
type Drop = { x: number; y: number; seed: number; lag: number };
let drops: Drop[] = [];
const ease = (t: number) => {
  const a = Math.min(1, Math.max(0, t));
  return a * a * (3 - 2 * a);
};
function schedule() {
  if (!request && !document.hidden) request = requestAnimationFrame(frame);
}
export function setCaption(value: string) {
  if (next === value) return;
  next = value;
  schedule();
}
/** Words of a phrase that is being spoken appear at once, without the vapor. */
export function setWords(value: string) {
  if (next === value && active === value && !animating) return;
  next = active = value;
  text.textContent = value;
  animating = intro = false;
  holdUntil = 0;
  drops = [];
  text.style.opacity = "1";
  text.style.filter = text.style.maskImage = "none";
  layoutText();
  schedule();
}
let begin: (at: number) => void;
/** The moment when the sphere begins to appear. */
export const appearing = new Promise<number>((done) => (begin = done));
export function setMood(value: Mood) {
  if (value !== mood) {
    mood = value;
    document.documentElement.dataset.mood = value;
    schedule();
  }
}
function measure() {
  const box = stage.getBoundingClientRect(),
    ball = sphere.getBoundingClientRect(),
    title = status.getBoundingClientRect();
  const ratio = window.devicePixelRatio || 1;
  dpr = Math.min(ratio, 2, Math.sqrt(1500000 / (box.width * box.height)));
  mx = ball.left - box.left + ball.width / 2;
  my = ball.top - box.top + ball.height / 2;
  radius = ball.width / 2;
  lineY = title.top - box.top + title.height / 2;
  // Keep the text crisp at native DPI and bound the cost of the glass shader.
  for (const c of [stage, mist]) {
    const scale = c === stage ? Math.min(dpr, 1.55) : dpr;
    const w = Math.round(box.width * scale),
      h = Math.round(box.height * scale);
    if (w !== c.width || h !== c.height) {
      c.width = w;
      c.height = h;
    }
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  layoutText();
  dirty = false;
}
function layoutText() {
  const style = getComputedStyle(status);
  const size = parseFloat(style.fontSize);
  const spacing = (parseFloat(style.letterSpacing) || 0) / size;
  const font = (px: number) => {
    ink.font = style.fontWeight + " " + px + "px " + style.fontFamily;
    ink.letterSpacing = spacing * px + "px";
  };
  font(size);
  const width = Math.min(1000, status.clientWidth * 0.96);
  const px = Math.max(
    21,
    Math.min(size, (size * width) / Math.max(1, ink.measureText(active).width)),
  );
  text.style.fontSize = px + "px";
  text.title = active;
  if (calm.matches || !animating || !look.vapor) return;
  // Sample the actual Onest glyphs. Every eddy ends at an opaque point in a letter.
  mask.width = Math.ceil(width + 4);
  mask.height = Math.ceil(px * 1.35);
  font(px);
  ink.textAlign = "center";
  ink.textBaseline = "middle";
  ink.fillText(active, mask.width / 2, mask.height / 2);
  const pixels = ink.getImageData(0, 0, mask.width, mask.height).data;
  let seed = 127;
  const random = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  const points: Drop[] = [];
  const step = Math.max(2, Math.round(px / 23));
  for (let y = 1; y < mask.height; y += step) {
    for (let x = 1; x < mask.width; x += step) {
      if (pixels[(y * mask.width + x) * 4 + 3] < 120) continue;
      const dx = x - mask.width / 2;
      points.push({
        x: mx + dx,
        y: lineY + y - mask.height / 2,
        seed: random(),
        lag: 0.17 * random() + (0.19 * Math.abs(dx)) / (mask.width / 2),
      });
    }
  }
  drops = points;
}
const glow = document.createElement("canvas");
glow.width = glow.height = 48;
const brush = glow.getContext("2d")!;
/** One droplet of the vapor that turns into letters. */
function dye(colors: string[]) {
  const gradient = brush.createRadialGradient(24, 24, 0, 24, 24, 24);
  [0, 0.21, 0.53, 1].forEach((at, i) => gradient.addColorStop(at, colors[i]));
  brush.clearRect(0, 0, 48, 48);
  brush.fillStyle = gradient;
  brush.fillRect(0, 0, 48, 48);
}
const DROPLET = ["#e4e6ff", "#a4aaff9c", "#927cff38", "#6859ff00"];
dye(DROPLET);
document.documentElement.dataset.mood = mood;
onLook((wrong) => {
  const [violet, , lilac, pearl] = look.colors.map((c) =>
    c.map((v) => Math.round(v * 255)).join(" "),
  );
  const own = document.documentElement.dataset.theme !== "dark";
  dye(
    own
      ? [
          `rgb(${pearl})`,
          `rgb(${lilac} / .61)`,
          `rgb(${violet} / .22)`,
          `rgb(${violet} / 0)`,
        ]
      : DROPLET,
  );
  // A picture is drawn by the page itself. A broken shader gives way to the usual one.
  draw = look.picture
    ? undefined
    : (look.shader &&
        lens(stage, look, look.shader, (e) =>
          wrong.push(["orb.glsl: {}", e.split("\n")[0]]),
        )) ||
      lens(stage, look);
  if (!draw) {
    hero.classList.remove("shader");
    const gl = stage.getContext("webgl2");
    gl?.clearColor(0, 0, 0, 0);
    gl?.clear(gl.COLOR_BUFFER_BIT);
  }
  dirty = true;
  schedule();
});
function vapor(t: number) {
  ctx.globalCompositeOperation = "lighter";
  const source = my + radius * 0.82;
  const amount = Math.max(1, drops.length / 1450);
  for (let i = 0; i < drops.length; i += amount) {
    const pt = drops[Math.floor(i)];
    const f = (t - pt.lag) / 0.72;
    if (f <= 0 || f >= 1) continue;
    const s = ease(f),
      w = Math.sin(Math.PI * f),
      a = pt.seed;
    const swirl = Math.sin(a * 6.28 + s * 6.4 + phase) * w;
    const x =
      mx +
      (pt.x - mx) * s * s +
      radius * (0.18 * (a - 0.5) * (1 - s) + swirl * 0.25);
    const y =
      source + (pt.y - source) * s + w * (14 * Math.sin(a * 13 + s * 6) - 12);
    const scale = 3 + 27 * (1 - s) + w * 10;
    ctx.globalAlpha = Math.min(
      0.68,
      (0.003 + Math.pow(s, 6) * 0.52) * w * amount * 1.55,
    );
    ctx.drawImage(glow, x - scale / 2, y - scale / 2, scale, scale);
  }
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = "source-over";
}
function replace() {
  active = next;
  text.textContent = active;
  layoutText();
}
function frame(now: number) {
  request = 0;
  if (document.hidden) return;
  if (!started) {
    started = previous = change = now;
    begin(now);
  }
  const elapsed = now - started;
  const reduced = calm.matches;
  if (dirty) measure();
  if (!radius) return;
  if (
    !reduced &&
    !animating &&
    (active === next || now < holdUntil) &&
    now - previous < (mood === "idle" || mood === "wait" ? 32 : 15)
  ) {
    schedule();
    return;
  }
  const dt = Math.min(0.08, (now - previous) / 1000);
  previous = now;
  energy +=
    ({ idle: 0.1, listen: 0.48, work: 1, wait: 0 }[mood] - energy) *
    (1 - Math.exp(-dt * 2.7));
  hearing += ((mood === "listen" ? 1 : 0) - hearing) * (1 - Math.exp(-dt * 3));
  if (!reduced) steady += dt * look.speed;
  if (!reduced) phase += dt * (0.24 + 0.52 * energy) * look.speed;
  if (reduced) {
    phase = 0.82;
    energy = { idle: 0.1, listen: 0.48, work: 1, wait: 0 }[mood];
    hearing = mood === "listen" ? 1 : 0;
  }
  ctx.clearRect(0, 0, mist.width / dpr, mist.height / dpr);
  if (!animating && active !== next && (reduced || now >= holdUntil)) {
    intro = false;
    swapped = false;
    animating = true;
    change = now;
    layoutText();
  }
  let plume = 0;
  if (reduced) {
    if (active !== next) replace();
    animating = false;
    text.style.opacity = "1";
    text.style.filter = "none";
    text.style.maskImage = "none";
  } else if (animating) {
    const age = now - change;
    const p = intro ? (age - 850) / 1820 : (age - 230) / 1040;
    if (!intro && age < 385) {
      const f = ease(age / 385);
      text.style.opacity = String(1 - f);
      text.style.filter = "blur(" + f * 6 + "px)";
    } else {
      if (!swapped || p < 0.3) {
        if (active !== next) replace();
        swapped = true;
      }
      const f = ease((p - 0.38) / 0.58);
      text.style.opacity = String(f);
      text.style.filter = f < 1 ? "blur(" + (1 - f) * 7 + "px)" : "none";
      const edge = f * 140;
      text.style.maskImage =
        f < 1
          ? "linear-gradient(90deg, transparent " +
            (18 - edge * 0.5) +
            "%, black " +
            (66 - edge * 0.5) +
            "%, black " +
            (34 + edge * 0.5) +
            "%, transparent " +
            (82 + edge * 0.5) +
            "%)"
          : "none";
    }
    if (p > 0 && p < 1.1 && look.vapor) {
      plume = Math.sin((Math.PI * p) / 1.1);
      vapor(p);
    }
    if (p >= 1.1) {
      holdUntil = now + 850;
      animating = false;
      drops = [];
      text.style.filter = "none";
      text.style.opacity = "1";
      text.style.maskImage = "none";
    }
  }
  const scale = stage.width / stage.clientWidth;
  // A shader of a theme gets a still size: it moves as it likes by itself.
  const breathe =
    reduced || look.shader
      ? 1
      : 1 + 0.012 * Math.sin(phase * 2.8) + 0.018 * energy;
  if (draw) {
    hero.classList.add("shader");
    draw(
      mx * scale,
      my * scale,
      radius * scale * breathe,
      phase,
      steady,
      reduced ? 1 : ease(elapsed / 2320),
      energy,
      hearing,
      plume,
      (lineY - my) / radius,
    );
  }
  if (!reduced || active !== next) schedule();
}
stage.addEventListener("webglcontextlost", (e) => {
  e.preventDefault();
  draw = undefined;
  hero.classList.remove("shader");
});
stage.addEventListener("webglcontextrestored", () => {
  draw = look.picture ? undefined : lens(stage, look, look.shader);
  schedule();
});
const invalidate = () => {
  dirty = true;
  schedule();
};
const observer = new ResizeObserver(invalidate);
for (const node of [hero, sphere, status]) observer.observe(node);
document.fonts.ready.then(invalidate);
document.addEventListener("visibilitychange", invalidate);
calm.addEventListener("change", invalidate);
window.addEventListener("resize", invalidate);
schedule();
