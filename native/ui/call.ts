import { tr } from "./lang";
import { invoke } from "@tauri-apps/api/core";
const send = <T>(op: string, args: unknown = {}) =>
  invoke<T>("command", { op, args });
const button = (id: string) => document.getElementById(id) as HTMLButtonElement;
const cables = document.getElementById("cables") as HTMLSelectElement;
const share = document.getElementById("shareRealtime") as HTMLInputElement;
const route = button("routeState"),
  status = button("voiceState");
let peer: RTCPeerConnection | undefined, mic: MediaStream | undefined;
const mode = document.getElementById("callMode") as HTMLSelectElement;
const input = (id: string) => document.getElementById(id) as HTMLInputElement;
const micGain = input("micGain"),
  voiceGain = input("voiceGain");
const micPeak = document.getElementById("micPeak") as HTMLMeterElement;
const testPeak = document.getElementById("testPeak") as HTMLMeterElement;
let micPlayer: HTMLAudioElement | undefined;
let checking = false,
  ready = false,
  canInstall = false,
  unsafeDefault = false;
export function cableLevel(peak: number) {
  testPeak.value = peak;
}
function volume(control: HTMLInputElement) {
  return control.valueAsNumber / 100;
}
for (const [control, id] of [
  [micGain, "micValue"],
  [voiceGain, "voiceValue"],
] as const) {
  control.oninput = () => {
    button(id).textContent = control.value + "%";
    if (control === micGain && micPlayer) micPlayer.volume = volume(control);
    if (control === voiceGain)
      for (const audio of players)
        if (audio.sinkId) audio.volume = volume(control);
  };
}
voiceGain.onchange = async () => {
  if (!routed || mode.value === "mic") return;
  try {
    await send("cable_gain", { gain: voiceGain.valueAsNumber });
  } catch (e) {
    route.textContent = String(e);
  }
};
const guide = document.getElementById("callGuide") as HTMLDetailsElement;
guide.ontoggle = () => {
  if (guide.open && !checking) void inspectDriver(false);
};
const app = document.getElementById("callApp") as HTMLSelectElement;
app.onchange = () => {
  button("discordSteps").hidden = app.value !== "Discord";
  button("zoomSteps").hidden = app.value !== "Zoom";
};
button("driverOrigin").onclick = () =>
  send("link", { url: "https://vb-audio.com/Cable/" }).catch((e) => {
    button("driverInfo").textContent = String(e);
  });
type Driver = {
  ready: boolean;
  installed: boolean;
  restart: boolean;
  bundled: boolean;
  changed: boolean;
  unsafeDefault: boolean;
  defaults: string[];
  previous: string[];
};
async function preflight(name: string) {
  if (!name.includes("VB-Audio Virtual Cable")) return;
  const d = await send<Driver>("cable_status");
  if (d.restart) throw Error(tr("Restart Windows to finish installation."));
  if (d.unsafeDefault)
    throw Error(
      tr(
        "Check your Windows default microphone and headphones before sharing.",
      ),
    );
  if (!d.ready) throw Error(tr("No virtual cable found"));
}
async function inspectDriver(install: boolean) {
  if (checking) return;
  checking = true;
  const info = button("driverInfo");
  info.textContent = install ? tr("Waiting for the driver installer…") : "";
  button("testResult").textContent = "";
  ready = canInstall = false;
  render();
  try {
    const d = await send<Driver>(
      install ? "cable_install" : "cable_status",
      install ? { consent: true } : {},
    );
    unsafeDefault = d.unsafeDefault;
    ready = d.ready && !d.restart && !unsafeDefault;
    canInstall = d.bundled && !d.installed;
    info.textContent = [
      tr(
        d.restart
          ? "Restart Windows to finish installation."
          : d.ready
            ? "VB-CABLE is ready."
            : d.installed
              ? "VB-CABLE is installed but unavailable. Check Windows sound settings."
              : "VB-CABLE is missing.",
      ),
      !d.installed && !d.bundled
        ? tr("Use Talking-Setup.exe to add the driver package.")
        : "",
      tr("Windows defaults") + " · " + d.defaults.join(" / "),
      d.changed ? tr("Previous devices") + " · " + d.previous.join(" / ") : "",
      d.changed || d.unsafeDefault
        ? tr(
            "Check your Windows default microphone and headphones before sharing.",
          )
        : "",
    ]
      .filter(Boolean)
      .join(" ");
    if (install && d.installed)
      cables.replaceChildren(new Option(tr("Local playback"), ""));
  } catch (e) {
    canInstall = install;
    info.textContent = String(e);
  } finally {
    checking = false;
    render();
  }
}
button("driverCheck").onclick = () => inspectDriver(false);
button("driverInstall").onclick = () => inspectDriver(true);
button("driverTest").onclick = async () => {
  if (!ready || checking || routed || peer || applying) return;
  checking = true;
  render();
  const result = button("testResult");
  result.textContent = tr("Testing the cable…");
  try {
    const d = await send<{ active: number }>("cable_test", { consent: true });
    result.textContent = tr("Local signal confirmed") + " · " + d.active;
  } catch (e) {
    result.textContent =
      tr("Disconnect from calls and try again.") + " " + String(e);
  } finally {
    checking = false;
    testPeak.value = 0;
    render();
  }
};
let routed = false,
  applying = false;
