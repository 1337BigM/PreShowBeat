// Aperçu en direct dessiné dans la page de l'UI (J5) : même scène que l'overlay d'OBS, à la
// taille réelle du cadre et à 30 images par seconde. Plus d'iframe : un processus de rendu
// de WebView2 en moins.

import type { ServerMsg } from "../../../overlay/src/protocol.ts";
import { W, resetCache } from "../../../overlay/src/render.ts";
import { Scene } from "../../../overlay/src/scene.ts";

export const PREVIEW_FPS = 30;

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

/** Vrai quand une image est due (tolérance d'une ms pour les écrans à 60 Hz). */
export function frameDue(lastMs: number, nowMs: number, fps: number): boolean {
  return nowMs - lastMs >= 1000 / fps - 1;
}

export class Preview {
  private readonly canvas: HTMLCanvasElement;
  private readonly scene: Scene;
  private readonly ctx: CanvasRenderingContext2D;
  private scale = 1;
  private dpr = 0;
  private lastDraw = -Infinity;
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

  /** À appeler à chaque `requestAnimationFrame` : ne dessine que 30 fois par seconde. */
  frame(nowMs: number): void {
    if (!frameDue(this.lastDraw, nowMs, PREVIEW_FPS)) return;
    if (devicePixelRatio !== this.dpr) this.resize();
    this.lastDraw = nowMs;
    this.scene.step(Math.min(nowMs - this.lastStep, 100));
    this.lastStep = nowMs;
    this.ctx.setTransform(this.scale, 0, 0, this.scale, 0, 0);
    this.scene.draw(this.ctx, nowMs);
  }

  /** Après une pause : pas de saut d'animation à la reprise. */
  resume(nowMs: number): void {
    this.lastStep = nowMs;
    this.lastDraw = -Infinity;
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
    this.lastDraw = -Infinity;
  }
}
