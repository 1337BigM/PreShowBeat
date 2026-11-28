# Plan 6 — J6 Publication

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Objectif :** un tag `v*` produit, par la CI, une release GitHub en brouillon avec l'installeur NSIS de PreShowBeat 1.0.0 et sa somme SHA-256, sur le dépôt privé, prête à être rendue publique par l'auteur.

**Architecture :** la logique de release (contrôle de version, notes tirées du CHANGELOG, somme SHA-256) vit dans un petit outil Node testé (`tools/release/`). `release.yml` réutilise `ci.yml` (`workflow_call`), construit l'installeur avec `@tauri-apps/cli`, appelle l'outil, puis `gh release create --draft`. Le bundle NSIS est configuré dans `tauri.conf.json` ; la version vient du seul `Cargo.toml` du workspace.

**Stack :** Tauri 2.12 (bundler NSIS), `@tauri-apps/cli` 2.12.6, Node 24 (`node --test`, TypeScript exécuté directement), GitHub Actions `windows-latest`, `gh`.

**Conception :** `docs/specs/2026-11-28-j6-publication-design.md` (à lire avec ce plan).

## Contraintes globales

- Branche de travail `j6`, créée depuis `main` ; fusion en avance rapide dans `main` à la fin.
- Commits courts en français, **sans aucune ligne d'attribution** ni mention d'IA.
- **Ne jamais créer ni modifier `README.md` ni `LICENSE`** : leurs textes sont proposés dans la conversation.
- **Aucun `git push` (branche, tag ou suppression) sans accord explicite de l'auteur**, demandé à chaque fois.
- Aucun chemin du profil Windows ni nom d'utilisateur dans un fichier, un journal ou une sortie affichée ; une recherche du nom d'utilisateur n'affiche que `True`/`False` ou un compte.
- Seule nouvelle dépendance autorisée : `@tauri-apps/cli` `2.12.6` exacte, en `devDependencies` du `package.json` racine.
- Release **toujours en brouillon** ; jamais `gh release edit --draft=false`, jamais de changement de visibilité du dépôt.
- Version `1.0.0` dans le `Cargo.toml` du workspace pendant les `rc` ; le tag `v1.0.0-rc.N` est accepté parce que sa base (`1.0.0`) égale cette version.
- Après chaque tâche : `npm test -w overlay`, `npm test -w app/ui`, `npm run test:release` (à partir de la tâche 3), `npm run build -w overlay`, `npm run build -w app/ui`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` : tout vert.

## Points de vigilance de la revue

1. **Mise à jour par-dessus une version installée, app ouverte** (passage de `rc.1` à `rc.2` ou `1.0.0`) : l'installeur doit demander de fermer l'app ou la fermer, jamais laisser deux versions mêlées. Vérifié pendant l'essai (tâche 6, étape 4).
2. **Réglages existants** : l'app installée a le même identifiant que `cargo run` ; elle doit relire les réglages et l'image déjà présents. Vérifié pendant l'essai (tâche 6, étape 4).
3. **Relance du workflow sur un tag dont le brouillon existe déjà** : `gh release create` échoue ; le message doit être lisible et rien ne doit être écrasé. Procédure notée dans la note J6 : supprimer le brouillon, puis relancer le job (tâche 4, étape 2).
4. **Désinstallation app ouverte, puis case « supprimer les données »** : aucun processus résiduel ; réglages et journaux gardés ou supprimés selon la case. Vérifié pendant l'essai (tâche 6, étape 4).
5. **Tag poussé sur un commit sans section CHANGELOG ou avec une autre version** : échec avant toute création de release. Test unitaire (tâche 3) et ordre des étapes du workflow (tâche 4 : `prepare` avant `gh release create`).

---

### Tâche 1 : mineurs de la revue J5

**Fichiers :**
- Modifier : `app/src-tauri/tauri.conf.json` (CSP)
- Modifier : `crates/psb-control/src/controller.rs` (`Controller::new`, vers la ligne 91)
- Test : `crates/psb-control/tests/controller.rs` (section `// --- J5 : mineurs de robustesse ---`)
- Modifier : `overlay/src/connection.ts`, `overlay/src/main.ts`
- Test : `overlay/src/connection.test.ts`

