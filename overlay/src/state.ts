// État visuel de l'overlay : logique pure, sans DOM.

import type { CaptureState, CountdownView, IdleMode, Layout, ServerMsg, Settings } from "./protocol.ts";

export const N_BANDS = 64;
const RELEASE_TAU_MS = 60;
const FLASH_TAU_MS = 150;
const KICK_TAU_MS = 100;
const SHAKE_TAU_MS = 180;
const LEVEL_TAU_MS = 80;
/** Durée de l'onde de choc d'un drop. */
export const SHOCK_MS = 700;

export interface ViewState {
  bars: Float32Array;
  targets: Float32Array;
  flash: number;
  /** Coup bref sur chaque beat (1 puis déclin). */
  kick: number;
  /** Basses et énergie lissées (0–1). */
  bass: number;
  energy: number;
  bassTarget: number;
  energyTarget: number;
  /** Part écoulée de l'onde de choc (0 au drop, 1 = terminée). */
  shock: number;
  shake: number;
  /** `intensity` du dernier drop × curseur « Intensité des effets ». */
  dropPower: number;
  connected: boolean;
  capture: CaptureState;
  idle: boolean;
  /** Temps écoulé (ms), pour l'animation ambiante. */
  clock: number;
  colors: [string, string];
  intensity: number;
  layout: Layout;
  idleMode: IdleMode;
  title: string;
  endText: string;
  logoRev: number;
  countdown: { state: CountdownView["state"]; endsAt: number; totalMs: number };
}

export function initialState(): ViewState {
  return {
    bars: new Float32Array(N_BANDS),
    targets: new Float32Array(N_BANDS),
    flash: 0,
    kick: 0,
    bass: 0,
    energy: 0,
    bassTarget: 0,
    energyTarget: 0,
    shock: 1,
    shake: 0,
    dropPower: 0,
    connected: false,
    capture: "stopped",
    idle: true,
    clock: 0,
    colors: ["#00E5FF", "#FF2BD6"],
    intensity: 0.8,
    layout: "circle",
    idleMode: "ambient",
    title: "Starting Soon",
    endText: "On y va !",
    logoRev: 0,
    countdown: { state: "idle", endsAt: 0, totalMs: 0 },
  };
}

function applySettings(s: ViewState, settings: Settings): void {
  const v = settings.visual;
  s.colors = [v.primary_color, v.secondary_color];
  s.intensity = v.effect_intensity;
  s.layout = v.layout ?? "circle";
  s.idleMode = v.idle_mode ?? "ambient";
  s.title = v.title_text ?? "";
  s.endText = v.end_text ?? "";
  s.logoRev = v.logo_rev ?? 0;
}

/** La fin est calculée sur l'horloge locale à la réception : pas d'horloge partagée. */
function applyCountdown(s: ViewState, c: CountdownView, nowMs: number): void {
  s.countdown = { state: c.state, endsAt: nowMs + c.remaining_ms, totalMs: c.total_ms };
}

export function applyMessage(s: ViewState, msg: ServerMsg, nowMs: number): void {
  switch (msg.type) {
    case "frame":
      for (let i = 0; i < N_BANDS; i++) s.targets[i] = (msg.b[i] ?? 0) / 255;
      s.kick = Math.max(s.kick, msg.beat);
      s.bassTarget = msg.bass;
      s.energyTarget = msg.energy;
      break;
    case "drop":
      s.flash = 1;
      s.shock = 0;
      s.shake = 1;
      s.dropPower = msg.intensity * s.intensity;
      break;
    case "hello":
      applySettings(s, msg.settings);
      s.capture = msg.status.capture ?? (msg.status.capturing ? "running" : "stopped");
      applyCountdown(s, msg.countdown ?? { state: "idle", remaining_ms: 0, total_ms: 0 }, nowMs);
      break;
    case "settings":
      applySettings(s, msg.settings);
      break;
    case "status":
      s.capture = msg.capture ?? (msg.capturing ? "running" : "stopped");
      break;
    case "countdown":
      applyCountdown(s, msg, nowMs);
      break;
  }
}

/** Avance l'animation de `dtMs` : attaque immédiate des barres, déclins exponentiels. */
export function tick(s: ViewState, dtMs: number): void {
  s.idle = !s.connected || s.capture !== "running";
  s.clock += dtMs;
  const release = 1 - Math.exp(-dtMs / RELEASE_TAU_MS);
  for (let i = 0; i < N_BANDS; i++) {
    const target = s.connected ? s.targets[i] : 0;
    s.bars[i] = target > s.bars[i] ? target : s.bars[i] + (target - s.bars[i]) * release;
  }
  const level = 1 - Math.exp(-dtMs / LEVEL_TAU_MS);
  const bass = s.idle ? 0 : s.bassTarget;
  const energy = s.idle ? 0 : s.energyTarget;
  s.bass += (bass - s.bass) * level;
  s.energy += (energy - s.energy) * level;
  s.flash *= Math.exp(-dtMs / FLASH_TAU_MS);
  s.kick *= Math.exp(-dtMs / KICK_TAU_MS);
  s.shake *= Math.exp(-dtMs / SHAKE_TAU_MS);
  s.shock = Math.min(1, s.shock + dtMs / SHOCK_MS);
}

const pad = (n: number) => String(n).padStart(2, "0");

/**
 * Texte du compte à rebours : `null` si inactif, `mm:ss` (seconde supérieure) en cours, texte
 * de fin à zéro. Indépendant du mode repos : un overlay déconnecté continue son décompte.
 */
export function countdownText(s: ViewState, nowMs: number): string | null {
  const c = s.countdown;
  if (c.state === "idle") return null;
  const remaining = c.endsAt - nowMs;
  if (c.state === "finished" || remaining <= 0) return s.endText;
  const secs = Math.ceil(remaining / 1000);
  return `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}`;
}
