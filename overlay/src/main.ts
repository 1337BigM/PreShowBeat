// Point d'entrée de l'overlay chargé par OBS (Source Navigateur).

import { connect } from "./connection.ts";
import { draw } from "./render.ts";
import { applyMessage, initialState, tick } from "./state.ts";

const W = 1920;
const H = 1080;

const preview = new URLSearchParams(location.search).get("preview") === "1";
if (preview) document.body.classList.add("preview");

const canvas = document.querySelector<HTMLCanvasElement>("#stage")!;
canvas.width = W;
canvas.height = H;
const ctx = canvas.getContext("2d")!;

const state = initialState();
let stop: (() => void) | null = null;
let raf = 0;

function start(): void {
  stop ??= connect(
    `ws://${location.host}/ws`,
    {
      onMessage: (msg) => applyMessage(state, msg, performance.now()),
      onOpen: () => (state.connected = true),
      onClose: () => (state.connected = false),
    },
    preview ? "preview" : "overlay",
  );
  let last = performance.now();
  const loop = (now: number) => {
    tick(state, Math.min(now - last, 100));
    last = now;
    draw(ctx, state, W, H);
    raf = requestAnimationFrame(loop);
  };
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(loop);
}

start();

// Aperçu dans l'app : en pause quand la fenêtre est cachée (spec § 9). OBS n'est pas
// concerné : il arrête lui-même une source invisible.
if (preview) {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      stop?.();
      stop = null;
      state.connected = false;
      cancelAnimationFrame(raf);
    } else {
      start();
    }
  });
}