**Interfaces :**
- Produit : `roleFromSearch(search: string): "overlay" | "preview"` exporté par `overlay/src/connection.ts`.

- [ ] **Étape 1 : créer la branche** — `git switch -c j6`.

- [ ] **Étape 2 : test Rust qui échoue** — dans `tests/controller.rs`, à côté de `old_file_without_logo_seq_continues_from_rev` :

```rust
#[test]
fn old_file_with_lost_logo_continues_from_rev() {
    // Fichier de J4 : `logo_seq` absent, révision 4, image disparue du disque.
    let persisted: Persisted = serde_json::from_str(
        r#"{"version":1,"settings":{"visual":{"logo_rev":4}},"last_source":null}"#,
    )
    .unwrap();
    let (_rig, mut c) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        MemoryLogoStore::default(),
    );
    assert_eq!(c.set_logo(&png(64)).unwrap().visual.logo_rev, 5);
}
```

- [ ] **Étape 3 : le lancer** — `cargo test -p psb-control --test controller old_file_with_lost_logo` → FAIL (`left: 1, right: 5`).

- [ ] **Étape 4 : corriger** — dans `Controller::new`, **avant** la remise à 0 de `logo_rev` quand l'image a disparu : `persisted.logo_seq = persisted.logo_seq.max(persisted.settings.visual.logo_rev);`. Le `max` de `set_logo` peut rester (inoffensif).

- [ ] **Étape 5 : relancer** — `cargo test -p psb-control` → PASS (dont `logo_rev_never_reuses_a_value` et `old_file_without_logo_seq_continues_from_rev`).

- [ ] **Étape 6 : commit** — `fix(control): révision de l'image normalisée au chargement`.

- [ ] **Étape 7 : test TS qui échoue** — dans `connection.test.ts` :

```ts
test("roleFromSearch : ?preview=1 s'annonce comme aperçu", () => {
  assert.equal(roleFromSearch("?preview=1"), "preview");
  assert.equal(roleFromSearch("?a=b&preview=1"), "preview");
  assert.equal(roleFromSearch(""), "overlay");
  assert.equal(roleFromSearch("?preview=0"), "overlay");
  assert.equal(roleFromSearch("?preview"), "overlay");
});
```

- [ ] **Étape 8 : le lancer** — `npm test -w overlay` → FAIL (`roleFromSearch` non exporté).

- [ ] **Étape 9 : implémenter** `roleFromSearch` (via `URLSearchParams`, valeur exacte `"1"`) dans `connection.ts` ; `main.ts` passe `roleFromSearch(location.search)` à `connect` au lieu de `"overlay"`. Mettre à jour le commentaire d'en-tête de `main.ts` : `?preview=1` reste servi (conception générale § 7.1) et ne compte pas comme client OBS. Pas de damier (choix de la conception J6).

- [ ] **Étape 10 : relancer** — `npm test -w overlay` puis `npm run build -w overlay` → PASS.

- [ ] **Étape 11 : CSP** — dans `tauri.conf.json`, `img-src 'self' data: blob:` devient `img-src 'self' data:`. Vérifier que l'UI n'utilise pas `blob:` pour les images : `git grep -n "createObjectURL\|blob:" app/ui/src` → aucune ligne servant à un `<img>`. Si une ligne en dépend, garder `blob:` et le noter dans la note J6.

- [ ] **Étape 12 : vérifier dans l'app** — `npm run build -w app/ui` puis `cargo run -p preshowbeat` : choisir une image, elle s'affiche dans l'aperçu ; la retirer, elle disparaît. Aucune erreur CSP dans le journal ni dans la console.

- [ ] **Étape 13 : commit** — deux commits : `fix(overlay): ?preview=1 s'annonce comme aperçu` et `fix(app): blob: retiré de la CSP`.

---

### Tâche 2 : version 1.0.0, bundle NSIS et build local de l'installeur

**Fichiers :**
- Modifier : `Cargo.toml` (`[workspace.package] version`), `overlay/package.json`, `app/ui/package.json`, `package.json` (racine), `package-lock.json`, `Cargo.lock`
- Modifier : `app/src-tauri/tauri.conf.json`

