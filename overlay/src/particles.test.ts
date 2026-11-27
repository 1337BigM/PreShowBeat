import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_PARTICLES, Particles } from "./particles.ts";

/** Générateur déterministe (LCG) pour des tests reproductibles. */
function seeded(seed: number): () => number {
  let x = seed >>> 0;
  return () => {
    x = (x * 1664525 + 1013904223) >>> 0;
    return x / 2 ** 32;
  };
}

test("la réserve ne dépasse jamais MAX_PARTICLES", () => {
  const p = new Particles();
  const rand = seeded(1);
  for (let k = 0; k < 10; k++) p.spawn(50, 960, 540, 100, 200, rand);
  assert.equal(MAX_PARTICLES, 150);
  assert.ok(p.count() <= MAX_PARTICLES, `count = ${p.count()}`);
  assert.equal(p.x.length, MAX_PARTICLES);
});

test("une particule meurt au bout de sa vie", () => {
  const p = new Particles();
  p.spawn(1, 960, 540, 100, 200, seeded(2));
  assert.equal(p.count(), 1);
  for (let k = 0; k < 400; k++) p.step(16, 0.5);
  assert.equal(p.count(), 0);
});

test("la vitesse suit l'énergie", () => {
  const travelled = (energy: number) => {
    const p = new Particles();
    p.spawn(1, 0, 0, 0, 200, seeded(3));
    p.step(100, energy);
    return Math.hypot(p.x[0], p.y[0]);
  };
  assert.ok(travelled(1) > travelled(0.1));
});

test("une salve part plus vite qu'une émission normale", () => {
  const travelled = (burst: boolean) => {
    const p = new Particles();
    if (burst) p.burst(1, 0, 0, 0, seeded(4));
    else p.spawn(1, 0, 0, 0, 200, seeded(4));
    p.step(100, 0.5);
    return Math.hypot(p.x[0], p.y[0]);
  };
  assert.ok(travelled(true) > travelled(false));
});
