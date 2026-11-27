// Géométrie des dispositions du thème « Pulse » : logique pure, sans DOM.
// Une future disposition (personnalisation après la V1) = une fonction de plus ici.

import type { Layout } from "./protocol.ts";

export const N_HALF = 64;
/** 64 bandes en miroir. */
export const BAR_COUNT = N_HALF * 2;

export interface Geometry {
  cx: number;
  cy: number;
  /** Rayon de base du cercle central (avant la pulsation des basses). */
  radius: number;
  /**
   * Par barre `j` (0–127) : x, y du pied, angle de la barre (direction d'élongation), longueur
   * maximale. Barres 0–63 : bandes 0–63 à droite ; 64–127 : leur miroir à gauche.
   */
  bars: Float32Array;
  titleY: number;
  countdownY: number;
  /** Largeur maximale du texte : un titre long est resserré au lieu de sortir de l'écran. */
  textMaxWidth: number;
}

function circle(w: number, h: number): Geometry {
  const cx = w / 2;
  const cy = h * 0.45;
  const radius = h * 0.16;
  // 0,14 × h × 1,25 : amplitude relevée de 25 % (retour de l'auteur, barres trop « fixes »).
  const maxLen = h * 0.175;
  const bars = new Float32Array(4 * BAR_COUNT);
  for (let i = 0; i < N_HALF; i++) {
    // Basses en haut (−π/2), aigus en bas (π/2), côté droit ; miroir vertical à gauche.
    const a = -Math.PI / 2 + ((i + 0.5) * Math.PI) / N_HALF;
    const mirror = Math.PI - a;
    for (const [j, angle] of [[i, a], [N_HALF + i, mirror]] as const) {
      bars[4 * j] = cx + radius * Math.cos(angle);
      bars[4 * j + 1] = cy + radius * Math.sin(angle);
      bars[4 * j + 2] = angle;
      bars[4 * j + 3] = maxLen;
    }
  }
  return { cx, cy, radius, bars, titleY: h * 0.86, countdownY: h * 0.935, textMaxWidth: w * 0.9 };
}

function bottom(w: number, h: number): Geometry {
  const barW = w / BAR_COUNT;
  const bars = new Float32Array(4 * BAR_COUNT);
  for (let i = 0; i < N_HALF; i++) {
    // Basses au centre, comme l'overlay de J2.
    for (const [j, x] of [[i, w / 2 + (i + 0.5) * barW], [N_HALF + i, w / 2 - (i + 0.5) * barW]] as const) {
      bars[4 * j] = x;
      bars[4 * j + 1] = h;
      bars[4 * j + 2] = -Math.PI / 2;
      bars[4 * j + 3] = h * 0.45;
    }
  }
  return { cx: w / 2, cy: h * 0.42, radius: h * 0.12, bars, titleY: h * 0.14, countdownY: h * 0.22, textMaxWidth: w * 0.9 };
}

export function geometry(layout: Layout, w: number, h: number): Geometry {
  return layout === "bottom" ? bottom(w, h) : circle(w, h);
}

/** Largeur d'une barre (pour le rendu), selon la disposition. */
export function barWidth(layout: Layout, g: Geometry, w: number): number {
  return layout === "bottom" ? w / BAR_COUNT - 2 : ((2 * Math.PI * g.radius) / BAR_COUNT) * 0.6;
}
