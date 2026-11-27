import { test } from "node:test";
import assert from "node:assert/strict";
import { applyMessage, initialLive, tick } from "./live.ts";
import type { ServerMsg } from "../../../overlay/src/protocol.ts";

const frame = (bass: number, energy: number, beat = 0): ServerMsg => ({
  type: "frame", t: 0, b: new Array(64).fill(0), bass, mid: 0, high: 0, energy, beat, state: "breakdown",
});

test("une trame allume basses et niveau, un drop s'éteint en 1 s", () => {
  const l = initialLive();
  l.connected = true;
  applyMessage(l, frame(0.9, 0.7, 1));
  assert.equal(l.bass, 0.9);
  assert.equal(l.level, 0.7);
  assert.equal(l.beat, 1);
  assert.equal(l.state, "breakdown");
  applyMessage(l, { type: "drop", t: 0, intensity: 0.8 });
  assert.equal(l.drop, 1);
  tick(l, 1000);
  assert.ok(l.drop < 0.05, `drop = ${l.drop}`);
  assert.ok(l.beat < 0.05, `beat = ${l.beat}`);
});

test("le statut vient de hello puis des messages status", () => {
  const l = initialLive();
  const st = { capturing: false, capture: "starting" as const, source: "A", clients: 0 };
  applyMessage(l, {
    type: "hello", v: 1, status: st,
    settings: { analysis: { sensitivity: 0.5, drop_threshold: 0.4, smoothing: 0.25 }, visual: { primary_color: "#000000", secondary_color: "#ffffff", effect_intensity: 0.8 } },
  });
  assert.equal(l.status?.capture, "starting");
  applyMessage(l, { type: "status", capturing: true, capture: "running", source: "A", clients: 1 });
  assert.deepEqual(l.status, { capturing: true, capture: "running", source: "A", clients: 1 });
});

test("déconnecté : le niveau retombe", () => {
  const l = initialLive();
  l.connected = true;
  applyMessage(l, frame(0.9, 0.9));
  l.connected = false;
  tick(l, 500);
  assert.ok(l.level < 0.05, `level = ${l.level}`);
  assert.ok(l.bass < 0.05, `bass = ${l.bass}`);
});

test("le décompte suit les messages countdown et hello", () => {
  const l = initialLive();
  applyMessage(l, { type: "countdown", state: "running", remaining_ms: 30_000, total_ms: 60_000 }, 1_000);
  assert.deepEqual(l.countdown, { state: "running", endsAt: 31_000, totalMs: 60_000 });
  applyMessage(l, {
    type: "hello", v: 1,
    settings: { analysis: { sensitivity: 0.5, drop_threshold: 0.4, smoothing: 0.25 }, visual: {} as never },
    status: { capturing: false, capture: "stopped", source: null, clients: 0 },
  }, 0);
  assert.equal(l.countdown.state, "idle");
});
