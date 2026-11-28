import { test } from "node:test";
import assert from "node:assert/strict";
import { changelogSection, parseTag, sha256Line, workspaceVersion } from "./release.ts";

test("parseTag", () => {
  assert.deepEqual(parseTag("v1.0.0"), { version: "1.0.0", base: "1.0.0", prerelease: false });
  assert.deepEqual(parseTag("v1.0.0-rc.1"), { version: "1.0.0-rc.1", base: "1.0.0", prerelease: true });
  for (const bad of ["1.0.0", "v1.0", "v1.0.0.0", "vx.y.z", "v1.0.0-"]) assert.throws(() => parseTag(bad));
});

test("workspaceVersion lit [workspace.package]", () => {
  const toml =
    '[workspace]\nmembers = []\n\n[workspace.package]\nedition = "2024"\nversion = "1.0.0"\n\n[workspace.dependencies]\nversion = "9.9.9"\n';
  assert.equal(workspaceVersion(toml), "1.0.0");
  assert.equal(workspaceVersion(toml.replaceAll("\n", "\r\n")), "1.0.0");
  assert.throws(() => workspaceVersion('[package]\nversion = "1.0.0"\n'));
});

test("changelogSection", () => {
  const md = "# Journal\n\n## [Non publié]\n\n## [1.0.0] - 2026-11-28\n\n### Ajouté\n- A\n\n## [0.9.0]\n- B\n";
  assert.equal(changelogSection(md, "1.0.0"), "### Ajouté\n- A");
  assert.equal(changelogSection(md.replaceAll("\n", "\r\n"), "1.0.0"), "### Ajouté\n- A");
  assert.throws(() => changelogSection(md, "2.0.0"));
  assert.throws(() => changelogSection("## [1.0.0]\n\n## [0.9.0]\n", "1.0.0"));
});

test("sha256Line", () => {
  assert.equal(
    sha256Line("a.exe", new TextEncoder().encode("abc")),
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.exe\n",
  );
});
