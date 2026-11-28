// Aperçu en direct dessiné dans la page de l'UI (J5) : même scène que l'overlay d'OBS, à la
// taille réelle du cadre et à 30 images par seconde. Plus d'iframe : un processus de rendu
// de WebView2 en moins.

import type { ServerMsg } from "../../../overlay/src/protocol.ts";
import { W, resetCache } from "../../../overlay/src/render.ts";
import { Scene } from "../../../overlay/src/scene.ts";

/** Cadence de l'aperçu (choix de l'auteur : compromis entre fluidité et CPU sans GPU). */
export const PREVIEW_FPS = 25;

/** Taille du tampon de dessin : taille affichée × échelle de l'écran, jamais nulle. */
export function canvasSize(
  cssWidth: number,
  cssHeight: number,
  dpr: number,
): { width: number; height: number; scale: number } {
  const width = Math.max(1, Math.round(cssWidth * dpr));
  const height = Math.max(1, Math.round(cssHeight * dpr));
  return { width, height, scale: width / W };
}

/**
 * Cadence moyenne : une image est due quand l'échéance `nextMs` est atteinte (à une ms
 * près) ; l'échéance suivante avance d'un intervalle fixe. Sur un écran à 60 Hz, 25 i/s
 * alterne des écarts de 2 et 3 images d'écran. Après une pause, pas de rafale de rattrapage.
 */
export function nextFrame(nextMs: number, nowMs: number, fps: number): { due: boolean; next: number } {
  if (nowMs + 1 < nextMs) return { due: false, next: nextMs };
  const interval = 1000 / fps;
  const next = nextMs + interval;
  return { due: true, next: next > nowMs ? next : nowMs + interval };
}

export class Preview {
  private readonly canvas: HTMLCanvasElement;
  private readonly scene: Scene;
  private readonly ctx: CanvasRenderingContext2D;
  private scale = 1;
  private dpr = 0;
  private lastStep = 0;

  constructor(canvas: HTMLCanvasElement, serverBase: string) {
    this.canvas = canvas;
    this.scene = new Scene(serverBase);
    this.ctx = canvas.getContext("2d")!;
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement ?? canvas);
    this.resize();
  }

  onMessage(msg: ServerMsg, nowMs: number): void {
    this.scene.onMessage(msg, nowMs);
  }

  setConnected(on: boolean): void {
    this.scene.setConnected(on);
  }

  /** Dessine une image ; la cadence (`PREVIEW_FPS`) est tenue par la boucle de l'UI. */
  frame(nowMs: number): void {
    if (devicePixelRatio !== this.dpr) this.resize();
    this.scene.step(Math.min(nowMs - this.lastStep, 100));
    this.lastStep = nowMs;
    this.ctx.setTransform(this.scale, 0, 0, this.scale, 0, 0);
    this.scene.draw(this.ctx, nowMs);
  }

  /** Après une pause : pas de saut d'animation à la reprise. */
  resume(nowMs: number): void {
    this.lastStep = nowMs;
  }

  /** Relit la taille du cadre ; redimensionne le tampon s'il change. */
  resize(): void {
    const rect = (this.canvas.parentElement ?? this.canvas).getBoundingClientRect();
    this.dpr = devicePixelRatio;
    const s = canvasSize(rect.width, rect.height, this.dpr);
    this.scale = s.scale;
    if (this.canvas.width === s.width && this.canvas.height === s.height) return;
    this.canvas.width = s.width;
    this.canvas.height = s.height;
    // Les dégradés en cache dépendent du contexte : recalculés à la prochaine image.
    resetCache();
  }
}
