import { test } from "node:test";
import assert from "node:assert/strict";
import { LiveGate } from "./pause.ts";

/** Porte avec compteurs de démarrages et d'arrêts. */
function gate(): { g: LiveGate; starts: () => number; stops: () => number } {
  let starts = 0;
  let stops = 0;
  const g = new LiveGate(
    () => starts++,
    () => stops++,
  );
  return { g, starts: () => starts, stops: () => stops };
}

test("rien ne démarre avant la fin du démarrage de l'UI", () => {
  const t = gate();
  t.g.setHidden(false);
  t.g.setMinimized(false);
  assert.equal(t.starts(), 0);
  t.g.markReady();
  assert.equal(t.starts(), 1);
});

test("fenêtre réduite avant la fin du démarrage : l'animation attend la réouverture", () => {
  const t = gate();
  t.g.setMinimized(true);
  t.g.markReady();
  assert.equal(t.starts(), 0);
  t.g.setMinimized(false);
  assert.equal(t.starts(), 1);
});

test("réduite puis rouverte : une pause, une reprise", () => {
  const t = gate();
  t.g.markReady();
  t.g.setMinimized(true);
  assert.equal(t.stops(), 1);
  t.g.setMinimized(false);
  assert.equal(t.starts(), 2);
});

test("cachée et réduite : la reprise attend que les deux soient levées", () => {
  const t = gate();
  t.g.markReady();
  t.g.setHidden(true);
  t.g.setMinimized(true);
  assert.equal(t.stops(), 1);
  t.g.setHidden(false);
  assert.equal(t.starts(), 1, "encore réduite");
  t.g.setMinimized(false);
  assert.equal(t.starts(), 2);
});

test("les signaux répétés sont sans effet", () => {
  const t = gate();
  t.g.markReady();
  t.g.markReady();
  t.g.setMinimized(false);
  t.g.setHidden(false);
  assert.equal(t.starts(), 1);
  t.g.setMinimized(true);
  t.g.setMinimized(true);
  assert.equal(t.stops(), 1);
});
