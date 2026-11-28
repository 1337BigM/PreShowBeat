# PreShowBeat — Plan 5 : J5 (robustesse et sobriété)

**Goal:** Faire passer l'app, fenêtre ouverte, de 342 Mo à 110 Mo de mémoire privée au plus, et réduire fortement son CPU, sans rien retirer de visible. L'aperçu en direct reste intégré à l'UI. Ajouter un journal dans un fichier, une fermeture rapide garantie, des mesures reproductibles et la liste de contrôle manuelle de J5.

**Architecture:**
- L'aperçu quitte l'iframe : un module `overlay/src/scene.ts` regroupe l'état, les particules, l'image et le dessin de l'overlay. OBS (`overlay/src/main.ts`) et l'UI (`app/ui/src/preview.ts`) l'utilisent tous deux, donc **un seul code de rendu**.
- WebView2 est réglé dans `tauri.conf.json` (`additionalBrowserArgs`) : sans GPU, JavaScript sans compilation à la volée, processus GPU et réseau fusionnés, tas JavaScript limité.
- L'UI n'écrit dans la page que les valeurs qui changent (`app/ui/src/dom.ts`), à 30 images par seconde, et se met en pause quand la fenêtre est réduite (événement émis par l'app).
- Journal : `app/src-tauri/src/journal.rs` (rotation, plafond), abonné `tracing-subscriber` installé par l'app.

**Tech Stack:** Rust (crates du dépôt, Tauri 2, `tracing`, `tracing-subscriber`), TypeScript + Vite, tests via `node --test`, PowerShell pour la mesure.

**Spec:**
- À lire en premier : `docs/specs/2026-11-28-j5-robustesse-design.md` (conception J5, validée).
- Spec principal : `docs/specs/2026-11-27-preshowbeat-design.md` (§ 2, § 7.1, § 9, § 10, § 14).

**Hors périmètre :** UI native ; changement du rendu, des beats ou des drops ; faux drop après un breakdown persistant ; mineurs de confort de l'UI (J6) ; mémoire et CPU d'OBS.

## Dépendances

- **Nouvelle, validée par l'auteur le 2026-11-28** : `tracing-subscriber` pour `app/src-tauri` (même version que `tools/psb-dev`, `default-features = false`, features `fmt`, `env-filter`, `std`).
- `tracing` (déjà utilisé par `psb-audio` et `psb-server`) ajouté à `app/src-tauri`.
- Aucune dépendance npm.

## Global Constraints

- **Commits :**
  - messages courts en français, **sans ligne d'attribution** ;
  - aucune mention d'IA dans les commits ni dans les docs ;
  - ne jamais créer ni modifier `README*` ni `LICENSE*` ;
  - aucun `git push` sans accord explicite.
- **Confidentialité :** aucun chemin du profil Windows dans les fichiers suivis, les journaux, les messages de l'UI ou les sorties, y compris celles de `tools/measure.ps1`. Le journal ne contient jamais le titre ni l'artiste d'un morceau, ni un texte saisi par l'utilisateur.
- `psb-core` inchangé. `psb-control` ne dépend ni de Tauri, ni du DOM, ni de `tracing`.
- **Protocole JSON v1 inchangé.** La route `/overlay?preview=1` reste servie.
- **Serveur :** lié uniquement à `127.0.0.1`, Host vérifié sur toutes les routes.
- **Overlay et aperçu :** Canvas 2D ; aucune allocation dans la boucle d'animation ; pas de `shadowBlur` ni de `filter`. OBS dessine à sa propre cadence (rien ne la limite) ; **l'aperçu de l'UI est limité à 30 images par seconde**.
- **Options de WebView2** (§ 5.2 de la conception), dans cet ordre, en une chaîne :
  `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --in-process-gpu --enable-features=NetworkServiceInProcess2 --js-flags="--lite-mode --max-semi-space-size=1 --max-old-space-size=16"`
- **Journal :** `preshowbeat.log` dans `app_log_dir`, 3 fichiers gardés au plus (`preshowbeat.log`, `.1.log`, `.2.log`), 2 Mo au plus par lancement, niveau `info`, `debug` si `PRESHOWBEAT_LOG=debug`.
- **Avant `cargo test --workspace` :** `npm run build -w overlay` **et** `npm run build -w app/ui`.
- **Mesures :** toujours avec `tools/measure.ps1`, sur l'exécutable release, la variable `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` vidée.
- **Branche de travail :** `j5`, créée depuis `main` (déjà créée, conception commitée).

## Review Focus

1. **Option de WebView2 mal supportée** (machine sans GPU dédié, pilote ancien, mise à jour de WebView2) : démarrage impossible, page blanche ou plantage d'un processus. On attend une app qui démarre, et une option retirable sans toucher au code → vérification manuelle en tâche 2, repli documenté.
2. **Taille du cadre de l'aperçu qui change** (fenêtre redimensionnée, écran à 125 ou 150 %, déplacement vers un autre écran). On attend un aperçu net, ni étiré ni flou, et des dégradés recalculés → tests en tâche 5.
3. **Fermeture avec OBS connecté, en plein décompte ou pendant une ré-attache** : la fenêtre se ferme en moins de 3 s, sans processus résiduel → tests en tâche 9.
4. **Dossier des journaux impossible à écrire** (droits, disque plein) : l'app démarre quand même, sans journal → tests en tâche 8.
5. **Image retirée puis remise** pendant qu'un client était lent ou en pause : la nouvelle image s'affiche, jamais l'ancienne → tests en tâche 10.

## Points de revue

- **Après la tâche 7** : mesure intermédiaire avec `tools/measure.ps1` ; si la mémoire dépasse 110 Mo ou le CPU 10 %, on s'arrête et on montre la répartition à l'auteur.
- **Après la tâche 9** : démonstration par l'auteur (aperçu, OBS, fenêtre réduite, fermeture).
- **Fin de branche** : revue de toute la branche, corrections, puis fusion dans `main` (avance rapide) sur accord.

## Écart à la conception

- Conception § 5.7, « `Running` jamais émis après `Reattached` » : déjà couvert. Le contrôleur traduit `Reattached` en `CaptureState::Running` (`crates/psb-control/src/controller.rs`, `on_event`). Rien à coder ; le point passe dans la liste de contrôle (ré-attache).
- Conception § 5.5, « drops détectés » dans le journal : écrits par `psb-server` (qui utilise déjà `tracing`) dans `publish_frame`, pour ne pas ajouter `tracing` à `psb-control`.

---

### Task 1 : script de mesure (`tools/measure.ps1`) et point de départ

**Files:**
- Create: `tools/measure.ps1`
- Create: `docs/notes/2026-11-28-j5-verification.md` (section « Mesures », point de départ)

**Interfaces:**
- Produces : `tools/measure.ps1 [-Exe <chemin>] [-Warmup <s>=20] [-Window <s>=20] [-Minimize] [-Label <texte>]`.
  - Vide `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, lance l'exécutable (défaut `target\release\preshowbeat.exe`), attend `Warmup` secondes.
  - Relève, pour `preshowbeat.exe` et tous ses descendants : nom, type (`--type=` et sous-type utilitaire, lus dans la ligne de commande mais **jamais affichés en entier**), mémoire privée, plage de travail privée (`Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate`), CPU moyen sur `Window` secondes (en % d'un cœur).
  - Avec `-Minimize` : refait la mesure CPU après avoir réduit la fenêtre (`ShowWindow(…, 6)`).
  - Ferme la fenêtre (`CloseMainWindow`), chronomètre la sortie, puis vérifie qu'aucun processus de l'arbre ne reste. Affiche « fermeture : N,N s » et « processus résiduels : 0 ».
  - Sortie : un tableau par processus et une ligne de totaux, en Mo et en %.
  - Refuse de démarrer si `preshowbeat.exe` tourne déjà (instance unique).

- [ ] **Step 1 :** écrire `tools/measure.ps1` à partir des essais du 2026-11-28 (mêmes mesures).
- [ ] **Step 2 :** `npm run build -w app/ui ; cargo build --release -p preshowbeat`, puis `powershell -File tools/measure.ps1 -Minimize -Label "départ J5"`. Expected : environ 340 Mo privés, 43–63 % de CPU, fermeture < 3 s, 0 processus résiduel. Vérifier qu'aucune ligne n'affiche de chemin.
- [ ] **Step 3 :** noter le résultat dans la note de vérification J5 (tableau « Mesures », ligne « départ »).
- [ ] **Step 4 : commit.** `tools: script de mesure mémoire et CPU`.

---

### Task 2 : options de WebView2

**Files:**
- Modify: `app/src-tauri/tauri.conf.json`
- Modify: `docs/notes/2026-11-28-j5-verification.md`

**Interfaces:**
- Produces : `app.windows[0].additionalBrowserArgs` = la chaîne des Global Constraints.

- [ ] **Step 1 :** ajouter le champ ; `cargo build --release -p preshowbeat`.
- [ ] **Step 2 :** `tools/measure.ps1 -Label "options WebView2"`. Expected : processus GPU sous 20 Mo, aucun processus `NetworkService` séparé, total privé sous 160 Mo (l'iframe est encore là).
- [ ] **Step 3 : vérification manuelle** (Review Focus 1) : l'app démarre, l'UI s'affiche, l'aperçu (encore en iframe) s'anime, un changement de réglage passe ; relancer 5 fois. Si une option pose problème, la retirer et noter son coût mesuré.
- [ ] **Step 4 :** noter la mesure. **Commit.** `perf(app): WebView2 sans GPU et JavaScript allégé`.

---

### Task 3 : module `scene.ts` partagé (`overlay/src`)

**Files:**
- Create: `overlay/src/scene.ts`, `overlay/src/scene.test.ts`
- Modify: `overlay/src/main.ts`, `overlay/src/logo.ts`, `overlay/src/render.ts`

**Interfaces:**
- Produces (`overlay/src/scene.ts`) :
  - `export class Scene { readonly state: ViewState; constructor(logoBase?: string) ; onMessage(msg: ServerMsg, nowMs: number): void ; setConnected(on: boolean): void ; step(dtMs: number): void ; draw(ctx: CanvasRenderingContext2D, nowMs: number): void }`.
  - `step` : `tick`, géométrie recalculée au changement de disposition, `logo.update(state.logoRev)`, particules (logique actuelle de `feedParticles`, déplacée telle quelle).
  - `draw` : appelle `draw()` de `render.ts` en coordonnées 1920×1080 ; la mise à l'échelle (`setTransform`) reste à l'appelant.
- Modifies : `LogoImage` prend `constructor(base = "")` et charge `${base}/user/logo?v=${rev}`.
- Modifies : `render.ts` exporte `resetCache()` (déjà présent) et l'utilise désormais à chaque changement de taille.
- Consumes : `applyMessage`, `initialState`, `tick` (`state.ts`), `geometry` (`layout.ts`), `Particles`, `draw`.

- [ ] **Step 1 : tests (`scene.test.ts`).**

```ts
test("un changement de disposition recalcule la géométrie", ...)   // settings layout "bottom" ⇒ step ⇒ scene.geometry().bars[1] === 1080
test("un drop déclenche une salve de particules", ...)             // message drop ⇒ step(16) ⇒ particules vivantes > 0
test("logoRev 0 ne charge rien", ...)                              // fetch espionné : aucun appel
test("l'image est chargée depuis l'adresse donnée", ...)           // new Scene("http://127.0.0.1:47800"), logo_rev 2 ⇒ fetch("http://127.0.0.1:47800/user/logo?v=2")
```

  (`Scene` expose `geometry(): Geometry` en lecture pour le test.)
- [ ] **Step 2 :** `npm test -w overlay` → FAIL (module absent).
- [ ] **Step 3 :** écrire `scene.ts`, puis réduire `overlay/src/main.ts` à : canevas, connexion, boucle `requestAnimationFrame` → `scene.step` + `scene.draw`. Retirer la branche `preview` de `main.ts` (l'UI ne charge plus cette page en aperçu ; la classe CSS `body.preview` et le paramètre restent sans effet nuisible).
- [ ] **Step 4 :** `npm test -w overlay`, `npm run build -w overlay` → vert. Vérification visuelle rapide de `/overlay` dans un navigateur (`psb-dev`) : identique à avant.
- [ ] **Step 5 : commit.** `refactor(overlay): scène partagée entre OBS et l'aperçu`.

---

### Task 4 : `/user/logo` lisible par l'UI (`psb-server`) et CSP

**Files:**
- Modify: `crates/psb-server/src/server.rs`, `crates/psb-server/tests/server.rs`, `app/src-tauri/tauri.conf.json`

**Interfaces:**
- Produces : `GET /user/logo` ajoute `Access-Control-Allow-Origin: <Origin>` et `Vary: Origin` **seulement** si l'en-tête `Origin` de la requête est exactement une des `ServerConfig::allowed_origins`. Sans `Origin` ou avec une autre origine : aucun en-tête CORS (réponse inchangée).
- Produces : la lecture de l'image passe par `tokio::task::spawn_blocking` (conception § 5.7).
- Produces : CSP de l'UI : `connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:* http://127.0.0.1:*` ; `img-src 'self' data: blob:` ; `frame-src` retiré.

- [ ] **Step 1 : tests (`tests/server.rs`).**

```rust
#[tokio::test] async fn logo_allows_configured_webview_origin() { /* allowed_origins ["http://tauri.localhost"], Origin identique ⇒ 200 + ACAO "http://tauri.localhost" */ }
#[tokio::test] async fn logo_has_no_cors_for_other_origins() { /* Origin "http://evil.example" ⇒ 200 sans ACAO ; sans Origin ⇒ sans ACAO */ }
#[tokio::test] async fn logo_still_checks_host() { /* Host "evil.com" ⇒ refus, comme avant */ }
```

- [ ] **Step 2 :** `cargo test -p psb-server --test server` → FAIL sur les deux premiers.
- [ ] **Step 3 :** implémenter ; mettre à jour la CSP.
- [ ] **Step 4 :** `cargo test -p psb-server` → vert.
- [ ] **Step 5 : commit.** `feat(server): image centrale lisible par l'UI de l'app`.

---

### Task 5 : aperçu dessiné dans l'UI (`app/ui`)

**Files:**
- Create: `app/ui/src/preview.ts`, `app/ui/src/preview.test.ts`
- Modify: `app/ui/index.html` (le `<iframe id="preview">` devient `<canvas id="preview">`), `app/ui/src/style.css` (damier sur `.frame`, canevas à 100 %), `app/ui/src/main.ts`

**Interfaces:**
- Produces (`app/ui/src/preview.ts`) :
  - `export const PREVIEW_FPS = 30;`
  - `export function canvasSize(cssWidth: number, cssHeight: number, dpr: number): { width: number; height: number; scale: number }` : taille du tampon = taille CSS × `dpr`, arrondie à l'entier ; `scale` = `width / 1920`. Taille nulle ⇒ `{1, 1, …}` (jamais 0).
  - `export function frameDue(lastMs: number, nowMs: number, fps: number): boolean` : vrai si au moins `1000 / fps − 1` ms se sont écoulées (tolérance d'une ms pour un écran à 60 Hz).
  - `export class Preview { constructor(canvas: HTMLCanvasElement, serverBase: string) ; onMessage(msg: ServerMsg, nowMs: number): void ; setConnected(on: boolean): void ; frame(nowMs: number): void ; resize(): void }` :
    - `frame` : ne dessine que si `frameDue` ; `scene.step(dt réel)` puis `setTransform(scale…)` et `scene.draw` ;
    - `resize` : relit la taille du cadre (`getBoundingClientRect`, `devicePixelRatio`), redimensionne le tampon si elle change, appelle `resetCache()`.
    - `resize` est appelé par un `ResizeObserver` sur le cadre et au changement de `devicePixelRatio`.
- Consumes : `Scene` (tâche 3) ; le WebSocket de l'UI (`startLive`) transmet chaque message à `live` **et** à `preview`.
- `main.ts` : la boucle de l'UI appelle `preview.frame(now)` ; l'adresse du serveur vient de `snap.overlay_url` (origine seule).

- [ ] **Step 1 : tests (`preview.test.ts`).**

```ts
test("le tampon suit la taille affichée et l'échelle de l'écran", ...)  // canvasSize(430, 242, 1.5) ⇒ {645, 363, 645/1920}
test("une taille nulle ne donne jamais un tampon vide", ...)            // canvasSize(0, 0, 1) ⇒ width 1, height 1
test("30 images par seconde sur un écran à 60 Hz", ...)                 // frameDue sur 60 instants espacés de 16,7 ms ⇒ 30 vrais (±1)
test("30 images par seconde sur un écran à 144 Hz", ...)                // espacés de 6,9 ms ⇒ 30 vrais (±1)
```

- [ ] **Step 2 :** `npm test -w app/ui` → FAIL.
- [ ] **Step 3 :** implémenter ; retirer l'iframe et `snap.overlay_url + "?preview=1"`.
- [ ] **Step 4 :** `npm test -w app/ui`, `npm run build -w app/ui`, build release ; vérification visuelle : aperçu animé, net, identique à OBS (deux dispositions, image, drop simulé via `psb-dev` ou musique), redimensionnement de la fenêtre.
- [ ] **Step 5 :** `tools/measure.ps1 -Label "aperçu intégré"` ; noter. Expected : environ 105 Mo privés.
- [ ] **Step 6 : commit.** `perf(ui): aperçu dessiné dans la page, sans iframe`.

---

### Task 6 : UI qui n'écrit que ce qui change (`app/ui`)

**Files:**
- Create: `app/ui/src/dom.ts`, `app/ui/src/dom.test.ts`
- Modify: `app/ui/src/main.ts` (`render()`)

**Interfaces:**
- Produces (`app/ui/src/dom.ts`) :
  - `export interface Writable { textContent: string | null; className: string; style: { setProperty(name: string, value: string): void } }`
  - `export class DomWriter { text(el: Writable, value: string): void ; cls(el: Writable, value: string): void ; style(el: Writable, prop: string, value: string): void }` : garde la dernière valeur écrite par élément et par propriété (`WeakMap`), et n'écrit que si elle change.
  - `export function quantize(v: number, steps: number): number` : arrondi à `1/steps` (jauges : `steps = 50`).
- `render()` passe toutes ses écritures par un `DomWriter` ; les éléments sont cherchés une seule fois au chargement (plus de `$()` dans la boucle).
- Une seule boucle (conception § 5.3) : `render()` et `preview.frame()` ne s'exécutent que lorsque `frameDue(…, PREVIEW_FPS)` est vrai.

- [ ] **Step 1 : tests (`dom.test.ts`)**, avec un faux élément qui compte les écritures :

```ts
test("une même valeur n'est écrite qu'une fois", ...)        // text(el, "a") ×3 ⇒ 1 écriture
test("une nouvelle valeur est écrite", ...)                  // "a" puis "b" ⇒ 2 écritures
test("chaque propriété de style est suivie à part", ...)     // style(el,"width","10%"), style(el,"opacity","1") ⇒ 2 ; répétés ⇒ toujours 2
test("quantize regroupe les variations invisibles", ...)     // quantize(0.501, 50) === quantize(0.509, 50)
```

- [ ] **Step 2 :** `npm test -w app/ui` → FAIL.
- [ ] **Step 3 :** implémenter ; brancher `render()`.
- [ ] **Step 4 :** `npm test -w app/ui`, build ; `tools/measure.ps1 -Label "UI sans écritures inutiles"`. Expected : CPU nettement sous les 29 % de l'UI seule mesurés en essai.
- [ ] **Step 5 : commit.** `perf(ui): seules les valeurs qui changent sont écrites`.

---

### Task 7 : pause quand la fenêtre est réduite

**Files:**
- Create: `app/src-tauri/src/window.rs`
- Modify: `app/src-tauri/src/main.rs`, `app/ui/src/api.ts`, `app/ui/src/main.ts`

**Interfaces:**
- Produces (`app/src-tauri/src/window.rs`) :
  - `pub const MINIMIZED_EVENT: &str = "psb://minimized";`
  - `#[derive(Default)] pub struct MinimizeTracker { last: Option<bool> }` avec `pub fn update(&mut self, minimized: bool) -> Option<bool>` : renvoie la valeur seulement quand elle change (et au premier appel).
- `main.rs` : `.on_window_event` sur la fenêtre `main` ; à chaque `WindowEvent::Resized`, lire `window.is_minimized()`, passer par le `MinimizeTracker` (dans un `Mutex`), et émettre `MINIMIZED_EVENT` avec un `bool`. **À vérifier** sur la vraie fenêtre : si `Resized` ne part pas à la réduction, sonder `is_minimized()` toutes les 500 ms depuis un fil de l'app (Ruling à consigner).
- Produces (`api.ts`) : `export function onMinimized(cb: (minimized: boolean) => void): Promise<() => void>`.
- `main.ts` : `onMinimized` et `visibilitychange` appellent la même paire `pauseLive()` / `resumeLive()` (l'actuel `stopLive` / `startLive`).

- [ ] **Step 1 : tests Rust (module `window.rs`).**

```rust
#[test] fn first_state_is_reported() { /* update(false) ⇒ Some(false) */ }
#[test] fn repeats_are_silent() { /* update(true) ⇒ Some(true) ; update(true) ⇒ None */ }
#[test] fn changes_are_reported() { /* true ⇒ false ⇒ Some(false) */ }
```

- [ ] **Step 2 :** `cargo test -p preshowbeat` → FAIL (module absent).
- [ ] **Step 3 :** implémenter (Rust et UI).
- [ ] **Step 4 :** `cargo test -p preshowbeat`, build ; `tools/measure.ps1 -Minimize -Label "pause réduite"`. Expected : CPU fenêtre réduite ≤ 3 % ; OBS continue de s'animer pendant ce temps (vérification à l'œil).
- [ ] **Step 5 : commit.** `perf(app): UI et aperçu en pause quand la fenêtre est réduite`.
- [ ] **Step 6 : point de revue** (voir plus haut) : mesure complète ; arrêt et compte rendu à l'auteur si une cible est manquée.

---

### Task 8 : journal dans un fichier

**Files:**
- Create: `app/src-tauri/src/journal.rs`
- Modify: `app/src-tauri/Cargo.toml`, `app/src-tauri/src/main.rs`, `app/src-tauri/src/notice.rs`, `app/src-tauri/src/commands.rs`, `crates/psb-server/src/server.rs` (ligne de journal sur drop), `app/ui/index.html`, `app/ui/src/api.ts`, `app/ui/src/main.ts`

**Interfaces:**
- Produces (`journal.rs`) :
  - `pub const LOG_NAME: &str = "preshowbeat.log"; pub const KEEP: usize = 3; pub const CAP_BYTES: u64 = 2 * 1024 * 1024;`
  - `pub fn rotate(dir: &Path) -> io::Result<()>` : `.1.log` → `.2.log`, `.log` → `.1.log` (le plus ancien est remplacé). Dossier créé s'il manque.
  - `pub struct CappedWriter<W: Write> { … }` avec `pub fn new(inner: W, cap: u64) -> Self` ; `impl Write` : au-delà de `cap` octets, écrit une seule fois `"… journal plafonné (2 Mo), lignes suivantes ignorées\n"` puis ignore tout, sans erreur.
  - `pub fn init(dir: &Path) -> bool` : rotation, ouverture, abonné `tracing_subscriber::fmt` écrivant dans un `Mutex<CappedWriter<File>>` (sans couleurs, horodatage, niveau, cible), filtre `info` ou `PRESHOWBEAT_LOG`. Vrai si le journal est actif. **Toute erreur ⇒ `false` et l'app continue sans journal.**
  - `pub fn log_notice(n: &Notice)` : une ligne par notice ; `Notice::TrackChanged` écrit « changement de morceau » **sans** titre ni artiste.
- `main.rs` : `journal::init(app_log_dir)` au tout début de `setup` ; ligne de démarrage : version de l'app, version de Windows (numéro de build), capture par application prise en charge, port effectif ou erreur de démarrage du serveur. Ligne d'arrêt avec sa durée (tâche 9).
- `psb-server` : `publish_frame` écrit `tracing::info!` à chaque drop (instant, intensité).
- Commande `open_log_dir` : `std::process::Command::new("explorer.exe").arg(dir)` ; erreur ⇒ message dans l'UI, sans chemin. Bouton « Ouvrir le dossier des journaux » dans l'UI (bas de la colonne de droite, discret).
- `Cargo.toml` : dépendances des Global Constraints.

- [ ] **Step 1 : tests (module `journal.rs`, dossier temporaire sous `std::env::temp_dir()`).**

```rust
#[test] fn rotation_keeps_three_files() { /* 4 lancements simulés (écrire puis rotate) ⇒ .log, .1.log, .2.log seulement ; .2 = 2e plus récent… */ }
#[test] fn rotation_creates_missing_dir() { /* dossier absent ⇒ Ok, dossier créé */ }
#[test] fn capped_writer_stops_with_one_marker() { /* cap 100, écrire 300 octets en 10 fois ⇒ ≤ 100 + marqueur, marqueur présent une seule fois, write renvoie Ok */ }
#[test] fn init_on_unwritable_dir_returns_false() { /* « dossier » qui est un fichier ⇒ false, pas de panique */ }
#[test] fn track_change_is_logged_without_title() { /* rendu texte de log_notice(TrackChanged{title:"Secret",artist:"Moi"}) ne contient ni "Secret" ni "Moi" */ }
```

  (`log_notice` s'appuie sur une fonction pure `notice_line(&Notice) -> String`, celle que le test vérifie.)
- [ ] **Step 2 :** `cargo test -p preshowbeat` → FAIL.
- [ ] **Step 3 :** implémenter ; brancher `on_notice`, démarrage, bouton.
- [ ] **Step 4 :** `cargo test -p preshowbeat`, `cargo clippy …`, build ; lancer l'app, vérifier le contenu du journal (aucun chemin, aucun titre), le bouton, la rotation après 4 lancements.
- [ ] **Step 5 : commit.** `feat(app): journal dans un fichier, avec rotation`.

---

### Task 9 : fermeture rapide garantie

**Files:**
- Modify: `app/src-tauri/src/main.rs` ; selon la cause : `crates/psb-control/src/worker.rs`, `crates/psb-control/src/controller.rs`, `crates/psb-engine/src/*.rs`
- Test: `crates/psb-control/tests/*.rs` ou `crates/psb-engine/tests/*.rs` selon la cause

**Interfaces:**
- Produces : `shutdown()` écrit dans le journal la durée de chaque étape (commandes, capture, réglages, serveur) et la durée totale.
- Produces : arrêt borné : le processus se termine en moins de 3 s après la fermeture de la fenêtre, même si une étape bloque (étape abandonnée et signalée dans le journal ; les réglages sont écrits en premier).

- [ ] **Step 1 : chercher la cause** (superpowers:systematic-debugging) : 20 fermetures avec `tools/measure.ps1`, dont avec OBS connecté et en plein décompte ; lire les durées d'étape du journal (tâche 8). Consigner la cause trouvée.
- [ ] **Step 2 : test** qui reproduit l'étape lente (par exemple un moteur dont l'arrêt bloque, avec les doublures existantes de `psb-control`) et vérifie que l'arrêt rend la main dans le délai. → FAIL.
- [ ] **Step 3 :** corriger la cause ; ajouter la borne.
- [ ] **Step 4 :** tests verts ; 20 fermetures : toutes < 3 s, 0 processus résiduel.
- [ ] **Step 5 : commit.** `fix(app): fermeture bornée à 3 s`.
- [ ] **Step 6 : point de revue** : démonstration de l'auteur (aperçu, OBS, fenêtre réduite, fermeture).

---

### Task 10 : mineurs de robustesse

**Files:**
- Modify: `crates/psb-control/src/persist.rs`, `crates/psb-control/src/logo.rs`, `crates/psb-control/src/controller.rs`, `tools/psb-replay/src/beats.rs`
- Test: `crates/psb-control/tests/controller.rs`, `crates/psb-control/tests/persist.rs` (ou fichier existant), `tools/psb-replay/src/beats.rs` (tests du module)

**Interfaces:**
- `FileStore::save` et `FileLogo::put` : fichier temporaire écrit, `sync_all()`, puis renommé.
- `Persisted` gagne `#[serde(default)] pub logo_seq: u32`. `set_logo` : `logo_seq` augmente de 1 (en sautant 0) et `logo_rev = logo_seq`. `clear_logo` : `logo_rev = 0`, `logo_seq` inchangé. Ancien fichier sans `logo_seq` : départ à `logo_rev` lu.
- `Controller` garde la dernière liste renvoyée par `list_sources()` ; `label_for` la consulte d'abord et n'énumère que si la source n'y est pas.
- `beats.rs` : écarts calculés avec `saturating_sub`.

- [ ] **Step 1 : tests.**

```rust
#[test] fn logo_rev_never_reuses_a_value() { /* set (1), clear (0), set ⇒ 2, pas 1 ; persistance relue ⇒ set suivant 3 */ }
#[test] fn old_file_without_logo_seq_continues_from_rev() { /* JSON avec logo_rev 4, sans logo_seq ⇒ set ⇒ 5 */ }
#[test] fn label_for_uses_known_sources() { /* plateforme doublure qui compte les énumérations : list_sources puis select_source ⇒ 1 seule énumération */ }
#[test] fn beat_report_tolerates_time_going_back() { /* trames dont t_ms recule ⇒ pas de panique, écart ≥ 0 */ }
```

- [ ] **Step 2 :** `cargo test -p psb-control -p psb-replay` → FAIL.
- [ ] **Step 3 :** implémenter (`sync_all` sans test dédié : vérifié par lecture et par les tests de persistance existants).
- [ ] **Step 4 :** tests verts.
- [ ] **Step 5 : commit.** `fix(control): révision d'image monotone, écritures sûres, libellé sans ré-énumération`.

---

### Task 11 : vérification J5, spec et notes

**Files:**
- Modify: `docs/notes/2026-11-28-j5-verification.md`, `docs/specs/2026-11-27-preshowbeat-design.md` (§ 7.1, § 9, § 10), `docs/notes/2026-11-27-etat-et-suite.md`

- [ ] **Step 1 :** suite complète : `npm ci`, `npm test` (overlay, UI), deux builds Vite, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Tout vert.
- [ ] **Step 2 :** mesures finales avec `tools/measure.ps1 -Minimize`, sans musique puis avec musique, 3 fois chacune. Expected : ≤ 110 Mo privés fenêtre ouverte, CPU ≤ 10 % ouverte avec musique, ≤ 3 % réduite, Rust < 2 %, fermeture < 3 s, 0 résiduel. Noter aussi la plage de travail privée (objectif affiché < 80 Mo).
- [ ] **Step 3 :** liste de contrôle manuelle (conception § 5.8), avec ce qui demande l'auteur clairement signalé ; ré-attache vérifiée (état « Capture active » revenu seul).
- [ ] **Step 4 :** mettre à jour le spec principal (§ 7.1 CORS de `/user/logo`, § 9 cibles et aperçu dans la page, § 10 fenêtre réduite) et la note d'état.
- [ ] **Step 5 : commit.** `docs: vérification J5 et état du projet`.
