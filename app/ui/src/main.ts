// UI de contrôle : DOM uniquement ; la logique pure est dans labels.ts et live.ts.

import { connect } from "../../../overlay/src/connection.ts";
import type { Settings } from "../../../overlay/src/protocol.ts";
import * as api from "./api.ts";
import { captureLabel, colorPatch, obsLabel, sliderPatch, stateLabel, type SliderKey } from "./labels.ts";
import { applyMessage, initialLive, tick } from "./live.ts";

const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const sourceSel = $<HTMLSelectElement>("#source");
const sliders = [...document.querySelectorAll<HTMLInputElement>("[data-slider]")];
const colors = [...document.querySelectorAll<HTMLInputElement>("[data-color]")];
const noticeEl = $("#notice");
const toggleBtn = $<HTMLButtonElement>("#toggle");

const live = initialLive();
let startupError: string | null = null;
let wsUrl: string | null = null;
let stopWs: (() => void) | null = null;
let raf = 0;
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

function notify(text: string): void {
  noticeEl.textContent = text;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (noticeEl.textContent = ""), 8000);
}

const report = (e: unknown) => notify(String(e));

function showSettings(s: Settings): void {
  for (const el of sliders) {
    if (el === document.activeElement) continue;
    const key = el.dataset.slider as SliderKey;
    el.value = String(key === "effect_intensity" ? s.visual.effect_intensity : s.analysis[key]);
  }
  for (const el of colors) {
    if (el === document.activeElement) continue;
    el.value = el.dataset.color === "primary" ? s.visual.primary_color : s.visual.secondary_color;
  }
}

async function refreshSources(selected: string | null): Promise<void> {
  const list = await api.listSources();
  sourceSel.replaceChildren(
    ...list.map((s) => new Option(`${s.active ? "● " : ""}${s.label}`, s.id)),
  );
  if (selected && !list.some((s) => s.id === selected)) {
    sourceSel.add(new Option(`${selected} (absente)`, selected));
  }
  if (selected) sourceSel.value = selected;
}

function render(): void {
  const cap = captureLabel(live.status, startupError);
  const pill = $("#capture");
  pill.textContent = cap.text;
  pill.className = `pill ${cap.tone}`;
  $("#level").style.width = `${Math.round(live.level * 100)}%`;
  $("#light-bass").style.opacity = String(0.15 + 0.85 * live.bass);
  $("#light-beat").style.opacity = String(0.15 + 0.85 * live.beat);
  $("#light-drop").style.opacity = String(0.15 + 0.85 * live.drop);
  $("#state").textContent = live.state ? stateLabel(live.state) : "—";
  $("#obs").textContent = obsLabel(live.status?.clients ?? 0);
  const active = live.status && live.status.capture !== "stopped";
  toggleBtn.textContent = active ? "Arrêter la capture" : "Lancer la capture";
}

function startLive(): void {
  if (wsUrl && !stopWs) {
    stopWs = connect(
      wsUrl,
      {
        onMessage: (msg) => {
          applyMessage(live, msg);
          if (msg.type === "settings" || msg.type === "hello") showSettings(msg.settings);
        },
        onOpen: () => (live.connected = true),
        onClose: () => (live.connected = false),
      },
      "preview",
    );
  }
  let last = performance.now();
  const loop = (now: number) => {
    tick(live, Math.min(now - last, 100));
    last = now;
    render();
    raf = requestAnimationFrame(loop);
  };
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}

/** Fenêtre cachée : plus de WebSocket ni d'animation (la capture et OBS continuent). */
function stopLive(): void {
  stopWs?.();
  stopWs = null;
  live.connected = false;
  cancelAnimationFrame(raf);
}

async function init(): Promise<void> {
  void api.onNotice(notify);
  const state = await api.getState();
  startupError = state.startup_error;
  if (state.last_notice) notify(state.last_notice);
  const snap = state.snapshot;
  if (!snap) {
    render();
    return;
  }
  showSettings(snap.settings);
  $("#win10").hidden = snap.app_capture_supported;
  $("#url").textContent = snap.overlay_url;
  $<HTMLIFrameElement>("#preview").src = `${snap.overlay_url}?preview=1`;
  wsUrl = snap.overlay_url.replace(/^http/, "ws").replace(/\/overlay$/, "/ws");
  await refreshSources(snap.source).catch(report);
  startLive();
}

/** La liste suit la source réellement capturée (seul le dernier choix est appliqué). */
function syncSource(snap: api.Snapshot): void {
  if (snap.source && [...sourceSel.options].some((o) => o.value === snap.source)) {
    sourceSel.value = snap.source;
  }
}

function select(id: string): void {
  api.selectSource(id).then(syncSource).catch(report);
}

sourceSel.addEventListener("change", () => select(sourceSel.value));

$("#refresh").addEventListener("click", () => {
  refreshSources(sourceSel.value || null).catch(report);
});

for (const el of sliders) {
  el.addEventListener("input", () => {
    api.updateSettings(sliderPatch(el.dataset.slider as SliderKey, Number(el.value))).catch(report);
  });
}

for (const el of colors) {
  el.addEventListener("input", () => {
    api.updateSettings(colorPatch(el.dataset.color as "primary" | "secondary", el.value)).catch(report);
  });
}

$("#copy").addEventListener("click", async () => {
  const btn = $<HTMLButtonElement>("#copy");
  try {
    await navigator.clipboard.writeText($("#url").textContent ?? "");
    btn.textContent = "Copiée";
    setTimeout(() => (btn.textContent = "Copier l'URL"), 1500);
  } catch {
    notify("Copie impossible : sélectionnez l'URL et copiez-la à la main.");
  }
});

toggleBtn.addEventListener("click", () => {
  const active = live.status && live.status.capture !== "stopped";
  if (!active && !sourceSel.value) {
    notify("Choisissez d'abord une source audio.");
    return;
  }
  if (active) api.stopCapture().catch(report);
  else select(sourceSel.value);
});

$("#quit").addEventListener("click", () => {
  api.quit().catch(report);
});

document.addEventListener("visibilitychange", () => {
  if (document.hidden) stopLive();
  else startLive();
});

init().catch(report);
