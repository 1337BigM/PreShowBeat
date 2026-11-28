// Pause de l'UI (J5) : l'animation et le WebSocket ne tournent que si l'UI a fini de
// démarrer et que la fenêtre n'est ni cachée ni réduite. La capture, le serveur et OBS ne
// sont jamais concernés.

export class LiveGate {
  private readonly start: () => void;
  private readonly stop: () => void;
  private hidden = false;
  private minimized = false;
  private ready = false;
  private running = false;

  constructor(start: () => void, stop: () => void) {
    this.start = start;
    this.stop = stop;
  }

  setHidden(hidden: boolean): void {
    this.hidden = hidden;
    this.update();
  }

  /** Signalé par l'app : WebView2 ne prévient pas la page d'une réduction. */
  setMinimized(minimized: boolean): void {
    this.minimized = minimized;
    this.update();
  }

  /** L'UI a fini de démarrer (état et réglages reçus). */
  markReady(): void {
    this.ready = true;
    this.update();
  }

  private update(): void {
    const wanted = this.ready && !this.hidden && !this.minimized;
    if (wanted === this.running) return;
    this.running = wanted;
    if (wanted) this.start();
    else this.stop();
  }
}
