// État visuel de l'overlay : logique pure, sans DOM.

import type { ServerMsg } from "./protocol.ts";

export const N_BANDS = 64;
const RELEASE_TAU_MS = 60;
const FLASH_TAU_MS = 150;
const PULSE_TAU_MS = 100;

export interface ViewState {
  bars: Float32Array;
  targets: Float32Array;
  flash: number;
  pulse: number;
  connected: boolean;
  colors: [string, string];
  intensity: number;
}

export function initialState(): ViewState {
  return {
    bars: new Float32Array(N_BANDS),
    targets: new Float32Array(N_BANDS),
    flash: 0,
    pulse: 0,
    connected: false,
    colors: ["#00E5FF", "#FF2BD6"],
    intensity: 0.8,
  };
}

export function applyMessage(s: ViewState, msg: ServerMsg): void {
  switch (msg.type) {
    case "frame":
      for (let i = 0; i < N_BANDS; i++) s.targets[i] = (msg.b[i] ?? 0) / 255;
      s.pulse = Math.max(s.pulse, msg.beat);
      break;
    case "drop":
      s.flash = 1;
      break;
    case "hello":
    case "settings":
      s.colors = [msg.settings.visual.primary_color, msg.settings.visual.secondary_color];
      s.intensity = msg.settings.visual.effect_intensity;
      break;
    case "status":
      break;
  }
}

/** Avance l'animation de `dtMs` : attaque immédiate, relâche exponentielle. */
export function tick(s: ViewState, dtMs: number): void {
  const release = 1 - Math.exp(-dtMs / RELEASE_TAU_MS);
  for (let i = 0; i < N_BANDS; i++) {
    const target = s.connected ? s.targets[i] : 0;
    s.bars[i] = target > s.bars[i] ? target : s.bars[i] + (target - s.bars[i]) * release;
  }
  s.flash *= Math.exp(-dtMs / FLASH_TAU_MS);
  s.pulse *= Math.exp(-dtMs / PULSE_TAU_MS);
}
