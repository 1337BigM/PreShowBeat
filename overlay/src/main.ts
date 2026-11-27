// Point d'entrée de l'overlay chargé par OBS (Source Navigateur).

import { connect } from "./connection.ts";
import { geometry, type Geometry } from "./layout.ts";
import { LogoImage } from "./logo.ts";
import { Particles } from "./particles.ts";
import { H, W, draw } from "./render.ts";
import { applyMessage, initialState, tick } from "./state.ts";

const preview = new URLSearchParams(location.search).get("preview") === "1";
if (preview) document.body.classList.add("preview");

// Aperçu de l'app : tampon à demi-résolution (quatre fois moins de pixels dans la WebView).
// OBS reste en 1920×1080. Le dessin se fait toujours en coordonnées 1920×1080.
const SCALE = preview ? 0.5 : 1;
const canvas = document.querySelector<HTMLCanvasElement>("#stage")!;
canvas.width = W * SCALE;
canvas.height = H * SCALE;
const ctx = canvas.getContext("2d")!;

const state = initialState();
const particles = new Particles();
const logo = new LogoImage();
let geo: Geometry = geometry(state.layout, W, H);
let geoLayout = state.layout;
let lastShock = 1;
let spawnDebt = 0;
let stop: (() => void) | null = null;
let raf = 0;

/** Émission continue selon l'énergie, salve sur drop. */
function feedParticles(dtMs: number): void {
  const r = geo.radius;
  if (state.shock < lastShock) {
    particles.burst(Math.round(20 + 40 * state.dropPower), geo.cx, geo.cy, r, Math.random);
  }
  lastShock = state.shock;
  const perSecond = state.idle ? 4 : 6 + 50 * state.energy;
  spawnDebt += (perSecond * dtMs) / 1000;
  const n = Math.floor(spawnDebt);
  if (n > 0) {
    spawnDebt -= n;
    particles.spawn(n, geo.cx, geo.cy, r, 140, Math.random);
  }
  particles.step(dtMs, state.idle ? 0.2 : state.energy);
}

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
    const dt = Math.min(now - last, 100);
    last = now;
    tick(state, dt);
    if (state.layout !== geoLayout) {
      geoLayout = state.layout;
      geo = geometry(geoLayout, W, H);
    }
    logo.update(state.logoRev);
    feedParticles(dt);
    ctx.setTransform(SCALE, 0, 0, SCALE, 0, 0);
    draw(ctx, state, geo, particles, logo, now);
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
