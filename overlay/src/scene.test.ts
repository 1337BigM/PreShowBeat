import { test } from "node:test";
import assert from "node:assert/strict";
import { Scene } from "./scene.ts";
import type { ServerMsg, Settings } from "./protocol.ts";

const settings = (over: Partial<Settings["visual"]> = {}): ServerMsg => ({
  type: "settings",
  settings: {
    analysis: { sensitivity: 0.5, drop_threshold: 0.4, smoothing: 0.25 },
    visual: {
      primary_color: "#112233", secondary_color: "#445566", effect_intensity: 0.3, layout: "circle",
      title_text: "Starting Soon", end_text: "On y va !", countdown_secs: 120, idle_mode: "ambient", logo_rev: 0,
      ...over,
    },
  },
});

/** Remplace `fetch` le temps d'un test et note les adresses demandées. */
function spyFetch(): { urls: string[]; restore: () => void } {
  const original = globalThis.fetch;
  const urls: string[] = [];
  globalThis.fetch = ((url: string) => {
    urls.push(String(url));
    return Promise.resolve(new Response(null, { status: 404 }));
  }) as typeof fetch;
  return { urls, restore: () => (globalThis.fetch = original) };
}

test("un changement de disposition recalcule la géométrie", () => {
  const scene = new Scene();
  scene.onMessage(settings({ layout: "bottom" }), 0);
  scene.step(16);
  assert.equal(scene.geometry().bars[1], 1080);
});

test("un drop déclenche une salve de particules", () => {
  const scene = new Scene();
  scene.step(16);
  const before = scene.particles.count();
  scene.onMessage({ type: "drop", t: 0, intensity: 0.8 }, 0);
  scene.step(16);
  assert.ok(scene.particles.count() >= before + 20, `${before} → ${scene.particles.count()}`);
});

test("logoRev 0 ne charge rien", () => {
  const spy = spyFetch();
  try {
    const scene = new Scene();
    scene.onMessage(settings({ logo_rev: 0 }), 0);
    scene.step(16);
    assert.deepEqual(spy.urls, []);
  } finally {
    spy.restore();
  }
});

test("l'image est chargée depuis l'adresse donnée", () => {
  const spy = spyFetch();
  try {
    const scene = new Scene("http://127.0.0.1:47800");
    scene.onMessage(settings({ logo_rev: 2 }), 0);
    scene.step(16);
    assert.deepEqual(spy.urls, ["http://127.0.0.1:47800/user/logo?v=2"]);
  } finally {
    spy.restore();
  }
});

test("sans adresse, l'image est chargée depuis la page elle-même", () => {
  const spy = spyFetch();
  try {
    const scene = new Scene();
    scene.onMessage(settings({ logo_rev: 3 }), 0);
    scene.step(16);
    assert.deepEqual(spy.urls, ["/user/logo?v=3"]);
  } finally {
    spy.restore();
  }
});
