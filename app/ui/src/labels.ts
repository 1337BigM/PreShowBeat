// Textes de l'interface et correctifs de réglages : logique pure, sans DOM.

import type { DetectorState, IdleMode, Layout, Status } from "../../../overlay/src/protocol.ts";

export type Tone = "ok" | "warn" | "idle" | "error";

export function captureLabel(status: Status | null, startupError: string | null): { text: string; tone: Tone } {
  if (startupError) return { text: startupError, tone: "error" };
  if (!status) return { text: "Connexion…", tone: "idle" };
  switch (status.capture) {
    case "running":
      return { text: "Capture active", tone: "ok" };
    case "starting":
      return { text: "Démarrage…", tone: "idle" };
    case "lost":
      return { text: "Source perdue, en attente de son retour", tone: "warn" };
    case "stopped":
      return { text: "Capture arrêtée", tone: "idle" };
  }
}

export function obsLabel(clients: number): string {
  return clients === 0 ? "OBS non connecté" : `OBS connecté (${clients})`;
}

const STATES: Record<DetectorState, string> = {
  warmup: "Préchauffage",
  normal: "Normal",
  breakdown: "Breakdown",
  cooldown: "Cooldown",
  silence: "Silence",
};

export function stateLabel(s: DetectorState): string {
  return STATES[s];
}

/** Correctif partiel accepté par la commande `update_settings`. */
export interface SettingsPatch {
  analysis?: { sensitivity?: number; drop_threshold?: number; smoothing?: number };
  visual?: {
    primary_color?: string;
    secondary_color?: string;
    effect_intensity?: number;
    layout?: Layout;
    title_text?: string;
    end_text?: string;
    countdown_secs?: number;
    idle_mode?: IdleMode;
  };
}

export type SliderKey = "sensitivity" | "drop_threshold" | "smoothing" | "effect_intensity";

export function sliderPatch(key: SliderKey, value: number): SettingsPatch {
  return key === "effect_intensity" ? { visual: { effect_intensity: value } } : { analysis: { [key]: value } };
}

export function colorPatch(which: "primary" | "secondary", hex: string): SettingsPatch {
  return { visual: { [`${which}_color`]: hex } };
}

export interface SourceOption {
  value: string;
  label: string;
}

/**
 * Options de la liste des sources. Tant que rien n'est choisi, une option vide en tête :
 * choisir la première source déclenche alors bien un changement. Une source mémorisée mais
 * absente reste visible.
 */
export function sourceOptions(list: { id: string; label: string; active: boolean }[], selected: string | null): SourceOption[] {
  const options = list.map((s) => ({ value: s.id, label: `${s.active ? "● " : ""}${s.label}` }));
  if (!selected) return [{ value: "", label: "Choisir une source…" }, ...options];
  if (!list.some((s) => s.id === selected)) options.push({ value: selected, label: `${selected} (absente)` });
  return options;
}

// --- Thème « Pulse » ---

export function textPatch(key: "title_text" | "end_text", value: string): SettingsPatch {
  return { visual: { [key]: value } };
}

export function layoutPatch(layout: Layout): SettingsPatch {
  return { visual: { layout } };
}

export function idlePatch(idle_mode: IdleMode): SettingsPatch {
  return { visual: { idle_mode } };
}

export function countdownPatch(secs: number): SettingsPatch {
  return { visual: { countdown_secs: secs } };
}

const pad = (n: number) => String(n).padStart(2, "0");

/** `mm:ss` ou un nombre de secondes ; `null` si illisible. */
export function parseDuration(text: string): number | null {
  const t = text.trim();
  const m = /^(\d{1,3})(?::(\d{1,2}))?$/.exec(t);
  if (!m) return null;
  if (m[2] === undefined) return Number(m[1]);
  const secs = Number(m[2]);
  return secs < 60 ? Number(m[1]) * 60 + secs : null;
}

export function formatDuration(secs: number): string {
  return `${pad(Math.floor(secs / 60))}:${pad(secs % 60)}`;
}

export interface Debounced<A extends unknown[], R> {
  (...a: A): void;
  /** Exécute tout de suite l'appel en attente (avant un clic, à la perte du focus). */
  flush(): R | undefined;
}

/** Appelle `fn` une seule fois, `ms` après le dernier appel (frappe au clavier). */
export function debounce<A extends unknown[], R>(fn: (...a: A) => R, ms: number): Debounced<A, R> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: A | null = null;
  const run = (): R | undefined => {
    clearTimeout(timer);
    if (!pending) return undefined;
    const args = pending;
    pending = null;
    return fn(...args);
  };
  const call = (...a: A) => {
    pending = a;
    clearTimeout(timer);
    timer = setTimeout(run, ms);
  };
  return Object.assign(call, { flush: run });
}

/** Compte à rebours vu par l'UI (fin calculée sur l'horloge locale). */
export interface CountdownLocal {
  state: "idle" | "running" | "finished";
  endsAt: number;
  totalMs: number;
}

export function countdownStatus(c: CountdownLocal, nowMs: number): string {
  if (c.state === "idle") return "Prêt";
  const remaining = c.endsAt - nowMs;
  if (c.state === "finished" || remaining <= 0) return "Terminé";
  return `En cours : ${formatDuration(Math.ceil(remaining / 1000))}`;
}