**Interfaces :**
- Produit : script racine `npm run release:build` → installeur dans `target/release/bundle/nsis/PreShowBeat_1.0.0_x64-setup.exe` (chemin à confirmer à l'étape 5 ; s'il diffère, le noter, la tâche 4 l'utilise).

- [ ] **Étape 1 : dépendance** — `npm install -D -E @tauri-apps/cli@2.12.6` à la racine (pas dans un workspace). Vérifier : `npx tauri --version` → `tauri-cli 2.12.6`.

- [ ] **Étape 2 : version** — `version = "1.0.0"` dans `[workspace.package]` du `Cargo.toml` ; `"version": "1.0.0"` dans `overlay/package.json` et `app/ui/package.json` ; `npm install` pour aligner le lock ; `cargo check -p preshowbeat` pour le `Cargo.lock`.

- [ ] **Étape 3 : `tauri.conf.json`** — retirer `"version"` (Tauri lit alors celle de la crate). Dans `bundle` :

```json
"active": true,
"targets": ["nsis"],
"publisher": "Le Big M",
"copyright": "© 2026 Le Big M",
"category": "Video",
"shortDescription": "Visuels audio-réactifs pour l'écran d'intro d'un stream",
"windows": {
  "webviewInstallMode": { "type": "embedBootstrapper" },
  "nsis": { "installMode": "currentUser", "languages": ["French"] }
}
```

Identifiant `io.github.preshowbeat` inchangé. `icon` inchangé.

- [ ] **Étape 4 : scripts racine** — dans `package.json` racine :
  - `"tauri": "tauri"` ;
  - `"release:build": "npm run build -w overlay && npm run build -w app/ui && tauri build"`.

  Pas de `beforeBuildCommand` (choix du plan : un seul endroit pour l'ordre des builds).

- [ ] **Étape 5 : build local** — `npm run release:build` (en arrière-plan, plusieurs minutes). Attendu : un seul `.exe` dans `target/release/bundle/nsis/`, nommé avec `1.0.0`. Noter sa taille.

- [ ] **Étape 6 : contrôle rapide** — lancer l'installeur local : interface en français, pas d'invite UAC, raccourci dans le menu Démarrer, l'app démarre et affiche ses réglages existants. Puis désinstaller (Paramètres → Applications). Fermer l'app avant.

- [ ] **Étape 7 : vérifications globales** (contraintes globales) → vertes. `cargo run -p preshowbeat` démarre toujours.

- [ ] **Étape 8 : commit** — `build: version 1.0.0 et installeur NSIS`.

---

### Tâche 3 : outil de préparation de release (`tools/release/`)

**Fichiers :**
- Créer : `tools/release/release.ts` (fonctions pures)
- Créer : `tools/release/release.test.ts`
- Créer : `tools/release/prepare.ts` (point d'entrée en ligne de commande)
- Modifier : `package.json` racine (script `test:release`)

**Interfaces :**
- Produit (`release.ts`) :
  - `parseTag(tag: string): { version: string; base: string; prerelease: boolean }` — lève une erreur si le tag ne suit pas `v<maj>.<min>.<patch>[-<pré-version>]`.
  - `workspaceVersion(cargoToml: string): string` — valeur `version` de la section `[workspace.package]` ; erreur si absente.
  - `changelogSection(md: string, version: string): string` — corps (sans le titre) entre `## [<version>]` et le titre `## ` suivant, espaces de bord retirés ; erreur si absente ou vide.
  - `sha256Line(fileName: string, data: Uint8Array): string` — `"<hex minuscule>  <fileName>\n"` (deux espaces, format `sha256sum`).
- Produit (`prepare.ts`) : `node tools/release/prepare.ts --tag <tag> --installer <chemin> --out <dossier>` :
  - lit `Cargo.toml` et `CHANGELOG.md` à la racine du dépôt ;
  - échoue (code 1, message en français) si `parseTag(tag).base !== workspaceVersion(...)` ;
  - écrit `<out>/notes.md` (section du CHANGELOG pour `base`) et `<out>/<nom de l'installeur>.sha256` ;
  - écrit `prerelease=true|false` dans le fichier `$GITHUB_OUTPUT` s'il est défini, sinon sur la sortie standard.

- [ ] **Étape 1 : tests qui échouent** — `release.test.ts` (style `node:test` + `node:assert/strict`, comme l'overlay) :

```ts
test("parseTag", () => {
  assert.deepEqual(parseTag("v1.0.0"), { version: "1.0.0", base: "1.0.0", prerelease: false });
  assert.deepEqual(parseTag("v1.0.0-rc.1"), { version: "1.0.0-rc.1", base: "1.0.0", prerelease: true });
  for (const bad of ["1.0.0", "v1.0", "v1.0.0.0", "vx.y.z", "v1.0.0-"]) assert.throws(() => parseTag(bad));
});

test("workspaceVersion lit [workspace.package]", () => {
  const toml = '[workspace]\nmembers = []\n\n[workspace.package]\nedition = "2024"\nversion = "1.0.0"\n\n[workspace.dependencies]\nversion = "9.9.9"\n';
  assert.equal(workspaceVersion(toml), "1.0.0");
  assert.throws(() => workspaceVersion("[package]\nversion = \"1.0.0\"\n"));
});

test("changelogSection", () => {
  const md = "# Journal\n\n## [Non publié]\n\n## [1.0.0] - 2026-11-28\n\n### Ajouté\n- A\n\n## [0.9.0]\n- B\n";
  assert.equal(changelogSection(md, "1.0.0"), "### Ajouté\n- A");
  assert.throws(() => changelogSection(md, "2.0.0"));
  assert.throws(() => changelogSection("## [1.0.0]\n\n## [0.9.0]\n", "1.0.0"));
});

test("sha256Line", () => {
  assert.equal(
    sha256Line("a.exe", new TextEncoder().encode("abc")),
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.exe\n",
  );
});
```

Script racine : `"test:release": "node --test \"tools/release/*.test.ts\""`.

- [ ] **Étape 2 : les lancer** — `npm run test:release` → FAIL (module absent).

- [ ] **Étape 3 : implémenter** `release.ts` (`node:crypto` pour la somme ; pas de dépendance), puis `prepare.ts` (`node:util` `parseArgs`, `node:fs`). Uniquement de la syntaxe TypeScript effaçable (pas d'`enum`, imports avec extension `.ts`), comme l'overlay.

- [ ] **Étape 4 : relancer** — `npm run test:release` → PASS.

- [ ] **Étape 5 : essai de bout en bout local** — avec un `CHANGELOG.md` provisoire non commité qui contient `## [1.0.0]` :
  - `node tools/release/prepare.ts --tag v1.0.0-rc.1 --installer target/release/bundle/nsis/<installeur>.exe --out <scratchpad>` → `prerelease=true`, `notes.md` et `.sha256` écrits ; la somme égale `(Get-FileHash <installeur>).Hash.ToLower()` ;
  - `--tag v1.0.1` → code 1, message de version ;
  - `CHANGELOG.md` provisoire supprimé ensuite.

- [ ] **Étape 6 : CI** — ajouter l'étape `Tests de l'outil de release` (`npm run test:release`) à `ci.yml`, après les tests de l'UI.

- [ ] **Étape 7 : commit** — `build: outil de préparation de release`.

---

### Tâche 4 : `release.yml` et `CHANGELOG.md`

**Fichiers :**
- Modifier : `.github/workflows/ci.yml` (ajout de `workflow_call:`)
- Créer : `.github/workflows/release.yml`
- Créer : `CHANGELOG.md`

**Interfaces :**
- Consomme : `npm run release:build` (tâche 2), `node tools/release/prepare.ts` (tâche 3).

- [ ] **Étape 1 : `ci.yml`** — ajouter `workflow_call:` aux déclencheurs. Rien d'autre ne change.

- [ ] **Étape 2 : `release.yml`** :
  - `on: push: tags: ["v*"]` ;
  - job `checks` : `uses: ./.github/workflows/ci.yml` ;
  - job `release` : `needs: checks`, `runs-on: windows-latest`, `permissions: contents: write`. Étapes :
    1. checkout, setup-node 24 (cache npm), `npm ci`, toolchain Rust stable, `Swatinem/rust-cache@v2` (mêmes versions d'actions que `ci.yml`) ;
    2. `npm run release:build` ;
    3. installeur trouvé par motif dans `target/release/bundle/nsis/*-setup.exe` ; échec s'il n'y en a pas exactement un ;
    4. `node tools/release/prepare.ts --tag ${{ github.ref_name }} --installer <installeur> --out dist-release` (id `prep`) ;
    5. `gh release create ${{ github.ref_name }} <installeur> dist-release/<installeur>.sha256 --draft --title "PreShowBeat ${{ github.ref_name }}" --notes-file dist-release/notes.md`, avec `--prerelease` si `steps.prep.outputs.prerelease == 'true'` ; `GH_TOKEN: ${{ github.token }}`.
  - Ni `tauri-action`, ni autre action externe que celles de `ci.yml`.
  - `dist-release/` ajouté au `.gitignore`.

  Dans la note J6 (tâche 7), noter la procédure si le brouillon existe déjà : le supprimer, puis relancer le job.

- [ ] **Étape 3 : `CHANGELOG.md`** — format « Keep a Changelog », en français ; en-tête court, `## [Non publié]` vide, puis `## [1.0.0] - <date du tag final>`. Section `### Ajouté` qui décrit la V1 pour un utilisateur (pas les jalons) :
  - capture du son d'une application (Windows 11) ou de tout le système (Windows 10) ;
  - overlay « Pulse » pour OBS : cercle ou barres en bas, beats, drops, particules, image centrale, titre, compte à rebours, texte de fin, mode repos ;
  - réglages en direct (sensibilité, seuil de drop, lissage, couleurs) conservés entre deux lancements ;
  - aperçu dans l'app ; URL OBS à copier ; 100 % local ;
  - installeur Windows sans droits admin.

  La date reste celle du jour en `rc` ; elle est mise à jour au tag final si elle change.

- [ ] **Étape 4 : vérifier localement** — `npm run test:release` ; `node tools/release/prepare.ts --tag v1.0.0-rc.1 --installer <installeur local> --out <scratchpad>` → `notes.md` = section 1.0.0 ; YAML relu (indentation, `needs`, `permissions`). Le vrai test est la tâche 6.

- [ ] **Étape 5 : commit** — `ci: release en brouillon sur tag` et `docs: CHANGELOG 1.0.0`.

---

### Tâche 5 : captures d'écran

**Fichiers :**
- Créer : `docs/images/overlay-cercle.png`, `docs/images/overlay-bas.png`, `docs/images/app.png`

- [ ] **Étape 1 : préparer** — `cargo run -p preshowbeat --release` ; source : un lecteur qui joue un morceau CC0 de `cc0-sources/` (hors dépôt) ; titre, image et couleurs par défaut ou neutres (aucune donnée personnelle).

- [ ] **Étape 2 : overlay** — capture 1920×1080 de `http://127.0.0.1:<port>/overlay` pendant un drop, disposition cercle puis bas. Méthode : Edge sans interface (`msedge --headless=new --window-size=1920,1080 --default-background-color=0B0E14FF --virtual-time-budget=<ms> --screenshot=<fichier> <url>`), plusieurs prises, garder la meilleure. Si le rendu sans interface ne marche pas, demander à l'auteur une capture depuis OBS.

- [ ] **Étape 3 : fenêtre de l'app** — capture de la seule fenêtre (PowerShell, `GetWindowRect` + `CopyFromScreen`). **Avant de la garder** : aucune donnée personnelle visible (liste des sources : n'y laisser que des applications neutres) ; sinon refaire.

- [ ] **Étape 4 : poids** — chaque PNG < 500 Ko (réduire la palette ou la taille si besoin, sans nouvelle dépendance ; sinon le noter).

- [ ] **Étape 5 : validation de l'auteur** — lui montrer les trois images ; ne commiter qu'après son accord.

- [ ] **Étape 6 : commit** — `docs: captures d'écran`.

---

### Tâche 6 : essai `v1.0.0-rc.1`

- [ ] **Étape 1 : accord** — demander à l'auteur l'accord pour pousser la branche `j6` et le tag `v1.0.0-rc.1`. Avant : `git grep -c -i "$env:USERNAME"` sur la branche → aucun résultat (n'afficher que le compte).

- [ ] **Étape 2 : pousser** — `git tag v1.0.0-rc.1` puis `git push origin j6 v1.0.0-rc.1`.

- [ ] **Étape 3 : suivre le workflow** — `gh run watch <id> --exit-status` en arrière-plan. Attendu : `checks` vert, `release` vert, brouillon marqué pré-version avec l'installeur et le `.sha256`. En cas d'échec : cause racine, correctif, nouveau tag `rc.N+1` (avec accord).

- [ ] **Étape 4 : essai de l'auteur** — lui donner la liste du § 9 de la conception plus les points de vigilance 1, 2 et 4 de ce plan :
  - téléchargement depuis le brouillon, somme vérifiée (`Get-FileHash`) ;
  - SmartScreen : capture → `docs/images/smartscreen.png` (fichier fourni par l'auteur) ;
  - installation sans droits admin, en français ; app, capture, overlay dans OBS ; réglages existants relus ;
  - réinstallation par-dessus avec l'app ouverte ;
  - désinstallation app ouverte, puis avec et sans la case des données ; aucun processus résiduel (`tools/measure.ps1` ou Gestionnaire des tâches) ;
  - si une machine Windows 10 ou sans WebView2 est disponible : WebView2 installé par l'installeur (sinon, « non vérifié » dans la note J6).

- [ ] **Étape 5 : nom d'utilisateur dans l'exe installé** — `Select-String -Path <exe installé> -Pattern $env:USERNAME -SimpleMatch -Quiet` → `False` (n'afficher que le booléen, jamais le chemin).

- [ ] **Étape 6 : retours** — chaque problème corrigé avec test quand c'est possible, puis `rc` suivante (retour à l'étape 1).

- [ ] **Étape 7 : commit** — `docs: capture SmartScreen` (après accord de l'auteur sur l'image).

---

### Tâche 7 : `v1.0.0`, contrôle avant publication et clôture

**Fichiers :**
- Créer : `docs/notes/2026-11-28-j6-verification.md` (date du jour réelle)
- Modifier : `docs/notes/2026-11-27-etat-et-suite.md`, `CHANGELOG.md` (date)

- [ ] **Étape 1 : note de vérification J6** — tâches faites, résultats de l'essai, taille de l'installeur, mineurs J5 corrigés et reportés, procédure « brouillon déjà existant », contrôle du § 8.

- [ ] **Étape 2 : note de reprise** — section « Fait dans le plan 6 », suite (après la V1 : langues, bouton GitHub, personnalisation de l'overlay ; mineurs J5 reportés).

- [ ] **Étape 3 : fusion** — `git switch main` ; `git merge --ff-only j6` ; vérifications globales vertes.

- [ ] **Étape 4 : contrôle avant publication (§ 8)** — n'afficher que des comptes :
  - `git log -p main | Select-String -SimpleMatch $env:USERNAME | Measure-Object` → 0 ; idem pour `C:\Users\` ;
  - `git log --format='%an <%ae>' | Sort-Object -Unique` → une seule identité ;
  - motifs de secrets (`BEGIN .*PRIVATE KEY`, `ghp_`, `github_pat_`, `sk-`, `.env`) → 0 ;
  - `git ls-remote --heads origin` → `main` seulement (plus `j6` si elle a été poussée : à supprimer, voir étape 6) ;
  - aucun fichier sous `traces/` ni `cc0-sources/` suivi.

- [ ] **Étape 5 : tag final** — date du `CHANGELOG.md` à jour (commit si changée) ; accord de l'auteur ; `git tag v1.0.0` ; `git push origin main v1.0.0` ; workflow suivi → brouillon non pré-version.

- [ ] **Étape 6 : nettoyage** — avec accord de l'auteur : supprimer les brouillons `rc` (`gh release delete v1.0.0-rc.N --yes`), les tags `rc` distants (`git push origin --delete v1.0.0-rc.N`) et la branche distante `j6`. Supprimer `j6` en local.

- [ ] **Étape 7 : textes pour l'auteur** — proposer dans la conversation le texte complet du README (plan du § 7.3 de la conception, captures de `docs/images/`) et de la LICENSE MIT (« Copyright (c) 2026 Le Big M »). Ne créer aucun des deux fichiers.

- [ ] **Étape 8 : commit et mémoire** — `docs: J6 terminé, état et suite` ; mise à jour de la mémoire du projet. Rappeler à l'auteur ce qui lui reste : créer README et LICENSE, publier la release, rendre le dépôt public.
