// Particules du thème « Pulse » : réserve fixe en tableaux typés, aucune allocation par
// image. Au-delà de la capacité, les plus anciennes sont recyclées.

export const MAX_PARTICLES = 150;
const LIFE_MIN_MS = 1500;
const LIFE_SPAN_MS = 1500;
const BURST_SPEED = 900;

export class Particles {
  readonly x = new Float32Array(MAX_PARTICLES);
  readonly y = new Float32Array(MAX_PARTICLES);
  readonly vx = new Float32Array(MAX_PARTICLES);
  readonly vy = new Float32Array(MAX_PARTICLES);
  /** Vie restante (ms) ; ≤ 0 = libre. */
  readonly life = new Float32Array(MAX_PARTICLES);
  /** Vie initiale (ms), pour le fondu. */
  readonly maxLife = new Float32Array(MAX_PARTICLES);
  private head = 0;

  count(): number {
    let n = 0;
    for (let i = 0; i < MAX_PARTICLES; i++) if (this.life[i] > 0) n++;
    return n;
  }

  /** `n` particules nées sur le cercle de rayon `r`, lancées vers l'extérieur (px/s). */
  spawn(n: number, cx: number, cy: number, r: number, speed: number, rand: () => number): void {
    for (let k = 0; k < n; k++) {
      const i = this.head;
      this.head = (this.head + 1) % MAX_PARTICLES;
      const a = rand() * Math.PI * 2;
      const v = speed * (0.5 + rand());
      this.x[i] = cx + r * Math.cos(a);
      this.y[i] = cy + r * Math.sin(a);
      this.vx[i] = v * Math.cos(a);
      this.vy[i] = v * Math.sin(a);
      this.life[i] = this.maxLife[i] = LIFE_MIN_MS + rand() * LIFE_SPAN_MS;
    }
  }

  /** Salve de drop : même départ, vitesse bien plus forte. */
  burst(n: number, cx: number, cy: number, r: number, rand: () => number): void {
    this.spawn(n, cx, cy, r, BURST_SPEED, rand);
  }

  /** La vitesse effective suit l'énergie (0,3× au calme, 2× au maximum). */
  step(dtMs: number, energy: number): void {
    const k = (dtMs / 1000) * (0.3 + 1.7 * energy);
    const drag = Math.exp(-dtMs / 1200);
    for (let i = 0; i < MAX_PARTICLES; i++) {
      if (this.life[i] <= 0) continue;
      this.x[i] += this.vx[i] * k;
      this.y[i] += this.vy[i] * k;
      this.vx[i] *= drag;
      this.vy[i] *= drag;
      this.life[i] -= dtMs;
    }
  }
}
