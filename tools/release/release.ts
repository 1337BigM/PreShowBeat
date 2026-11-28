// Préparation d'une release : fonctions pures, testées par `npm run test:release`.

import { createHash } from "node:crypto";

export interface Tag {
  /** Version complète, sans le `v` (ex. `1.0.0-rc.1`). */
  version: string;
  /** Version sans pré-version (ex. `1.0.0`), comparée au `Cargo.toml`. */
  base: string;
  prerelease: boolean;
}

/** `v<maj>.<min>.<patch>[-<pré-version>]` ; lève une erreur sinon. */
export function parseTag(tag: string): Tag {
  const m = /^v((\d+)\.(\d+)\.(\d+))(?:-([0-9A-Za-z.-]+))?$/.exec(tag);
  if (!m) throw new Error(`Tag invalide : « ${tag} » (attendu : v1.2.3 ou v1.2.3-rc.1)`);
  return { version: tag.slice(1), base: m[1], prerelease: m[5] !== undefined };
}

function lines(text: string): string[] {
  return text.replace(/\r\n/g, "\n").split("\n");
}

/** Valeur `version` de la section `[workspace.package]` d'un `Cargo.toml`. */
export function workspaceVersion(cargoToml: string): string {
  let section = "";
  for (const line of lines(cargoToml)) {
    const header = /^\s*\[([^\]]+)\]\s*$/.exec(line);
    if (header) {
      section = header[1].trim();
      continue;
    }
    const v = /^\s*version\s*=\s*"([^"]+)"/.exec(line);
    if (section === "workspace.package" && v) return v[1];
  }
  throw new Error("Version introuvable dans [workspace.package] du Cargo.toml");
}

/** Corps de la section `## [<version>]` du CHANGELOG, sans son titre. */
export function changelogSection(md: string, version: string): string {
  const all = lines(md);
  const start = all.findIndex((l) => l.startsWith(`## [${version}]`));
  if (start < 0) throw new Error(`Section « ## [${version}] » absente du CHANGELOG`);
  const rest = all.slice(start + 1);
  const end = rest.findIndex((l) => l.startsWith("## "));
  const body = (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
  if (!body) throw new Error(`Section « ## [${version}] » vide dans le CHANGELOG`);
  return body;
}

/** Ligne au format `sha256sum` : `<somme>  <nom>`. */
export function sha256Line(fileName: string, data: Uint8Array): string {
  return `${createHash("sha256").update(data).digest("hex")}  ${fileName}\n`;
}
