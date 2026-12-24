// Puts a theme on. It works the same in all windows: the main one, answers
// over the desktop, and drawings. See docs/themes.md.
import { listen } from "@tauri-apps/api/event";
type Orb = {
  colors?: string[];
  core?: string;
  image?: string;
  speed?: number;
  vapor?: boolean;
  hidden?: boolean;
};
export type Theme = {
  id: string;
  error?: string;
  meta: {
    name?: string;
    colors?: Record<string, string>;
    style?: Record<string, string | number>;
    orb?: Orb;
    coins?: string[][];
    icons?: Record<string, string>;
    sounds?: Record<string, string | false>;
  };
  css: string;
  shader: string;
  files: Record<string, string>;
} | null;
type RGB = [number, number, number];
/** What cannot be said in CSS. The orb and the coins read it. */
export type Look = {
  /** Violet, ice, lilac and pearl, from 0 to 1. */
  colors: RGB[];
  core: RGB;
  shader: string;
  picture: boolean;
  speed: number;
  vapor: boolean;
  /** The window is light. */
  day: boolean;
  coins?: string[][];
  /** Sounds in place of the standard ones. An empty one is silence. */
  sounds?: Record<string, string>;
};
const STANDARD: Look = {
  colors: [
    [0.44, 0.25, 1],
    [0.23, 0.72, 1],
    [0.85, 0.51, 1],
    [0.93, 0.9, 1],
  ],
  core: [0.027, 0.027, 0.104],
  shader: "",
  picture: false,
  speed: 1,
  vapor: true,
  day: false,
};
export let look = STANDARD;
/** Colours from which the others follow. */
const BASE =
  "bg panel soft soft-2 line fg muted ink ink-text accent good bad warn".split(
    " ",
  );
const mix = (name: string, part: number, other = "transparent") =>
  `color-mix(in srgb, var(--${name}) ${part}%, ${other})`;
