import { test } from "node:test";
import assert from "node:assert/strict";
import { applyMessage, countdownText, initialState, tick } from "./state.ts";
import type { ServerMsg, Settings } from "./protocol.ts";

const frame = (level: number): ServerMsg => ({
  type: "frame", t: 0, b: new Array(64).fill(level), bass: 0.5, mid: 0.2, high: 0.1, energy: 0.5, beat: 1, state: "normal",
});

const settings: Settings = {
  analysis: { sensitivity: 0.5, drop_threshold: 0.4, smoothing: 0.25 },
  visual: {
    primary_color: "#112233", secondary_color: "#445566", effect_intensity: 0.3, layout: "circle",
    title_text: "Starting Soon", end_text: "On y va !", countdown_secs: 120, idle_mode: "ambient", logo_rev: 0,
  },
};

test("une trame fixe les cibles des barres", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255), 0);
  tick(s, 16);
  assert.ok(s.bars[0] > 0.9, `bars[0] = ${s.bars[0]}`);
});

test("les barres relâchent en ~120 ms", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255), 0);
  tick(s, 16);
  applyMessage(s, frame(0), 0);
  tick(s, 120);
  assert.ok(s.bars[0] < 0.5 && s.bars[0] > 0.05, `bars[0] = ${s.bars[0]}`);
});

test("un drop déclenche le flash qui décroît", () => {
  const s = initialState();
  applyMessage(s, { type: "drop", t: 0, intensity: 0.9 }, 0);
  assert.equal(s.flash, 1);
  tick(s, 400);
  assert.ok(s.flash < 0.1, `flash = ${s.flash}`);
});

test("le beat alimente la pulsation", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(100), 0);
  assert.equal(s.kick, 1);
});

test("settings et hello mettent à jour couleurs et intensité", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings }, 0);
  assert.deepEqual(s.colors, ["#112233", "#445566"]);
  assert.equal(s.intensity, 0.3);
  applyMessage(s, { type: "hello", v: 1, settings: { ...settings, visual: { ...settings.visual, effect_intensity: 0.6 } }, status: { capturing: true, capture: "running", source: null, clients: 1 } }, 0);
  assert.equal(s.intensity, 0.6);
});

test("déconnecté : les barres retombent", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, frame(255), 0);
  tick(s, 16);
  s.connected = false;
  tick(s, 500);
  assert.ok(Math.max(...s.bars) < 0.05, `max = ${Math.max(...s.bars)}`);
});

// --- J4 : thème « Pulse » ---

const status = (capture: "stopped" | "running"): ServerMsg => ({
  type: "status", capturing: capture === "running", capture, source: null, clients: 1,
});

test("le compte à rebours reçu en cours de route vise la bonne fin", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings }, 0);
  applyMessage(s, { type: "countdown", state: "running", remaining_ms: 95000, total_ms: 120000 }, 1000);
  assert.equal(countdownText(s, 1000), "01:35");
  assert.equal(countdownText(s, 96000), "On y va !");
});

test("compte à rebours arrondi à la seconde supérieure", () => {
  const s = initialState();
  applyMessage(s, { type: "countdown", state: "running", remaining_ms: 59001, total_ms: 60000 }, 0);
  assert.equal(countdownText(s, 0), "01:00");
});

test("décompte inactif ou fini", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings }, 0);
  assert.equal(countdownText(s, 0), null);
  applyMessage(s, { type: "countdown", state: "finished", remaining_ms: 0, total_ms: 60000 }, 0);
  assert.equal(countdownText(s, 0), "On y va !");
  applyMessage(s, { type: "countdown", state: "idle", remaining_ms: 0, total_ms: 0 }, 0);
  assert.equal(countdownText(s, 0), null);
});

test("hello porte l'état du décompte", () => {
  const s = initialState();
  applyMessage(s, {
    type: "hello", v: 1, settings, status: { capturing: true, capture: "running", source: null, clients: 1 },
    countdown: { state: "running", remaining_ms: 10000, total_ms: 60000 },
  }, 500);
  assert.equal(countdownText(s, 500), "00:10");
});

test("un drop règle l'onde, le tremblement et le dosage", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings: { ...settings, visual: { ...settings.visual, effect_intensity: 0.8 } } }, 0);
  applyMessage(s, { type: "drop", t: 0, intensity: 0.5 }, 0);
  assert.ok(Math.abs(s.dropPower - 0.4) < 1e-9, `dropPower = ${s.dropPower}`);
  assert.equal(s.shock, 0);
  assert.equal(s.shake, 1);
  tick(s, 2000);
  assert.equal(s.shock, 1);
  assert.ok(s.shake < 0.05);
});

test("capture arrêtée ou connexion perdue ⇒ mode repos", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, status("stopped"), 0);
  tick(s, 16);
  assert.equal(s.idle, true);
  applyMessage(s, status("running"), 0);
  tick(s, 16);
  assert.equal(s.idle, false);
  s.connected = false;
  tick(s, 16);
  assert.equal(s.idle, true);
});

test("le décompte continue en mode repos", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, { type: "countdown", state: "running", remaining_ms: 30000, total_ms: 60000 }, 0);
  s.connected = false;
  tick(s, 16);
  assert.equal(s.idle, true);
  assert.equal(countdownText(s, 5000), "00:25");
});

test("hello sans champ countdown (app J3) ⇒ décompte idle", () => {
  const s = initialState();
  applyMessage(s, { type: "hello", v: 1, settings, status: { capturing: false, capture: "stopped", source: null, clients: 0 } }, 0);
  assert.equal(countdownText(s, 0), null);
});

test("réglages J4 relayés dans l'état", () => {
  const s = initialState();
  applyMessage(s, { type: "settings", settings: { ...settings, visual: { ...settings.visual, layout: "bottom", idle_mode: "transparent", title_text: "Live", logo_rev: 3 } } }, 0);
  assert.equal(s.layout, "bottom");
  assert.equal(s.idleMode, "transparent");
  assert.equal(s.title, "Live");
  assert.equal(s.logoRev, 3);
});

test("basses et énergie lissées vers la trame", () => {
  const s = initialState();
  s.connected = true;
  applyMessage(s, status("running"), 0);
  applyMessage(s, frame(100), 0);
  tick(s, 500);
  assert.ok(s.bass > 0.4 && s.bass <= 0.5, `bass = ${s.bass}`);
  assert.ok(s.energy > 0.4 && s.energy <= 0.5, `energy = ${s.energy}`);
});
