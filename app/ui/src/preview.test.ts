import { test } from "node:test";
import assert from "node:assert/strict";
import { PREVIEW_FPS, canvasSize, frameDue } from "./preview.ts";

test("le tampon suit la taille affichée et l'échelle de l'écran", () => {
  const s = canvasSize(430, 242, 1.5);
  assert.equal(s.width, 645);
  assert.equal(s.height, 363);
  assert.ok(Math.abs(s.scale - 645 / 1920) < 1e-9);
});

test("une taille nulle ne donne jamais un tampon vide", () => {
  const s = canvasSize(0, 0, 1);
  assert.equal(s.width, 1);
  assert.equal(s.height, 1);
  assert.ok(s.scale > 0);
});

/** Nombre d'images dessinées en une seconde pour un écran à `hz` Hz. */
function framesPerSecond(hz: number): number {
  let last = -Infinity;
  let n = 0;
  for (let i = 0; i < hz; i++) {
    const now = (i * 1000) / hz;
    if (frameDue(last, now, PREVIEW_FPS)) {
      last = now;
      n++;
    }
  }
  return n;
}

test("30 images par seconde sur un écran à 60 Hz", () => {
  const n = framesPerSecond(60);
  assert.ok(Math.abs(n - 30) <= 1, `${n}`);
});

test("30 images par seconde sur un écran à 144 Hz", () => {
  const n = framesPerSecond(144);
  assert.ok(Math.abs(n - 30) <= 1, `${n}`);
});

test("un écran plus lent que 30 Hz dessine chaque image", () => {
  assert.equal(framesPerSecond(24), 24);
});
