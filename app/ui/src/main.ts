// UI de contrôle : DOM uniquement ; la logique pure est dans labels.ts et live.ts.

import { connect } from "../../../overlay/src/connection.ts";
import type { Settings } from "../../../overlay/src/protocol.ts";
import * as api from "./api.ts";
import { toLogoPng } from "./image.ts";
import {
  captureLabel,
  colorPatch,
  countdownPatch,
  countdownStatus,
  debounce,
  formatDuration,
  idlePatch,
  layoutPatch,
  obsLabel,
  parseDuration,
  sliderPatch,
  sourceOptions,
  stateLabel,
  textPatch,
  type SliderKey,
} from "./labels.ts";
import { applyMessage, initialLive, tick } from "./live.ts";
import { Preview } from "./preview.ts";

const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const sourceSel = $<HTMLSelectElement>("#source");
const sliders = [...document.querySelectorAll<HTMLInputElement>("[data-slider]")];
const colors = [...document.querySelectorAll<HTMLInputElement>("[data-color]")];
const noticeEl = $("#notice");
const toggleBtn = $<HTMLButtonElement>("#toggle");
const layoutSel = $<HTMLSelectElement>("#layout");
const idleSel = $<HTMLSelectElement>("#idle-mode");
const titleInput = $<HTMLInputElement>("#title-text");
const endInput = $<HTMLInputElement>("#end-text");
const durationInput = $<HTMLInputElement>("#countdown-secs");
const logoFile = $<HTMLInputElement>("#logo-file");

const live = initialLive();
let startupError: string | null = null;
let wsUrl: string | null = null;
let stopWs: (() => void) | null = null;
let raf = 0;
let preview: Preview | null = null;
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
  const v = s.visual;
  const fields: [HTMLInputElement | HTMLSelectElement, string][] = [
    [layoutSel, v.layout],
    [idleSel, v.idle_mode],
    [titleInput, v.title_text],
    [endInput, v.end_text],
    [durationInput, formatDuration(v.countdown_secs)],
  ];
  for (const [el, value] of fields) {
    if (el !== document.activeElement && value !== undefined) el.value = value;
  }
  $<HTMLButtonElement>("#logo-clear").disabled = !v.logo_rev;
}

async function refreshSources(selected: string | null): Promise<void> {
  const options = sourceOptions(await api.listSources(), selected);
  sourceSel.replaceChildren(...options.map((o) => new Option(o.label, o.value)));
  sourceSel.value = selected ?? "";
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
  $("#countdown-status").textContent = countdownStatus(live.countdown, performance.now());
}

function startLive(): void {
  if (wsUrl && !stopWs) {
    stopWs = connect(
      wsUrl,
      {
        onMessage: (msg) => {
          const now = performance.now();
          applyMessage(live, msg, now);
          preview?.onMessage(msg, now);
          if (msg.type === "settings" || msg.type === "hello") showSettings(msg.settings);
        },
        onOpen: () => {
          live.connected = true;
          preview?.setConnected(true);
        },
        onClose: () => {
          live.connected = false;
          preview?.setConnected(false);
        },
      },
      "preview",
    );
  }
  let last = performance.now();
  preview?.resume(last);
  const loop = (now: number) => {
    tick(live, Math.min(now - last, 100));
    last = now;
    render();
    preview?.frame(now);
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
  preview?.setConnected(false);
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
  preview = new Preview($<HTMLCanvasElement>("#preview"), new URL(snap.overlay_url).origin);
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

sourceSel.addEventListener("change", () => {
  if (sourceSel.value) select(sourceSel.value);
});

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

const send = (patch: Parameters<typeof api.updateSettings>[0]) => api.updateSettings(patch).catch(report);
// Un envoi différé par champ : taper le titre puis le texte de fin n'en perd aucun.
const sendTitle = debounce((value: string) => send(textPatch("title_text", value)), 300);
const sendEnd = debounce((value: string) => send(textPatch("end_text", value)), 300);

layoutSel.addEventListener("change", () => send(layoutPatch(layoutSel.value as "circle" | "bottom")));
idleSel.addEventListener("change", () => send(idlePatch(idleSel.value as "ambient" | "transparent")));
titleInput.addEventListener("input", () => sendTitle(titleInput.value));
endInput.addEventListener("input", () => sendEnd(endInput.value));
// Perte du focus : la saisie en attente part avant que la réponse `settings` ne réécrive le champ.
titleInput.addEventListener("blur", () => void sendTitle.flush());
endInput.addEventListener("blur", () => void sendEnd.flush());

const sendDuration = debounce(async () => {
  const secs = parseDuration(durationInput.value);
  if (secs === null) notify("Durée attendue au format mm:ss (ex. 02:00).");
  else await send(countdownPatch(secs));
}, 300);
durationInput.addEventListener("input", sendDuration);
durationInput.addEventListener("blur", () => {
  void sendDuration.flush();
  // Valeur bornée par l'app (10 s à 60 min) : la réponse `settings` réaffiche la valeur retenue.
  const secs = parseDuration(durationInput.value);
  if (secs !== null) durationInput.value = formatDuration(Math.min(3600, Math.max(10, secs)));
});

$("#countdown-start").addEventListener("click", async () => {
  // Durée tapée juste avant le clic : elle est enregistrée avant le lancement.
  await sendDuration.flush();
  api.startCountdown().catch(report);
});
$("#countdown-reset").addEventListener("click", () => {
  api.resetCountdown().catch(report);
});

$("#logo-pick").addEventListener("click", () => logoFile.click());
logoFile.addEventListener("change", async () => {
  const file = logoFile.files?.[0];
  logoFile.value = "";
  if (!file) return;
  try {
    await api.setLogo(await toLogoPng(file));
    notify("Image mise à jour.");
  } catch (e) {
    notify(`Image non utilisée : ${e instanceof Error ? e.message : String(e)}`);
  }
});
$("#logo-clear").addEventListener("click", () => {
  api.clearLogo().catch(report);
});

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