let live: AbortController | undefined;
async function sink(audio: HTMLAudioElement, output: string) {
  const devices = (await navigator.mediaDevices.enumerateDevices()).filter(
    (d) =>
      d.kind === "audiooutput" &&
      d.label === output &&
      !["", "default", "communications"].includes(d.deviceId),
  );
  if (devices.length !== 1 || !audio.setSinkId)
    throw Error(tr("No virtual cable found"));
  await audio.setSinkId(devices[0].deviceId);
  if (audio.sinkId !== devices[0].deviceId)
    throw Error(tr("No virtual cable found"));
}

// Windows mixes this local stream and SAPI on the same playback endpoint.
// No microphone data goes through the planner or the Realtime connection.
async function forward(output: string, signal: AbortSignal) {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { echoCancellation: true, noiseSuppression: true },
  });
  const audio = new Audio();
  let ctx: AudioContext | undefined,
    frame = 0;
  const dispose = () => {
    if (micPlayer === audio) micPlayer = undefined;
    cancelAnimationFrame(frame);
    void ctx?.close();
    micPeak.hidden = true;
    micPeak.value = 0;
    audio.pause();
    audio.srcObject = null;
    stream.getTracks().forEach((t) => t.stop());
  };
  if (signal.aborted) {
    dispose();
    signal.throwIfAborted();
  }
  signal.addEventListener("abort", dispose, { once: true });
  const track = stream.getAudioTracks()[0];
  if (
    !track?.label ||
    /cable|voicemeeter|stereo mix|стерео микшер|loopback/i.test(track.label)
  )
    throw Error(tr("Choose a physical microphone in Windows"));
  const lost = () => {
    if (signal.aborted) return;
    void stopVoice();
    route.textContent = tr("Microphone sharing stopped");
  };
  track.addEventListener("ended", lost, { signal });
  audio.addEventListener("error", lost, { signal });
  navigator.mediaDevices.addEventListener("devicechange", lost, { signal });
  await sink(audio, output);
  signal.throwIfAborted();
  if (track.readyState !== "live")
    throw Error(tr("Microphone sharing stopped"));
  ctx = new AudioContext();
  const analyser = ctx.createAnalyser();
  ctx.createMediaStreamSource(stream).connect(analyser);
  const samples = new Float32Array(analyser.fftSize);
  micPeak.hidden = false;
  const update = () => {
    analyser.getFloatTimeDomainData(samples);
    let peak = 0;
    for (const sample of samples) peak = Math.max(peak, Math.abs(sample));
    micPeak.value = peak * audio.volume;
    frame = requestAnimationFrame(update);
  };
  micPlayer = audio;
  audio.volume = volume(micGain);
  update();
  audio.srcObject = stream;
  await audio.play();
  return track.label;
}
cables.onchange = () => {
  mode.value = "assistant";
  render();
};
mode.onchange = () => render();
const players = new Set<HTMLAudioElement>();
function render() {
  for (const id of ["endVoice", "stopVoice"])
    button(id).hidden = !peer && !routed && !applying;
  const locked = applying || routed || !!peer || checking;
  button("driverInstall").hidden = !canInstall;
  button("driverInstall").disabled = locked;
  button("driverCheck").disabled = checking;
  button("driverTest").disabled = locked || !ready;
  button("mixLevels").hidden = !cables.value;
  button("micLevelRow").hidden = mode.value === "assistant";
  button("voiceLevelRow").hidden = mode.value === "mic";
  micGain.disabled = voiceGain.disabled = applying || checking;
  button("routeVoice").disabled = locked || (!!cables.value && unsafeDefault);
  button("listCables").disabled = cables.disabled = locked;
  mode.disabled = locked || !cables.value;
  button("micNotice").hidden = mode.value === "assistant";
  share.disabled = !!peer || applying || mode.value === "mic";
  button("startVoice").disabled =
    checking || !!peer || applying || mode.value === "mic";
}
function close() {
  const old = peer;
  peer = undefined;
  old?.close();
  mic?.getTracks().forEach((t) => t.stop());
  mic = undefined;
  for (const p of players) {
    p.pause();
    p.srcObject = null;
    p.remove();
  }
  players.clear();
  status.textContent = "";
  render();
}
export async function stopVoice() {
  live?.abort();
  live = undefined;
  close();
  if (routed) {
    try {
      await send("voice_route", { name: "" });
      routed = false;
      route.textContent = "";
      mode.value = "assistant";
    } catch (e) {
      route.textContent = String(e);
    }
  }
  render();
}
for (const id of ["endVoice", "stopVoice"]) button(id).onclick = stopVoice;
button("listCables").onclick = async () => {
  try {
    const list = await send<string[]>("voice_outputs");
    cables.replaceChildren(
      new Option(tr("Local playback"), ""),
      ...list.map((n) => new Option(n, n)),
    );
    mode.value = "assistant";
    route.textContent = "";
    render();
    if (!list.length && !routed)
      route.textContent = tr("No virtual cable found");
  } catch (e) {
    route.textContent = String(e);
  }
};
button("routeVoice").onclick = async () => {
  const name = cables.value;
  const controller = new AbortController();
  live = controller;
  applying = true;
  render();
  try {
    await preflight(name);
    controller.signal.throwIfAborted();
    const micOnly = mode.value === "mic";
    const label =
      mode.value === "assistant" ? "" : await forward(name, controller.signal);
    controller.signal.throwIfAborted();
    const gain = voiceGain.valueAsNumber;
    await send(
      "voice_route",
      micOnly
        ? { name, micOnly }
        : name && gain !== 100
          ? { name, gain }
          : { name },
    );
    if (controller.signal.aborted) {
      if (name) await send("voice_route", { name: "" });
      return;
    }
    routed = !!name;
    route.textContent = name
      ? [mode.selectedOptions[0].text, label, name].filter(Boolean).join(" · ")
      : tr("Local playback");
  } catch (e) {
    if (!controller.signal.aborted) route.textContent = String(e);
    controller.abort();
  } finally {
    applying = false;
    render();
  }
};
button("startVoice").onclick = async () => {
  const output = share.checked ? cables.value : "";
  if (share.checked && !output) {
    status.textContent = tr("No virtual cable found");
    return;
  }
  const pc = new RTCPeerConnection();
  peer = pc;
  render();
  status.textContent = tr("Connecting microphone…");
  const fail = (e: unknown) => {
    if (peer === pc) {
      close();
      status.textContent = String(e);
    }
  };
  const timeout = setTimeout(() => fail(tr("Connection failed")), 40000);
  pc.onconnectionstatechange = () => {
    if (pc !== peer) return;
    if (pc.connectionState === "connected") {
      clearTimeout(timeout);
      status.textContent =
        "● OpenAI Realtime · " + (output || tr("Local playback"));
    }
    if (["failed", "closed", "disconnected"].includes(pc.connectionState))
      fail(tr("Connection failed"));
  };
  try {
    await preflight(output);
    if (pc !== peer) return;
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true },
    });
    if (pc !== peer) {
      stream.getTracks().forEach((t) => t.stop());
      return;
    }
    mic = stream;
    const track = stream.getAudioTracks()[0];
    track.onended = () => fail(tr("Connection failed"));
    pc.addTrack(track, stream);
    const audio = new Audio();
    players.add(audio);
    document.body.append(audio);
    if (output) {
      await sink(audio, output);
      audio.volume = volume(voiceGain);
    }
    if (pc !== peer) return;
    pc.ontrack = ({ track }) => {
      if (pc !== peer) return;
      audio.srcObject = new MediaStream([track]);
      audio.play().catch(fail);
    };
    pc.createDataChannel("oai-events");
    const offer = await pc.createOffer();
    await pc.setLocalDescription(offer);
    if (pc !== peer) return;
    const answer = await send<{ sdp: string }>("voice_offer", {
      consent: true,
      sdp: offer.sdp,
    });
    if (pc === peer)
      await pc.setRemoteDescription({ type: "answer", sdp: answer.sdp });
  } catch (e) {
    fail(e);
  }
};
window.addEventListener("pagehide", stopVoice);
