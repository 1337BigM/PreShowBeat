// Rendu Canvas 2D du thème « Pulse », en couches : tremblement, halo, barres, cercle et
// image, particules, onde de choc, texte et compte à rebours, flash.
// Aucune allocation par image : dégradés et sprite du halo sont recalculés seulement quand
// les couleurs ou la disposition changent ; pas de shadowBlur ni de filter.

import { BAR_COUNT, N_HALF, barWidth, type Geometry } from "./layout.ts";
import type { LogoImage } from "./logo.ts";
import { MAX_PARTICLES, type Particles } from "./particles.ts";
import { countdownText, type ViewState } from "./state.ts";

export const W = 1920;
export const H = 1080;
const FONT = '"Segoe UI", system-ui, sans-serif';
const TITLE_FONT = `bold 72px ${FONT}`;
const COUNTDOWN_FONT = `bold 56px ${FONT}`;

interface Cache {
  /** "" = à recalculer. */
  key: string;
  c1: string;
  c2: string;
  layout: string;
  halo: HTMLCanvasElement | null;
  bars: CanvasGradient | string;
  disc: CanvasGradient | string;
}

const cache: Cache = { key: "", c1: "", c2: "", layout: "", halo: null, bars: "#fff", disc: "#fff" };
/** Barres du mode repos (réutilisées d'une image à l'autre). */
const ambient = new Float32Array(N_HALF);
/** Texte du décompte, recalculé quatre fois par seconde au plus. */
let countdownSlot = -1;
let countdownLabel: string | null = null;

function refreshCache(ctx: CanvasRenderingContext2D, s: ViewState, g: Geometry): void {
  // Comparaison champ à champ : aucune chaîne construite à chaque image.
  const [c1, c2] = s.colors;
  if (cache.key !== "" && cache.c1 === c1 && cache.c2 === c2 && cache.layout === s.layout) return;
  cache.key = "ok";
  cache.c1 = c1;
  cache.c2 = c2;
  cache.layout = s.layout;

  // Halo : sprite de dégradé radial, mis à l'échelle à chaque image.
  const halo = cache.halo ?? document.createElement("canvas");
  halo.width = halo.height = 256;
  const hc = halo.getContext("2d")!;
  const hg = hc.createRadialGradient(128, 128, 0, 128, 128, 128);
  hg.addColorStop(0, c1);
  hg.addColorStop(0.45, c2 + "66");
  hg.addColorStop(1, c2 + "00");
  hc.clearRect(0, 0, 256, 256);
  hc.fillStyle = hg;
  hc.fillRect(0, 0, 256, 256);
  cache.halo = halo;

  if (s.layout === "bottom") {
    const lg = ctx.createLinearGradient(0, H, 0, H * 0.55);
    lg.addColorStop(0, c1);
    lg.addColorStop(1, c2);
    cache.bars = lg;
  } else {
    const maxLen = g.bars[3];
    const rg = ctx.createRadialGradient(g.cx, g.cy, g.radius, g.cx, g.cy, g.radius + maxLen);
    rg.addColorStop(0, c1);
    rg.addColorStop(1, c2);
    cache.bars = rg;
  }
  const dg = ctx.createRadialGradient(g.cx, g.cy - g.radius * 0.4, 0, g.cx, g.cy, g.radius);
  dg.addColorStop(0, c1);
  dg.addColorStop(1, c2);
  cache.disc = dg;
}

/** Valeurs des barres : spectre reçu, ou houle lente en mode repos. */
function levels(s: ViewState): Float32Array {
  if (!s.idle) return s.bars;
  const t = s.clock / 1000;
  for (let i = 0; i < N_HALF; i++) {
    ambient[i] = 0.1 + 0.07 * (Math.sin(t * 0.9 + i * 0.22) + 1) * (1 - i / (N_HALF * 1.6));
  }
  return ambient;
}

