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
let routed = false;
const players = new Set<HTMLAudioElement>();
function render() {
  for (const id of ["endVoice", "stopVoice"])
    button(id).hidden = !peer && !routed;
  button("startVoice").disabled = share.disabled = !!peer;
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
  close();
  if (routed) {
    try {
      await send("voice_route", { name: "" });
      routed = false;
      route.textContent = "";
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
    if (!list.length && !routed)
      route.textContent = tr("No virtual cable found");
  } catch (e) {
    route.textContent = String(e);
  }
};
button("routeVoice").onclick = async () => {
  const name = cables.value;
  try {
    await send("voice_route", { name });
    routed = !!name;
    route.textContent = name || tr("Local playback");
    render();
  } catch (e) {
    route.textContent = String(e);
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
      const devices = (await navigator.mediaDevices.enumerateDevices()).filter(
        (d) =>
          d.kind === "audiooutput" &&
          d.label === output &&
          !["", "default", "communications"].includes(d.deviceId),
      );
      if (devices.length !== 1 || !audio.setSinkId)
        throw Error(tr("No virtual cable found"));
      await audio.setSinkId(devices[0].deviceId);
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
