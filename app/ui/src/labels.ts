// Textes de l'interface et correctifs de réglages : logique pure, sans DOM.

import type { DetectorState, Status } from "../../../overlay/src/protocol.ts";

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
  visual?: { primary_color?: string; secondary_color?: string; effect_intensity?: number };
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
