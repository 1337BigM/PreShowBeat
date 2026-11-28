// Scène « Pulse » : état, particules, image centrale et dessin, sans DOM ni réseau propres.
// Partagée par l'overlay d'OBS (`main.ts`) et l'aperçu de l'UI de l'app : un seul code de
// rendu, donc un aperçu identique à OBS. La mise à l'échelle du contexte reste à l'appelant.

import { geometry, type Geometry } from "./layout.ts";
import { LogoImage } from "./logo.ts";
import { Particles } from "./particles.ts";
import type { Layout, ServerMsg } from "./protocol.ts";
import { H, W, draw } from "./render.ts";
import { applyMessage, initialState, tick, type ViewState } from "./state.ts";

export class Scene {
  readonly state: ViewState = initialState();
  readonly particles = new Particles();
  private readonly logo: LogoImage;
  private geo: Geometry;
  private geoLayout: Layout;
  private lastShock = 1;
  private spawnDebt = 0;

  /** `logoBase` : origine du serveur quand la page n'est pas servie par lui (UI de l'app). */
  constructor(logoBase = "") {
    this.logo = new LogoImage(logoBase);
    this.geoLayout = this.state.layout;
    this.geo = geometry(this.geoLayout, W, H);
  }

  onMessage(msg: ServerMsg, nowMs: number): void {
    applyMessage(this.state, msg, nowMs);
  }

  setConnected(on: boolean): void {
    this.state.connected = on;
  }

  geometry(): Geometry {
    return this.geo;
  }

  /** Avance l'animation de `dtMs` (temps réel écoulé, borné par l'appelant). */
  step(dtMs: number): void {
    const s = this.state;
    tick(s, dtMs);
    if (s.layout !== this.geoLayout) {
      this.geoLayout = s.layout;
      this.geo = geometry(this.geoLayout, W, H);
    }
    this.logo.update(s.logoRev);
    this.feedParticles(dtMs);
  }

  /** Dessine en coordonnées 1920×1080. */
  draw(ctx: CanvasRenderingContext2D, nowMs: number): void {
    draw(ctx, this.state, this.geo, this.particles, this.logo, nowMs);
  }

  /** Émission continue selon l'énergie, salve sur drop. */
  private feedParticles(dtMs: number): void {
    const s = this.state;
    const g = this.geo;
    if (s.shock < this.lastShock) {
      this.particles.burst(Math.round(20 + 40 * s.dropPower), g.cx, g.cy, g.radius, Math.random);
    }
    this.lastShock = s.shock;
    const perSecond = s.idle ? 4 : 6 + 50 * s.energy;
    this.spawnDebt += (perSecond * dtMs) / 1000;
    const n = Math.floor(this.spawnDebt);
    if (n > 0) {
      this.spawnDebt -= n;
      this.particles.spawn(n, g.cx, g.cy, g.radius, 140, Math.random);
    }
    this.particles.step(dtMs, s.idle ? 0.2 : s.energy);
  }
}
