import { test } from "node:test";
import assert from "node:assert/strict";
import { applyMessage, initialState, tick } from "./state.ts";
import type { ServerMsg, Settings } from "./protocol.ts";

const frame = (level: number): ServerMsg => ({
  type: "frame", t: 0, b: new Array(64).fill(level), bass: 0.5, mid: 0.2, high: 0.1, energy: 0.5, beat: 1, state: "normal",
});

const settings: Settings = {
  analysis: { sensitivity: 0.5, drop_threshold: 0.4, smoothing: 0.25 },
  visual: { primary_color: "#112233", secondary_color: "#445566", effect_intensity: 0.3 },
};

test("une trame fixe les cibles des barres", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255));
  tick(s, 16);
  assert.ok(s.bars[0] > 0.9, `bars[0] = ${s.bars[0]}`);
});

test("les barres relâchent en ~120 ms", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255));
  tick(s, 16);
  applyMessage(s, frame(0));
  tick(s, 120);
  assert.ok(s.bars[0] < 0.5 && s.bars[0] > 0.05, `bars[0] = ${s.bars[0]}`);
});

test("un drop déclenche le flash qui décroît", () => {
  const s = initialState();
  applyMessage(s, { type: "drop", t: 0, intensity: 0.9 });
  assert.equal(s.flash, 1);
  tick(s, 400);
  assert.ok(s.flash < 0.1, `flash = ${s.flash}`);
});

test("le beat alimente la pulsation", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(100));
  assert.equal(s.pulse, 1);
});

test("settings et hello mettent à jour couleurs et intensité", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings });
  assert.deepEqual(s.colors, ["#112233", "#445566"]);
  assert.equal(s.intensity, 0.3);
  applyMessage(s, { type: "hello", v: 1, settings: { ...settings, visual: { ...settings.visual, effect_intensity: 0.6 } }, status: { capturing: true, source: null, clients: 1 } });
  assert.equal(s.intensity, 0.6);
});

test("déconnecté : les barres retombent", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255));
  tick(s, 16);
  s.connected = false;
  tick(s, 500);
  assert.ok(Math.max(...s.bars) < 0.05, `max = ${Math.max(...s.bars)}`);
});