/** How the parts follow the base when a theme does not set them itself. */
const FOLLOW: [string, string][] = [
  ["panel", mix("bg", 94, "var(--fg)")],
  ["muted", mix("fg", 64, "var(--bg)")],
  ["soft", mix("fg", 7)],
  ["soft-2", mix("fg", 13)],
  ["line", mix("fg", 14)],
  ["ink", "var(--fg)"],
  ["ink-text", "var(--bg)"],
  ["ink-hover", mix("ink", 84, "var(--bg)")],
  ["window", "var(--bg)"],
  [
    "backdrop",
    `radial-gradient(ellipse 66% 76% at 50% 34%, ${mix("accent", 13)}, transparent 71%)`,
  ],
  ["top", "linear-gradient(180deg, var(--bg), transparent)"],
  ["top-fg", "var(--muted)"],
  ["top-icon", "var(--accent)"],
  ["nav-line", "var(--line)"],
  ["nav", mix("fg", 2)],
  ["tab-fg", "var(--fg)"],
  ["tab", mix("accent", 18)],
  ["tab-line", mix("accent", 36)],
  ["tab-icon", "var(--accent)"],
  ["frame", "var(--muted)"],
  ["option", "var(--bg)"],
  ["switch-off", mix("fg", 22)],
  ["switch", "var(--accent)"],
  ["switch-warn", "var(--warn)"],
  [
    "orb",
    `radial-gradient(circle at 36% 24%, var(--fg), var(--accent) 45%, var(--bg))`,
  ],
  ["orb-shadow", `0 0 80px ${mix("accent", 36)}`],
  [
    "caption",
    `linear-gradient(108deg, ${mix("accent", 34, "var(--fg)")}, var(--fg) 50%, ${mix("accent", 20, "var(--fg)")})`,
  ],
  ["subtitle", "var(--muted)"],
  ["composer-line", mix("accent", 30)],
  ["composer", "var(--panel)"],
  ["composer-focus", "var(--accent)"],
  [
    "composer-focus-shadow",
    `0 0 0 3px ${mix("accent", 14)}, var(--composer-shadow)`,
  ],
  ["caret", "var(--accent)"],
  ["record-fg", "var(--fg)"],
  ["record", mix("accent", 12)],
  ["record-hover", mix("accent", 24)],
  ["record-live", "var(--accent)"],
  ["record-live-fg", "var(--bg)"],
  ["send", "var(--ink)"],
  ["send-fg", "var(--ink-text)"],
  ["send-hover", "var(--ink-hover)"],
  ["chips", mix("fg", 84, "var(--bg)")],
  ["card", "var(--panel)"],
  ["hint", "var(--muted)"],
  ["drawer", "var(--panel)"],
  ["scrollbar", mix("fg", 24)],
  ["dock", "var(--panel)"],
  ["dock-fg", "var(--fg)"],
  ["dock-line", "var(--line)"],
  ["dock-hover", "var(--soft-2)"],
  ["dock-muted", "var(--muted)"],
  ["pulse", "var(--accent)"],
  ["pulse-paused", "var(--warn)"],
  ["dialog", "var(--panel)"],
  ["shade", mix("bg", 72)],
  ["pointer", "var(--accent)"],
];
const SOFT_SHADOWS: [string, string][] = [
  ["composer-shadow", "0 12px 40px #0000001a"],
  ["drawer-shadow", "0 18px 60px #0000002e"],
  ["dialog-shadow", "0 18px 60px #0000002e"],
  ["dock-shadow", "0 8px 26px #00000024"],
];
/** Any CSS colour as numbers. */
function rgb(color: string): RGB | null {
  if (!CSS.supports("color", color)) return null;
  const c = document.createElement("canvas");
  c.width = c.height = 1;
  const ink = c.getContext("2d")!;
  ink.fillStyle = color;
  ink.fillRect(0, 0, 1, 1);
  const [r, g, b] = ink.getImageData(0, 0, 1, 1).data;
  return [r / 255, g / 255, b / 255];
}
/** Turns the hue and sets the lightness, both the way HSL does it. */
function shift([r, g, b]: RGB, turn: number, light: number): RGB {
  const max = Math.max(r, g, b),
    min = Math.min(r, g, b),
    d = max - min,
    l = (max + min) / 2;
  const s = d ? d / (1 - Math.abs(2 * l - 1)) : 0;
  const h = !d
    ? 0
    : max === r
      ? ((g - b) / d + 6) % 6
      : max === g
        ? (b - r) / d + 2
        : (r - g) / d + 4;
  const at = (n: number) => {
    const k = (n + h * 2 + turn / 30 + 12) % 12;
    return (
      light -
      s * Math.min(light, 1 - light) * Math.max(-1, Math.min(k - 3, 9 - k, 1))
    );
  };
  return [at(0), at(8), at(4)];
}
const sheet = new CSSStyleSheet();
/** Words for the user and what to put in place of {}. They are translated later:
    windows with drawings do not need the dictionary. */
