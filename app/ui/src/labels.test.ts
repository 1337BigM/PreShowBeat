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
