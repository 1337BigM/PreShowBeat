import { test } from "node:test";
import assert from "node:assert/strict";
import { captureLabel, colorPatch, obsLabel, sliderPatch, sourceOptions, stateLabel } from "./labels.ts";
import type { CaptureState, Status } from "../../../overlay/src/protocol.ts";

const status = (capture: CaptureState): Status => ({
  capturing: capture === "running", capture, source: "Metrolist", clients: 0,
});

test("étiquette de capture pour chaque état", () => {
  assert.deepEqual(captureLabel(status("running"), null), { text: "Capture active", tone: "ok" });
  assert.deepEqual(captureLabel(status("starting"), null), { text: "Démarrage…", tone: "idle" });
  assert.deepEqual(captureLabel(status("lost"), null), { text: "Source perdue, en attente de son retour", tone: "warn" });
  assert.deepEqual(captureLabel(status("stopped"), null), { text: "Capture arrêtée", tone: "idle" });
  assert.deepEqual(captureLabel(null, null), { text: "Connexion…", tone: "idle" });
  assert.deepEqual(captureLabel(status("running"), "Aucun port libre"), { text: "Aucun port libre", tone: "error" });
});

test("OBS : aucun client puis n clients", () => {
  assert.equal(obsLabel(0), "OBS non connecté");
  assert.equal(obsLabel(2), "OBS connecté (2)");
});

test("état du détecteur en français", () => {
  assert.equal(stateLabel("warmup"), "Préchauffage");
  assert.equal(stateLabel("breakdown"), "Breakdown");
  assert.equal(stateLabel("silence"), "Silence");
});

test("patch d'un curseur d'analyse et d'un curseur visuel", () => {
  assert.deepEqual(sliderPatch("drop_threshold", 0.6), { analysis: { drop_threshold: 0.6 } });
  assert.deepEqual(sliderPatch("effect_intensity", 0.3), { visual: { effect_intensity: 0.3 } });
  assert.deepEqual(colorPatch("secondary", "#112233"), { visual: { secondary_color: "#112233" } });
});

test("options de source : vide tant que rien n'est choisi, source absente signalée", () => {
  const list = [
    { id: "system", label: "Sortie par défaut", active: true },
    { id: "A.exe", label: "A", active: false },
  ];
  assert.deepEqual(sourceOptions(list, null), [
    { value: "", label: "Choisir une source…" },
    { value: "system", label: "● Sortie par défaut" },
    { value: "A.exe", label: "A" },
  ]);
  assert.deepEqual(sourceOptions(list, "A.exe").map((o) => o.value), ["system", "A.exe"]);
  assert.deepEqual(sourceOptions(list, "B.exe").at(-1), { value: "B.exe", label: "B.exe (absente)" });
});

// --- J4 : thème « Pulse » ---

import { mock } from "node:test";
import {
  countdownPatch,
  countdownStatus,
  debounce,
  formatDuration,
  idlePatch,
  layoutPatch,
  parseDuration,
  textPatch,
} from "./labels.ts";

test("durée lue et écrite en mm:ss", () => {
  assert.equal(parseDuration("02:00"), 120);
  assert.equal(parseDuration("2:5"), 125);
  assert.equal(parseDuration(" 1:30 "), 90);
  assert.equal(parseDuration("90"), 90);
  assert.equal(parseDuration("abc"), null);
  assert.equal(parseDuration("1:75"), null);
  assert.equal(parseDuration(""), null);
  assert.equal(formatDuration(120), "02:00");
  assert.equal(formatDuration(3600), "60:00");
  assert.equal(formatDuration(5), "00:05");
});

test("debounce n'appelle qu'une fois après la pause", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const calls: string[] = [];
    const f = debounce((v: string) => calls.push(v), 300);
    f("a");
    mock.timers.tick(100);
    f("ab");
    mock.timers.tick(100);
    f("abc");
    mock.timers.tick(299);
    assert.deepEqual(calls, []);
    mock.timers.tick(1);
    assert.deepEqual(calls, ["abc"]);
  } finally {
    mock.timers.reset();
  }
});

test("correctifs visuels du thème Pulse", () => {
  assert.deepEqual(textPatch("title_text", "Live"), { visual: { title_text: "Live" } });
  assert.deepEqual(textPatch("end_text", "Go"), { visual: { end_text: "Go" } });
  assert.deepEqual(layoutPatch("bottom"), { visual: { layout: "bottom" } });
  assert.deepEqual(idlePatch("transparent"), { visual: { idle_mode: "transparent" } });
  assert.deepEqual(countdownPatch(90), { visual: { countdown_secs: 90 } });
});

test("état du compte à rebours affiché dans l'UI", () => {
  const idle = { state: "idle" as const, endsAt: 0, totalMs: 0 };
  assert.equal(countdownStatus(idle, 0), "Prêt");
  const running = { state: "running" as const, endsAt: 95_000, totalMs: 120_000 };
  assert.equal(countdownStatus(running, 0), "En cours : 01:35");
  assert.equal(countdownStatus(running, 96_000), "Terminé");
  assert.equal(countdownStatus({ state: "finished", endsAt: 0, totalMs: 60_000 }, 0), "Terminé");
});

test("flush envoie tout de suite l'appel en attente, une seule fois", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const calls: number[] = [];
    const f = debounce((v: number) => {
      calls.push(v);
      return v * 2;
    }, 300);
    f(5);
    assert.equal(f.flush(), 10);
    assert.deepEqual(calls, [5]);
    mock.timers.tick(300);
    assert.deepEqual(calls, [5]);
    assert.equal(f.flush(), undefined);
  } finally {
    mock.timers.reset();
  }
});

test("un debounce par champ : le titre n'est pas écrasé par le texte de fin", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const sent: string[] = [];
    const title = debounce((v: string) => sent.push(`title:${v}`), 300);
    const end = debounce((v: string) => sent.push(`end:${v}`), 300);
    title("Live");
    mock.timers.tick(100);
    end("Go");
    mock.timers.tick(300);
    assert.deepEqual(sent.sort(), ["end:Go", "title:Live"]);
  } finally {
    mock.timers.reset();
  }
});