export type Wrong = [string, string][];
const watchers: ((wrong: Wrong) => void)[] = [];
/** Follows a change of the look. Mistakes found on the way go to `wrong`. */
export const onLook = (f: (wrong: Wrong) => void) => watchers.push(f);
/** Applies a theme and returns what is wrong with it. */
export function wear(theme: Theme): Wrong {
  const root = document.documentElement;
  const wrong: Wrong = [];
  root.dataset.theme = theme?.id ?? "dark";
  look = STANDARD;
  film("");
  sheet.replaceSync("");
  if (theme?.error) wrong.push(["{}", theme.error]);
  if (theme && !theme.error) {
    try {
      dress(theme, wrong);
    } catch (e) {
      // A mistake in a theme must not leave the window half dressed.
      wrong.push(["{}", String(e)]);
      look = STANDARD;
      sheet.replaceSync("");
    }
  }
  for (const f of watchers) f(wrong);
  return wrong;
}
function dress(theme: NonNullable<Theme>, wrong: Wrong) {
  const { meta, files } = theme,
    rules: string[] = [],
    known = getComputedStyle(document.documentElement);
  const file = (name: string) => {
    const path = name.replace(/^\.\//, "").replaceAll("\\", "/");
    if (!files[path]) wrong.push(["No file {}", name]);
    return files[path];
  };
  // ---- values
  const values = new Map<string, string>();
  for (const [name, raw] of Object.entries({
    ...meta.colors,
    ...meta.style,
  })) {
    const value = typeof raw === "number" ? raw + "px" : String(raw);
    if (!known.getPropertyValue("--" + name)) wrong.push(["No value {}", name]);
    else if (
      /[;{}]/.test(value) ||
      (BASE.includes(name) && !CSS.supports("color", value))
    )
      wrong.push([name + ": {}", value]);
    else values.set(name, value);
  }
  const light = values.get("scheme") === "light";
  const changed = new Set(values.keys());
  const base = [...changed].some((v) => BASE.includes(v));
  const follow = light ? [...SOFT_SHADOWS, ...FOLLOW] : FOLLOW;
  if (base)
    for (const [name, value] of follow) {
      if (values.has(name)) continue;
      const needs = [...value.matchAll(/var\(--([\w-]+)\)/g)].map((m) => m[1]);
      if (needs.length && !needs.some((v) => changed.has(v))) continue;
      changed.add(name);
      values.set(name, value);
    }
  rules.push(`:root{${[...values].map(([k, v]) => `--${k}:${v}`).join(";")}}`);
  // ---- icons
  for (const [name, path] of Object.entries(meta.icons ?? {})) {
    const src = file(path);
    if (!src || !/^[\w-]+$/.test(name)) continue;
    const box = `.lucide-${name}`;
    rules.push(`${box}>*{display:none}`);
    rules.push(
      src.startsWith("data:image/svg")
        ? `${box}{background:currentColor;mask:url("${src}") center/contain no-repeat}`
        : `${box}{background:url("${src}") center/contain no-repeat}`,
    );
  }
  // ---- the orb
  const orb = meta.orb ?? {},
    accent = rgb(values.get("accent") ?? ""),
    colors = [...STANDARD.colors];
  let core = STANDARD.core;
  if (accent) {
    colors[0] = shift(accent, 0, 0.6);
    colors[1] = shift(accent, -52, 0.62);
    colors[2] = shift(accent, 24, 0.74);
    colors[3] = shift(accent, 0, 0.95);
    core = shift(accent, 0, 0.065);
  }
  (orb.colors ?? []).slice(0, 4).forEach((c, i) => {
    const v = rgb(c);
    if (v) colors[i] = v;
    else wrong.push(["orb.colors: {}", c]);
  });
  if (orb.core) core = rgb(orb.core) ?? core;
  const image = orb.image && file(orb.image);
  if (image && !image.startsWith("data:video"))
    rules.push(
      `#orb{background:url("${image}") center/contain no-repeat;box-shadow:none;border-radius:0}`,
    );
  if (orb.hidden) rules.push("#orb{visibility:hidden}");
  look = {
    colors,
    core,
    shader: theme.shader,
    picture: !!image || !!orb.hidden,
    speed: Number(orb.speed ?? 1) || 0,
    vapor: orb.vapor !== false,
    day: light,
    coins: meta.coins?.filter(
      (c) => Array.isArray(c) && c.length === 3 && c.every((v) => rgb(v)),
    ),
    sounds: Object.fromEntries(
      Object.entries(meta.sounds ?? {}).map(([name, path]) => [
        name,
        path ? (file(path) ?? "") : "",
      ]),
    ),
  };
  film(image?.startsWith("data:video") ? image : "");
  // ---- styles
  const css = theme.css.replace(
    /url\(\s*(["']?)(?!data:|#)([^"')]+)\1\s*\)/g,
    (all, _q, name) => {
      const src = file(name);
      return src ? `url("${src}")` : all;
    },
  );
  sheet.replaceSync(
    `@layer theme{${rules.join("\n")}}\n@layer theme{${css}\n}`,
  );
}
/** A theme may show a video in place of the orb. */
function film(src: string) {
  const box = document.getElementById("orb");
  if (!box) return;
  box.replaceChildren();
  if (!src) return;
  const v = document.createElement("video");
  v.src = src;
  v.autoplay = v.loop = v.muted = v.playsInline = true;
  v.style.cssText = "width:100%;height:100%;object-fit:contain";
  box.append(v);
}
document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
/** The look given with the window, then every change of it. */
export function dressed(show: (wrong: Wrong, theme: Theme) => void) {
  const first = (window as { __LOOK__?: Theme }).__LOOK__ ?? null;
  show(wear(first), first);
  void listen<Theme>("theme", ({ payload }) => show(wear(payload), payload));
}
