// Rendu Canvas 2D minimal : barres en miroir, cercle pulsant, flash de drop.

import { N_BANDS, type ViewState } from "./state.ts";

export function draw(ctx: CanvasRenderingContext2D, s: ViewState, w: number, h: number): void {
  ctx.clearRect(0, 0, w, h);
  const [c1, c2] = s.colors;

  // 128 barres (64 en miroir), centrées en bas.
  const count = N_BANDS * 2;
  const barW = w / count;
  const gradient = ctx.createLinearGradient(0, h, 0, h * 0.4);
  gradient.addColorStop(0, c1);
  gradient.addColorStop(1, c2);
  ctx.fillStyle = gradient;
  for (let i = 0; i < N_BANDS; i++) {
    const bh = s.bars[i] * h * 0.45;
    const left = w / 2 - (i + 1) * barW;
    const right = w / 2 + i * barW;
    ctx.fillRect(left + 1, h - bh, barW - 2, bh);
    ctx.fillRect(right + 1, h - bh, barW - 2, bh);
  }

  // Cercle central modulé par le beat.
  const r = h * (0.12 + 0.04 * s.pulse);
  ctx.beginPath();
  ctx.arc(w / 2, h * 0.42, r, 0, Math.PI * 2);
  ctx.lineWidth = 6 + 10 * s.pulse;
  ctx.strokeStyle = c1;
  ctx.stroke();

  // Flash plein écran sur drop.
  const a = s.flash * s.intensity;
  if (a > 0.01) {
    ctx.fillStyle = `rgba(255,255,255,${a.toFixed(3)})`;
    ctx.fillRect(0, 0, w, h);
  }
}
