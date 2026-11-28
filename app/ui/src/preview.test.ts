import { test } from "node:test";
import assert from "node:assert/strict";
import { PREVIEW_FPS, canvasSize, nextFrame } from "./preview.ts";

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
  let next = 0;
  let n = 0;
  for (let i = 0; i < hz; i++) {
    const r = nextFrame(next, (i * 1000) / hz, PREVIEW_FPS);
    next = r.next;
    if (r.due) n++;
  }
  return n;
}

test("l'aperçu vise 25 images par seconde (choix de l'auteur)", () => {
  assert.equal(PREVIEW_FPS, 25);
});

test("25 images par seconde en moyenne sur un écran à 60 Hz", () => {
  const n = framesPerSecond(60);
  assert.ok(Math.abs(n - 25) <= 1, `${n}`);
});

test("25 images par seconde sur un écran à 144 Hz", () => {
  const n = framesPerSecond(144);
  assert.ok(Math.abs(n - 25) <= 1, `${n}`);
});

test("un écran plus lent dessine chaque image", () => {
  assert.equal(framesPerSecond(24), 24);
});

test("après une pause, pas de rafale pour rattraper le retard", () => {
  // Dernière échéance à 1 s, reprise à 10 s : une image, puis la cadence normale.
  const first = nextFrame(1000, 10_000, PREVIEW_FPS);
  assert.ok(first.due);
  assert.equal(nextFrame(first.next, 10_017, PREVIEW_FPS).due, false);
});
