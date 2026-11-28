// Point d'entrée de l'overlay chargé par OBS (Source Navigateur).
// L'aperçu de l'app ne charge plus cette page : il dessine la même scène dans l'UI.
// `?preview=1` reste servi (conception générale § 7.1) et ne compte pas comme client OBS.

import { connect, roleFromSearch } from "./connection.ts";
import { H, W } from "./render.ts";
import { Scene } from "./scene.ts";

const canvas = document.querySelector<HTMLCanvasElement>("#stage")!;
canvas.width = W;
canvas.height = H;
const ctx = canvas.getContext("2d")!;
const scene = new Scene();

connect(
  `ws://${location.host}/ws`,
  {
    onMessage: (msg) => scene.onMessage(msg, performance.now()),
    onOpen: () => scene.setConnected(true),
    onClose: () => scene.setConnected(false),
  },
  roleFromSearch(location.search),
);

let last = performance.now();
const loop = (now: number) => {
  scene.step(Math.min(now - last, 100));
  last = now;
  scene.draw(ctx, now);
  requestAnimationFrame(loop);
};
requestAnimationFrame(loop);
