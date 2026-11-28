# J6 — Publication : conception

Date : 2026-11-28 · Statut : à valider par l'auteur.
Références : conception générale `docs/specs/2026-11-27-preshowbeat-design.md` (§ 2, 3, 10, 13, 14), note de reprise `docs/notes/2026-11-27-etat-et-suite.md`, note J5 `docs/notes/2026-11-28-j5-verification.md`.

## 1. Intention

PreShowBeat doit pouvoir être installé par d'autres streamers sans difficulté : un installeur Windows produit par la CI, téléchargeable depuis une release GitHub, avec une documentation qui couvre l'installation, OBS, la synchro, SmartScreen et la musique sans DMCA.

Déroulé voulu par l'auteur : **tout se fait sur le dépôt privé**. La release reste en brouillon ; l'auteur la télécharge et la vérifie ; il passe lui-même la release et le dépôt en public une fois satisfait.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs**
- Workflow `release.yml` : un tag `v*` produit une release GitHub **en brouillon** avec l'installeur NSIS et sa somme SHA-256.
- Installeur NSIS par utilisateur (sans droits admin), en français, qui embarque le programme d'installation de WebView2.
- Version `1.0.0`, `CHANGELOG.md`.
- Captures d'écran pour le README.
- Texte du README et de la licence MIT **proposé** à l'auteur (il crée lui-même les fichiers).
- Trois mineurs de la revue J5 corrigés (§ 6).
- Contrôle de l'historique avant le passage en public (§ 8).

**Non-objectifs**
- Rendre le dépôt ou la release publics : fait par l'auteur.
- Signature de code, mise à jour automatique (hors V1, conception générale § 2).
- Traduction de l'app, bouton GitHub dans l'app : version suivante (§ 10).
- Vérification casque branché/débranché : retirée par l'auteur.
- Mineurs J5 plus risqués : arrêt forcé par `ExitProcess`, rotation du journal bloquée par une visionneuse, échecs d'écriture des réglages visibles seulement à l'arrêt. Reportés après la V1.

**Anti-objectifs** (échec même si « ça marche »)
- Le README ou la LICENSE écrits par le développeur.
- Une release publiée (non brouillon) ou le dépôt rendu public par la CI ou par le développeur.
- Le nom d'utilisateur Windows ou un chemin du profil dans un fichier suivi, l'historique, un exécutable de la release ou une sortie affichée.
- Une action externe de plus avec droit d'écriture sur le dépôt.
- Un installeur qui demande les droits admin.

## 3. Contraintes

- Stack existante : workspace Cargo, workspaces npm (`overlay`, `app/ui`), Tauri 2.12, CI `windows-latest`.
- Nouvelle dépendance **à faire valider** : `@tauri-apps/cli` (dépendance de développement npm, à la racine), seule façon de produire l'installeur avec le bundler de Tauri. Version alignée sur la crate `tauri` (2.x), figée par `package-lock.json`.
- Dépôt privé : les minutes de GitHub Actions comptent (runners Windows comptés double). Le workflow de release ne tourne que sur tag.
- Chaque `git push` (branche ou tag) demande l'accord de l'auteur.
- Commits courts en français, sans ligne d'attribution ; aucune mention d'IA dans le dépôt.

## 4. Approches

