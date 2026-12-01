// Garde-fous de sécurité de `release.yml` : lecture du texte du workflow, job par job.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const yml = readFileSync(
  join(import.meta.dirname, "..", "..", ".github", "workflows", "release.yml"),
  "utf8",
).replace(/\r\n/g, "\n");

/** Texte de chaque job, indexé par son nom (jobs indentés de deux espaces sous `jobs:`). */
function jobs(): Map<string, string> {
  const out = new Map<string, string>();
  const body = yml.slice(yml.indexOf("\njobs:\n") + 7);
  let name = "";
  for (const line of body.split("\n")) {
    const header = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
    if (header) {
      name = header[1];
      out.set(name, "");
    } else if (name) {
      out.set(name, out.get(name) + line + "\n");
    }
  }
  return out;
}

test("le jeton en écriture n'est donné qu'à des jobs sans code du dépôt ni action tierce", () => {
  const writers = [...jobs()].filter(([, text]) => /contents:\s*write/.test(text));
  assert.ok(writers.length > 0, "aucun job n'a contents: write");
  for (const [name, text] of writers) {
    for (const m of text.matchAll(/uses:\s*(\S+)/g)) {
      assert.match(m[1], /^actions\/download-artifact@/, `${name} utilise ${m[1]}`);
    }
    assert.doesNotMatch(text, /\b(npm|cargo|node)\b/, `${name} exécute du code du dépôt`);
  }
});

test("le checkout du build ne garde pas le jeton", () => {
  for (const [name, text] of jobs()) {
    if (/actions\/checkout@/.test(text)) {
      assert.match(text, /persist-credentials:\s*false/, `${name} garde le jeton`);
    }
  }
});

test("une release existante pour le tag arrête tout avant les vérifications", () => {
  const all = jobs();
  const guard = [...all].find(([, text]) => /gh release view/.test(text));
  assert.ok(guard, "aucune étape gh release view");
  assert.match(all.get("checks") ?? "", new RegExp(`needs:\\s*${guard[0]}\\b`));
});
