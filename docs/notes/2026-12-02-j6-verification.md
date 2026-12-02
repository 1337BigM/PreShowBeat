# Vérification J6 — publication

Date : 2026-12-02 · Branche `j6` · Plan : `docs/plans/2026-11-28-j6-publication.md` · Conception : `docs/specs/2026-11-28-j6-publication-design.md`

## Mineurs de la revue J5 (tâche 1)

Corrigés, chacun avec un test qui échouait avant :
- `logo_seq` normalisé au chargement : un fichier de J4 dont l'image a disparu continue la suite des révisions (test `old_file_with_lost_logo_continues_from_rev`).
- `/overlay?preview=1` s'annonce comme aperçu, plus comme client OBS (`roleFromSearch`, testé). La route reste servie, sans damier.
- `blob:` retiré de `img-src` dans la CSP : l'image est chargée par `fetch` et `createImageBitmap`, sans URL `blob:`.

Reportés après la V1 : arrêt forcé par `ExitProcess`, rotation du journal bloquée par une visionneuse, échecs d'écriture des réglages visibles seulement à l'arrêt. Vérification du casque : retirée par l'auteur.

## Installeur (tâche 2)

- Version `1.0.0`, une seule source : le `Cargo.toml` du workspace (le champ `version` de `tauri.conf.json` est retiré).
- `@tauri-apps/cli` 2.12.6 (validé par l'auteur), script `npm run release:build` (overlay, UI, puis `tauri build`).
- NSIS par utilisateur, en français, programme d'installation de WebView2 inclus. Installeur : `PreShowBeat_1.0.0_x64-setup.exe`, 4,3 Mo.
- Essai local en mode silencieux : installé sans droits admin (entrée de désinstallation dans HKCU seulement, éditeur « Le Big M »), raccourci dans le menu Démarrer, app lancée (fenêtre, overlay HTTP 200), fermée en moins d'une seconde sans processus résiduel ; désinstallation propre, réglages conservés.

## Outil de release et workflow (tâches 3 et 4)

- `tools/release/` : contrôle du tag par rapport à la version (le suffixe `-rc.N` est ignoré), notes tirées de la section du `CHANGELOG.md`, somme SHA-256 au format `sha256sum`. 4 tests (`npm run test:release`), lancés par `ci.yml`.
- Essai local : un tag d'une autre version, un tag sans `v` ou une section absente du CHANGELOG font échouer l'outil (code 1, message en français) avant toute création de release.
- `release.yml` : sur tag `v*`, réutilise `ci.yml` (`workflow_call`), construit l'installeur, puis `gh release create --draft` (pré-version si le tag contient `-`). Valeurs du tag passées par variables d'environnement. Aucune action externe en plus de celles de `ci.yml`.
- `ci.yml` ne se lance plus sur les tags (seulement les branches, les pull requests et l'appel par `release.yml`) : pas de double exécution.
- **Brouillon déjà existant** pour un tag : le job `guard` arrête le workflow avant tout build (`gh release view` voit les brouillons : vérifié). Supprimer le brouillon (`gh release delete <tag> --yes`), puis relancer.

## Revue finale de la branche

Relecteur indépendant : « prêt à fusionner, avec corrections avant le tag `v1.0.0` ». Aucun point critique. Corrigé, avec des tests qui échouaient avant (`tools/release/workflow.test.ts`) :
- **Jeton en écriture exposé au code tiers du build** (dépendances npm, `build.rs`, actions tierces) : `release.yml` est découpé en `guard` → `checks` → `build` (lecture seule, checkout sans jeton gardé) → `publish` (écriture, sans checkout ni action tierce, artefact transmis par `upload-artifact` / `download-artifact`).
- **Relance sur un brouillon existant** : `gh release create --draft` ne vérifie pas l'existence d'un brouillon et en créerait sans doute un second. Le job `guard` arrête désormais le workflow.

Mineurs reportés :
- contrôle de version après le build complet (coût en minutes si le tag est faux) ;
- pas de `timeout-minutes` sur les jobs ;
- `tools/release/*.ts` hors vérification `tsc` ;
- liens de bas de CHANGELOG (`[1.0.0]: https://…`) inclus dans la section de la dernière version ;
- `dtolnay/rust-toolchain@stable` et actions tierces non figées par SHA (build non reproductible) ;
- `.max(logo_rev)` redondant dans `set_logo`.

## Captures (tâche 5)

`docs/images/` : `overlay-cercle.png` (morceau CC0, Edge sans interface sur `psb-dev`), `overlay-bas.png` (app de l'auteur, disposition « Barres en bas »), `app.png` et `smartscreen.png` (fournies par l'auteur). Toutes validées par l'auteur. Le dossier local `Captures test J6/` est ignoré par git (une capture y montre un chemin personnel).

## Essai de la `v1.0.0-rc.1` (tâche 6)

- Workflow Release sur GitHub : vérifications, build et release verts ; CI de `j6` verte. Brouillon marqué pré-version avec l'installeur (4,5 Mo), le `.sha256` et les notes de la section 1.0.0.
- Essai de l'auteur :
  - sommes SHA-256 identiques ;
  - SmartScreen « Windows a protégé votre ordinateur » au premier lancement ;
  - installation en français, sans droits admin ;
  - réglages existants repris, capture d'une application et overlay dans OBS OK ;
  - réinstallation : l'installeur propose de réinstaller ou de désinstaller, et demande de fermer l'app ouverte ;
  - désinstallation, avec ou sans suppression des données : demande de fermer l'app, suppression propre.
- Non vérifié : installation de WebView2 sur une machine qui ne l'a pas (aucune machine Windows 10 disponible).
- Nom d'utilisateur Windows de l'auteur : absent de l'exe installé depuis la `rc.1` (recherche ASCII et UTF-16).

## Contrôle avant le passage en public

Sur tout l'historique de `main` après fusion de `j6` :
- nom d'utilisateur Windows de l'auteur : 0 occurrence ; seule ligne avec `C:\Users\` : la consigne de recherche du plan 6 ;
- une seule identité (auteur et committer), aucun trailer d'attribution ;
- motifs de secrets (clés privées, jetons GitHub, AWS, `sk-`) : seule occurrence, la liste de motifs du plan 6 ; aucun fichier `.env` ;
- aucun fichier sous `traces/` ni `cc0-sources/` ;
- `rc.2` : workflow restructuré validé (`guard`, `checks`, `build`, `publish` verts, somme vérifiée).

## Publication

- `README.md` et `LICENSE` (MIT, « Le Big M ») : textes proposés puis validés par l'auteur, écrits à sa demande.
- Le tag `v1.0.0` est reposé sur le commit qui les contient (le premier brouillon, jamais publié, est supprimé), pour que l'archive source de la release les inclue. Release recréée par la CI, puis publiée à la demande de l'auteur.
- Reste à l'auteur : rendre le dépôt public.
