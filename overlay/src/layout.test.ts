import { test } from "node:test";
import assert from "node:assert/strict";
import { BAR_COUNT, geometry } from "./layout.ts";

test("le cercle place 128 barres symétriques autour du centre", () => {
  const g = geometry("circle", 1920, 1080);
  assert.equal(BAR_COUNT, 128);
  assert.equal(g.bars.length, 4 * 128);
  assert.equal(g.cx, 960);
  for (let i = 0; i < 64; i++) {
    const right = g.bars[4 * i];
    const left = g.bars[4 * (64 + i)];
    assert.ok(Math.abs(right - g.cx - (g.cx - left)) < 1e-3, `barre ${i}`);
    assert.ok(Math.abs(g.bars[4 * i + 1] - g.bars[4 * (64 + i) + 1]) < 1e-3);
    // Point de départ sur le cercle de base.
    const dx = right - g.cx;
    const dy = g.bars[4 * i + 1] - g.cy;
    assert.ok(Math.abs(Math.hypot(dx, dy) - g.radius) < 1e-3);
  }
  // Basses en haut, aigus en bas.
  assert.ok(g.bars[1] < g.cy && g.bars[4 * 63 + 1] > g.cy);
});

test("la disposition bas garde les barres sur le bord inférieur", () => {
  const g = geometry("bottom", 1920, 1080);
  for (let j = 0; j < 128; j++) {
    assert.equal(g.bars[4 * j + 1], 1080);
    assert.ok(g.bars[4 * j] >= 0 && g.bars[4 * j] <= 1920);
  }
});

test("le texte reste dans le canevas", () => {
  for (const layout of ["circle", "bottom"] as const) {
    const g = geometry(layout, 1920, 1080);
    assert.ok(g.titleY > 0 && g.titleY < 1080 && g.countdownY > 0 && g.countdownY < 1080, layout);
  }
});

test("le texte a une largeur maximale qui tient dans le canevas", () => {
  for (const layout of ["circle", "bottom"] as const) {
    const g = geometry(layout, 1920, 1080);
    assert.ok(g.textMaxWidth > 0 && g.textMaxWidth <= 1920 * 0.9, `${layout} : ${g.textMaxWidth}`);
  }
});

test("les barres du cercle ont 25 % d'amplitude de plus qu'en J4 initial", () => {
  // Retour de l'auteur : barres du cercle trop « fixes » (longueur maximale 0,14 × h avant).
  const g = geometry("circle", 1920, 1080);
  for (let j = 0; j < 128; j++) assert.ok(Math.abs(g.bars[4 * j + 3] - 1080 * 0.14 * 1.25) < 1e-3);
});

test("à fond, les barres du cercle restent dans le canevas", () => {
  const g = geometry("circle", 1920, 1080);
  // Pulsation maximale du cercle : 1 + 0,12 (basses) + 0,05 (kick) + 0,04 (repos).
  const r = g.radius * 1.21;
  const reach = r + g.bars[3];
  assert.ok(g.cy - reach > 0 && g.cy + reach < 1080, `portée ${reach}`);
});

test("à fond, les barres du cercle ne touchent pas le titre", () => {
  const g = geometry("circle", 1920, 1080);
  const reach = g.cy + g.radius * 1.21 + g.bars[3];
  // Titre en 72 px centré verticalement : il commence 36 px au-dessus de titleY.
  assert.ok(reach < g.titleY - 36, `barres jusqu'à ${reach}, titre dès ${g.titleY - 36}`);
  // Le décompte (56 px) reste dans le canevas.
  assert.ok(g.countdownY + 28 < 1080);
});
