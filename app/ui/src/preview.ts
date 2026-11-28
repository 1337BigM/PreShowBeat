// Aperçu en direct dessiné dans la page de l'UI (J5) : même scène que l'overlay d'OBS, en
// pixels réels de l'écran (1:1, donc net) et à 25 images par seconde. Plus d'iframe : un
// processus de rendu de WebView2 en moins.

import type { ServerMsg } from "../../../overlay/src/protocol.ts";
import { W, resetCache } from "../../../overlay/src/render.ts";
import { Scene } from "../../../overlay/src/scene.ts";

/** Cadence de l'aperçu (choix de l'auteur : compromis entre fluidité et CPU sans GPU). */
export const PREVIEW_FPS = 25;

/** Taille d'une boîte, au format de `ResizeObserverEntry`. */
export interface BoxSize {
  inlineSize: number;
  blockSize: number;
}

/**
 * Taille du tampon de dessin, jamais nulle : les pixels réels de la zone de contenu du
 * canevas quand le navigateur les donne (`devicePixelContentBoxSize`), sinon sa zone de
 * contenu × l'échelle de l'écran. Tampon et affichage coïncident : pas de rééchantillonnage.
 */
export function canvasSize(
  device: readonly BoxSize[] | undefined,
  content: BoxSize,
  dpr: number,
): { width: number; height: number; scale: number } {
  const d = device?.[0];
  const width = Math.max(1, Math.round(d ? d.inlineSize : content.inlineSize * dpr));
  const height = Math.max(1, Math.round(d ? d.blockSize : content.blockSize * dpr));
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
  /** 0 tant que la taille du canevas n'est pas connue (premier appel de l'observateur). */
  private scale = 0;
  private lastStep = 0;

  constructor(canvas: HTMLCanvasElement, serverBase: string) {
    this.canvas = canvas;
    this.scene = new Scene(serverBase);
    this.ctx = canvas.getContext("2d")!;
    // Le canevas lui-même (sa zone de contenu), en pixels réels : suit aussi un changement
    // d'échelle de l'écran (125 %, 150 %, autre écran). Premier appel à l'observation.
    const observer = new ResizeObserver((entries) => {
      const e = entries[entries.length - 1];
      this.apply(canvasSize(e.devicePixelContentBoxSize, e.contentBoxSize[0], devicePixelRatio));
    });
    try {
      observer.observe(canvas, { box: "device-pixel-content-box" });
    } catch {
      observer.observe(canvas);
    }
  }

  onMessage(msg: ServerMsg, nowMs: number): void {
    this.scene.onMessage(msg, nowMs);
  }

  setConnected(on: boolean): void {
    this.scene.setConnected(on);
  }

  /** Dessine une image ; la cadence (`PREVIEW_FPS`) est tenue par la boucle de l'UI. */
  frame(nowMs: number): void {
    this.scene.step(Math.min(nowMs - this.lastStep, 100));
    this.lastStep = nowMs;
    if (this.scale === 0) return;
    this.ctx.setTransform(this.scale, 0, 0, this.scale, 0, 0);
    this.scene.draw(this.ctx, nowMs);
  }

  /** Après une pause : pas de saut d'animation à la reprise. */
  resume(nowMs: number): void {
    this.lastStep = nowMs;
  }

  /** Redimensionne le tampon s'il change. */
  private apply(s: { width: number; height: number; scale: number }): void {
    this.scale = s.scale;
    if (this.canvas.width === s.width && this.canvas.height === s.height) return;
    this.canvas.width = s.width;
    this.canvas.height = s.height;
    // Les dégradés en cache dépendent du contexte : recalculés à la prochaine image.
    resetCache();
  }
}