export function draw(
  ctx: CanvasRenderingContext2D,
  s: ViewState,
  g: Geometry,
  particles: Particles,
  logo: LogoImage,
  nowMs: number,
): void {
  ctx.clearRect(0, 0, W, H);
  if (s.idle && s.idleMode === "transparent") return;
  refreshCache(ctx, s, g);
  const [c1, c2] = s.colors;
  const idleBreath = s.idle ? 0.04 * Math.sin(s.clock / 1400) : 0;
  const scale = 1 + 0.12 * s.bass + 0.05 * s.kick + idleBreath;
  const r = g.radius * scale;

  // Tremblement : tout le dessin se décale ensemble.
  ctx.save();
  const amp = s.shake * s.dropPower * 14;
  if (amp > 0.3) ctx.translate((Math.random() - 0.5) * 2 * amp, (Math.random() - 0.5) * 2 * amp);

  // Halo modulé par l'énergie.
  if (cache.halo) {
    const size = r * (2.6 + 1.4 * s.energy);
    ctx.globalAlpha = 0.25 + 0.5 * s.energy;
    ctx.drawImage(cache.halo, g.cx - size, g.cy - size, size * 2, size * 2);
    ctx.globalAlpha = 1;
  }

  // Barres : un seul tracé pour les 128.
  const v = levels(s);
  ctx.strokeStyle = cache.bars;
  ctx.lineWidth = barWidth(s.layout, g, W);
  ctx.lineCap = s.layout === "bottom" ? "butt" : "round";
  ctx.beginPath();
  for (let j = 0; j < BAR_COUNT; j++) {
    const len = Math.max(3, v[j % N_HALF] * g.bars[4 * j + 3]);
    const a = g.bars[4 * j + 2];
    const dx = Math.cos(a);
    const dy = Math.sin(a);
    let x = g.bars[4 * j];
    let y = g.bars[4 * j + 1];
    if (s.layout !== "bottom") {
      // Le pied suit le cercle qui grossit avec les basses.
      x = g.cx + (x - g.cx) * scale;
      y = g.cy + (y - g.cy) * scale;
    }
    ctx.moveTo(x, y);
    ctx.lineTo(x + dx * len, y + dy * len);
  }
  ctx.stroke();

  // Cercle central et image.
  const bmp = logo.bitmap();
  ctx.save();
  ctx.beginPath();
  ctx.arc(g.cx, g.cy, r, 0, Math.PI * 2);
  if (bmp) {
    ctx.clip();
    ctx.drawImage(bmp, g.cx - r, g.cy - r, r * 2, r * 2);
  } else {
    ctx.fillStyle = cache.disc;
    ctx.fill();
  }
  ctx.restore();
  ctx.beginPath();
  ctx.arc(g.cx, g.cy, r, 0, Math.PI * 2);
  ctx.lineWidth = 5 + 8 * s.kick;
  ctx.strokeStyle = c1;
  ctx.stroke();

  // Particules.
  ctx.fillStyle = c2;
  for (let i = 0; i < MAX_PARTICLES; i++) {
    const life = particles.life[i];
    if (life <= 0) continue;
    ctx.globalAlpha = Math.min(1, life / particles.maxLife[i]) * 0.85;
    ctx.fillRect(particles.x[i] - 2, particles.y[i] - 2, 4, 4);
  }
  ctx.globalAlpha = 1;

  // Onde de choc du drop.
  if (s.shock < 1 && s.dropPower > 0.01) {
    const k = s.shock;
    ctx.beginPath();
    ctx.arc(g.cx, g.cy, r + k * H * 0.6, 0, Math.PI * 2);
    ctx.globalAlpha = (1 - k) * Math.min(1, s.dropPower * 1.4);
    ctx.lineWidth = 2 + 14 * (1 - k);
    ctx.strokeStyle = c1;
    ctx.stroke();
    ctx.globalAlpha = 1;
  }

  // Texte et compte à rebours (affichés aussi en mode repos animé).
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = c1;
  if (s.title) {
    ctx.font = TITLE_FONT;
    ctx.fillText(s.title, g.cx, g.titleY, g.textMaxWidth);
  }
  const slot = Math.floor(nowMs / 250);
  if (slot !== countdownSlot) {
    countdownSlot = slot;
    countdownLabel = countdownText(s, nowMs);
  }
  if (countdownLabel) {
    ctx.font = COUNTDOWN_FONT;
    ctx.fillStyle = "#ffffff";
    ctx.fillText(countdownLabel, g.cx, g.countdownY, g.textMaxWidth);
  }
  ctx.restore();

  // Flash plein écran.
  const a = s.flash * s.dropPower;
  if (a > 0.01) {
    ctx.globalAlpha = Math.min(1, a);
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, W, H);
    ctx.globalAlpha = 1;
  }
}

/** Invalide le cache des dégradés (changement de taille du contexte). */
export function resetCache(): void {
  cache.key = "";
}
