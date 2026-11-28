// node tools/release/prepare.ts --tag <tag> --installer <chemin> --out <dossier>
// Vérifie que le tag correspond à la version du workspace, puis écrit les notes de release
// (section du CHANGELOG) et la somme SHA-256 de l'installeur. Utilisé par `release.yml`.

import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { parseArgs } from "node:util";
import { changelogSection, parseTag, sha256Line, workspaceVersion } from "./release.ts";

const root = join(import.meta.dirname, "..", "..");

function main(): void {
  const { values } = parseArgs({
    options: {
      tag: { type: "string" },
      installer: { type: "string" },
      out: { type: "string" },
    },
  });
  if (!values.tag || !values.installer || !values.out) {
    throw new Error("Usage : prepare.ts --tag <tag> --installer <chemin> --out <dossier>");
  }
  const tag = parseTag(values.tag);
  const cargo = workspaceVersion(readFileSync(join(root, "Cargo.toml"), "utf8"));
  if (tag.base !== cargo) {
    throw new Error(`Le tag ${values.tag} ne correspond pas à la version du Cargo.toml (${cargo})`);
  }
  const notes = changelogSection(readFileSync(join(root, "CHANGELOG.md"), "utf8"), tag.base);

  const name = basename(values.installer);
  mkdirSync(values.out, { recursive: true });
  writeFileSync(join(values.out, "notes.md"), notes + "\n");
  writeFileSync(join(values.out, `${name}.sha256`), sha256Line(name, readFileSync(values.installer)));

  const line = `prerelease=${tag.prerelease}\n`;
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, line);
  else process.stdout.write(line);
}

try {
  main();
} catch (e) {
  console.error(`Erreur : ${(e as Error).message}`);
  process.exit(1);
}
