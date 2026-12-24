// Short sounds of the app. All of them are CC0, see docs/dependencies.md.
// A theme may bring its own or silence some of them.
import { look } from "./theme";
/** Loudness of each sound next to the others. */
const LEVEL = {
  /** The window appears. It lasts as long as the animation, about 2.8 seconds. */
  launch: 0.32,
  /** A task has started. */
  run: 0.6,
  /** The agent has finished. */
  done: 1,
  error: 0.8,
  stop: 0.6,
  /** My Computer, Window or Ubuntu. */
  mode: 0.22,
  on: 0.6,
  off: 0.6,
  /** A choice in a list. */
  select: 0.5,
  open: 0.4,
  close: 0.35,
  /** A model is chosen, and a coin goes by. */
  coin: 1.6,
  chip: 0.3,
};
export type Sound = keyof typeof LEVEL;
const FILES = import.meta.glob<string>("./sounds/*.ogg", {
  query: "?inline",
  import: "default",
  eager: true,
});
let volume = 0,
  audio: AudioContext | null = null,
  master: GainNode,
  rest = 0,
  last = 0;
const ready = new Map<string, Promise<AudioBuffer>>();
/** From 0 to 100. */
export const setVolume = (v: number) => (volume = v / 100);
function source(name: Sound) {
  const own = look.sounds?.[name];
  if (own !== undefined) return own;
  if (name !== "chip") return FILES[`./sounds/${name}.ogg`];
  return FILES[`./sounds/chip-${1 + Math.floor(Math.random() * 3)}.ogg`];
}
/** With `since` the sound goes together with what began at that moment, even if
    it could start only later. */
export async function play(name: Sound, since?: number) {
  const src = volume > 0 && source(name);
  if (!src) return;
  // A fast wheel must not turn into a rattle.
  if (name === "chip") {
    if (performance.now() - last < 55) return;
    last = performance.now();
  }
  try {
    if (!audio) {
      audio = new AudioContext();
      master = audio.createGain();
      master.connect(audio.destination);
    }
    // The sound device is released when there is nothing to play.
    clearTimeout(rest);
    rest = window.setTimeout(() => void audio?.suspend(), 4000);
    if (audio.state !== "running") {
      const asked = performance.now();
      await audio.resume();
      // A late sound would only confuse.
      if (performance.now() - (since ?? asked) > (since ? 1200 : 400)) return;
    }
    if (!ready.has(src)) {
      const bytes = Uint8Array.from(
        atob(src.slice(src.indexOf(",") + 1)),
        (c) => c.charCodeAt(0),
      );
      ready.set(src, audio.decodeAudioData(bytes.buffer));
    }
    const node = audio.createBufferSource(),
      gain = audio.createGain();
    node.buffer = await ready.get(src)!;
    // Hearing is not linear, so the slider is squared.
    const level = LEVEL[name] * volume ** 2;
    // Only a long sound can be entered in the middle, and it has to be soft.
    const late =
      since && node.buffer.duration > 2
        ? Math.max(0, performance.now() - since) / 1000
        : 0;
    gain.gain.value = late ? 0 : level;
    if (late)
      gain.gain.linearRampToValueAtTime(level, audio.currentTime + 0.12);
    if (name === "chip") node.playbackRate.value = 0.94 + Math.random() * 0.12;
    node.connect(gain).connect(master);
    node.start(0, late);
  } catch (e) {
    // Without a sound device the app works as usual.
    console.warn(e);
  }
}
/** Switches and lists sound the same everywhere. */
document.addEventListener("change", (e) => {
  const node = e.target;
  if (node instanceof HTMLSelectElement) void play("select");
  else if (node instanceof HTMLInputElement && node.type === "checkbox")
    void play(node.checked ? "on" : "off");
});