Pour la release, deux façons ont été comparées (l'outil de build de Tauri est nécessaire dans les deux) :

- **A. Workflow écrit à la main** : build, `Get-FileHash`, `gh release create --draft`. Chaque étape est lisible, seules les actions déjà utilisées par `ci.yml` et `gh` (préinstallé sur les runners) servent. Environ 40 lignes de YAML à maintenir.
- **B. `tauri-apps/tauri-action`** : moins de YAML, méthode standard de Tauri ; mais une action externe de plus avec droit d'écriture, une étape SHA-256 quand même à part, moins de contrôle sur les noms et les notes.
- Écarté : `cargo install tauri-cli` (recompile l'outil à chaque release, alors que le projet passe déjà par npm) ; build local envoyé à la main (contraire à « produit par CI »).

**Choix de l'auteur : A.**

## 5. Packaging et release

### 5.1 Configuration du bundle (`app/src-tauri/tauri.conf.json`)

- `bundle.active: true`, `targets: ["nsis"]`.
- `bundle.windows.webviewInstallMode: { "type": "embedBootstrapper" }` (conception générale § 3 et § 10).
- `bundle.windows.nsis.installMode: "currentUser"`, `languages: ["French"]`.
- Métadonnées : `publisher` « Le Big M », `copyright`, `shortDescription`, `category`.
- Version : une seule source, le `Cargo.toml` du workspace (`1.0.0`). Le champ `version` de `tauri.conf.json` est retiré (Tauri lit alors la version de la crate). `overlay/package.json` et `app/ui/package.json` passent aussi à `1.0.0` pour rester cohérents.
- L'identifiant `io.github.preshowbeat` est conservé : il fixe le dossier des réglages et des journaux ; le changer ferait perdre les réglages existants de l'auteur.

### 5.2 Script de build

Un script npm à la racine construit dans l'ordre : overlay, UI, puis `tauri build`. Il sert en local et en CI. Le `beforeBuildCommand` de Tauri peut porter les deux premiers builds (au choix du builder).

### 5.3 `release.yml`

- Déclencheur : `push` d'un tag `v*`. Permissions : `contents: write` pour ce seul workflow.
- Les mêmes vérifications que `ci.yml` passent avant le build (fmt, clippy, tests Rust, tests et builds front). Réutilisation par `workflow_call` ou duplication : au choix du builder, sans changer ce que vérifie `ci.yml`.
- Contrôle : la version du tag, sans le `v` **ni le suffixe de pré-version** (`-rc.1`…), doit égaler celle du `Cargo.toml` du workspace, sinon échec. Le `Cargo.toml` reste à `1.0.0` pendant les `rc` (choix du développeur : pas de commit de version par `rc` ; l'installeur d'essai porte donc le nom de la `1.0.0`).
- Build de l'installeur, puis fichier `<installeur>.sha256` au format `sha256sum` (`<somme>  <nom>`).
- Notes de release : la section du `CHANGELOG.md` qui correspond à la version (échec si elle manque).
- `gh release create <tag> --draft` avec l'installeur et le `.sha256` ; `--prerelease` si le tag contient un `-` (ex. `v1.0.0-rc.1`).
- Le build se fait sur le runner : aucun chemin du profil de l'auteur ne peut se retrouver dans l'exécutable. Les chemins du runner (`runneradmin`, registre Cargo) qui y figurent sont acceptés : la règle vise le profil de l'auteur (choix du développeur). Vérification locale au § 8.

### 5.4 Séquence de publication

1. Tag `v1.0.0-rc.1` poussé (accord de l'auteur) → brouillon de release.
2. L'auteur télécharge, installe, vérifie (liste du § 9) et fait la capture SmartScreen.
3. Corrections éventuelles, `rc.2` si besoin.
4. Tag `v1.0.0` → brouillon final.
5. Contrôle de l'historique (§ 8). Les brouillons `rc` sont supprimés et les tags `v1.0.0-rc.*` effacés du dépôt distant (push de suppression avec l'accord de l'auteur) : seul `v1.0.0` reste (choix du développeur).
6. L'auteur crée README et LICENSE (à partir des textes proposés), publie la release et rend le dépôt public.

## 6. Mineurs J5 corrigés

- `blob:` retiré de `img-src` dans la CSP de `tauri.conf.json`.
- `logo_seq` normalisé au chargement des réglages (un fichier de J4 dont l'image a disparu ne repart plus à 1), avec test.
- Route `/overlay?preview=1` : l'UI ne l'utilise plus. Le paramètre et ce qui en dépend côté overlay sont retirés (ou, si la route sert encore aux tests, l'overlay ne s'annonce plus comme client OBS) ; le test `server.rs` concerné est mis à jour.

Chaque correction s'accompagne d'un test qui échoue avant, ou d'une vérification notée.

## 7. Documentation

### 7.1 `CHANGELOG.md` (écrit par le développeur)

Format « Keep a Changelog », en français. Une section `1.0.0` qui résume la V1 pour un utilisateur (pas l'historique des jalons). Les sections `rc` ne sont pas gardées : leurs notes viennent de la section `1.0.0`.

### 7.2 Captures (`docs/images/`, versionnées)

- Overlay, disposition cercle, pendant un drop ; disposition en bas. Prises par le développeur sur un morceau CC0, PNG en 1920×1080 au plus, poids raisonnable (< 500 Ko chacune visé).
- Fenêtre de l'app : prise par le développeur si l'outil de capture d'écran est disponible, sinon par l'auteur.
- SmartScreen (« Windows a protégé votre PC ») : prise par l'auteur pendant l'essai de la `rc.1`.

### 7.3 README (texte proposé à l'auteur, dans la conversation)

En français. Sections :
- Présentation (ce que fait l'app, capture) ; 100 % local, gratuit.
- Configuration requise : Windows 11 (capture par application) ; Windows 10 : capture de tout le système.
- Installation : téléchargement depuis la release, somme SHA-256, SmartScreen (« Informations complémentaires → Exécuter quand même », capture), désinstallation.
- Utilisation : choix de la source, réglages, compte à rebours, image.
- OBS : source navigateur, URL copiée depuis l'app, 1920×1080, 60 i/s, « Arrêter la source quand elle n'est pas visible » coché, « Actualiser le navigateur quand la scène devient active » décoché, lancer l'app avant d'afficher la scène.
- Cadence : seul l'aperçu de l'app tourne à 25 i/s ; l'overlay dans OBS (ou autre logiciel de stream) suit la cadence de la source navigateur, jusqu'à 60 i/s.
- Synchro : le visuel arrive environ 40 à 70 ms après le son ; décalage de synchronisation OBS sur la piste musique.
- Dépannage : page blanche ou plantage de l'interface → lancer avec `PRESHOWBEAT_WEBVIEW=standard` ; port occupé ; lien « Journaux ».
- Musique et DMCA : musique libre de droits recommandée.
- Licence MIT.

### 7.4 LICENSE

Texte MIT standard proposé dans la conversation, titulaire « Le Big M », année 2026.

## 8. Contrôle avant le passage en public

Fait par le développeur, résultat noté sans rien afficher de sensible :
- Aucune occurrence du nom d'utilisateur Windows de l'auteur ni de chemin de son profil dans tout l'historique de `main` (`git log -p` ou équivalent). Même recherche dans l'exécutable installé depuis le brouillon (l'exe est compressé dans l'installeur : on cherche dans l'exe installé). Vérifié une première fois le 2026-11-28 sur l'historique : 0 occurrence.
- Identités des commits : uniquement l'identité validée.
- Aucun secret (motifs de clés, `.env`, `.pem`…).
- Branches poussées : `main` et les tags seulement ; `backup/avant-nettoyage` et `j2-prototype` restent locales.
- Aucune donnée musicale protégée (`traces/`, `cc0-sources/` hors dépôt ; seules les fixtures CC0 versionnées).

## 9. Vérification (liste pour l'essai de la `rc`)

- L'installeur se télécharge depuis le brouillon ; la somme SHA-256 correspond.
- Installation sans droits admin, en français ; raccourci dans le menu Démarrer.
- L'app démarre, capture une application, l'overlay fonctionne dans OBS.
- Réglages conservés après relance.
- Désinstallation propre ; aucun processus résiduel.
- (Si une machine Windows 10 ou sans WebView2 est disponible) installation de WebView2 par l'installeur.
- CI : `ci.yml` toujours vert ; `release.yml` refuse un tag dont la version ne correspond pas.

## 10. Après la V1 (idées de l'auteur)

- Autres langues dans l'app (le README pourra être complété ou traduit à ce moment).
- Bouton GitHub dans l'app.
- Personnalisation complète de l'overlay (voir la note de reprise).

## 11. Laissé au builder

- Réutilisation de `ci.yml` par `workflow_call` ou duplication des étapes.
- `beforeBuildCommand` ou script npm pour l'ordre des builds.
- Extraction de la section du CHANGELOG (PowerShell dans le workflow).
- Méthode pour jouer le morceau CC0 pendant les captures.
- Raccourci sur le bureau : valeur par défaut de Tauri.
