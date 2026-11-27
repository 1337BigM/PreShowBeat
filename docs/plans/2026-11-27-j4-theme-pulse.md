# PreShowBeat — Plan 4 : J4 (thème « Pulse »)

**Goal:** Remplacer l'overlay minimal de J2 par le rendu final de la scène d'intro, avec :
- deux dispositions : barres en cercle autour d'une image, ou barres en bas ;
- particules et effets de drop ;
- texte et compte à rebours synchronisé ;
- mode repos ;
- calage des beats.

**Architecture:**
- Réglages visuels : de nouveaux champs dans `psb-core`, relayés tels quels à l'overlay.
- Compte à rebours : une petite machine à états pure dans `psb-server`, diffusée par un nouveau message `countdown` et reprise dans `hello`.
- Image centrale :
  - réduite à 512×512 dans l'UI ;
  - recopiée par `psb-control` dans le dossier de configuration ;
  - servie par `/user/logo` à travers une source injectée, sur le modèle de `AssetSource`.
- Overlay : tout en Canvas 2D, avec une géométrie pure (`layout.ts`), un état pur (`state.ts`) et un rendu en couches.

**Tech Stack:** Rust (crates du dépôt, Tauri 2), TypeScript + Vite, tests via `node --test`.

**Spec:**
- À lire en premier : `docs/specs/2026-11-27-j4-theme-pulse-design.md` (conception J4, validée).
- Spec principal : `docs/specs/2026-11-27-preshowbeat-design.md` (§ 7, § 8, § 14).
- Constat sur les beats : `docs/notes/2026-11-27-j2b-calage.md`.

**Hors périmètre :**
- Réduction de la mémoire de WebView2 (J5, décision de l'auteur).
- Faux drop après un breakdown persistant (J5).
- Forme ou style des barres, taille ou position du cercle (après la V1).
- Points mineurs des revues précédentes.

## Dépendances

Aucune nouvelle dépendance (Rust ou npm).

## Global Constraints

- **Commits :**
  - messages courts en français, **sans ligne d'attribution** ;
  - aucune mention d'IA dans les commits ni dans les docs ;
  - ne jamais créer ni modifier `README*` ni `LICENSE*` ;
  - aucun `git push` sans accord explicite.
- **Confidentialité :** aucun chemin du profil Windows dans les fichiers suivis, les logs, les messages montrés à l'UI ou les sorties. Le chemin du dossier de configuration n'est jamais affiché.
- `psb-core` reste sans dépendance OS, réseau ou UI. `psb-control` ne dépend ni de Tauri ni du DOM.
- **Protocole JSON v1**, uniquement par ajouts :
  - message `countdown` ;
  - champ `countdown` dans `hello`.
  - `PROTOCOL_VERSION` reste à 1.
- **Serveur :**
  - lié uniquement à `127.0.0.1` ;
  - Host vérifié sur **toutes** les routes, `/user/logo` comprise.
- **Overlay :**
  - Canvas 2D uniquement, aucune police téléchargée ;
  - aucune allocation dans la boucle d'animation (réserves fixes, sprites précalculés) ;
  - pas de `shadowBlur` ni de `filter` par image.
- **Mémoire :** l'aperçu de l'app (`?preview=1`) dessine dans un tampon de 960×540 ; OBS reste en 1920×1080.
- **Avant `cargo test --workspace` :** lancer `npm run build -w overlay` **et** `npm run build -w app/ui`.
- **Branche de travail :** `j4`, créée depuis `main`.
- **Valeurs fixées par la conception (§ 5.1) :**

  | Champ | Défaut | Règle |
  |---|---|---|
  | `layout` | `circle` | |
  | `title_text` | `"Starting Soon"` | ≤ 60 caractères |
  | `end_text` | `"On y va !"` | ≤ 40 caractères |
  | `countdown_secs` | 120 | entre 10 et 3600 |
  | `idle_mode` | `ambient` | |
  | `logo_rev` | 0 | |

  - Image : 512×512, PNG, 2 Mo au plus.

## Review Focus

1. **Image choisie peu commode** : photo de 6000×4000 et 20 Mo, image panoramique, PNG transparent, fichier qui n'est pas une image. On attend un recadrage carré centré, au plus 2 Mo envoyés, et un refus clair sans plantage → tests en tâches 4 et 8.
2. **OBS charge la page en plein compte à rebours ou après sa fin**, ou « Lancer » est cliqué deux fois. Le `hello` donne le temps restant juste, et une relance repart de la durée complète → tests en tâche 2.
3. **Texte saisi atypique** : titre vide, texte très long, emoji ou accents (troncature par caractère, sans panique en milieu de caractère UTF-8), retours à la ligne collés → tests en tâche 1.
4. **Fichier de réglages de J3**, sans les nouveaux champs ou avec une disposition inconnue. Les valeurs par défaut s'appliquent et les couleurs existantes sont gardées → tests en tâche 1.
5. **Image supprimée du disque pendant que l'app était fermée** (`logo_rev > 0` sans fichier). `logo_rev` repasse à 0 et l'overlay affiche le disque en dégradé, sans erreur → tests en tâches 3 et 4.

## Points de revue

- **Après la tâche 5** : revue de tout le côté Rust (réglages, compte à rebours, `/user/logo`, contrôleur, commandes).
- **Après la tâche 8** : démonstration par l'auteur dans OBS, avant le calage des beats.
- **Fin de branche** : revue de toute la branche, corrections, puis fusion dans `main` (avance rapide) sur accord.

---

### Task 1 : réglages visuels de J4 (`psb-core`) et miroir TypeScript

**Files:**
- Modify: `crates/psb-core/src/settings.rs`, `crates/psb-core/src/lib.rs`, `crates/psb-core/tests/settings.rs`, `overlay/src/protocol.ts`

**Interfaces:**
- Produces (`psb_core`) :
  - `Layout` :
    - `#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)] #[serde(rename_all = "lowercase")] pub enum Layout { #[default] Circle, Bottom }` ;
    - une valeur inconnue dans le JSON donne `Circle`, via un `deserialize_with` tolérant ; même règle pour `IdleMode`.
  - `pub enum IdleMode { #[default] Ambient, Transparent }`, mêmes dérivations.
  - `VisualSettings` gagne `layout: Layout`, `title_text: String`, `end_text: String`, `countdown_secs: u32`, `idle_mode: IdleMode` et `logo_rev: u32`, avec les défauts des Global Constraints.
  - `pub const MAX_TITLE_CHARS: usize = 60; pub const MAX_END_CHARS: usize = 40; pub const COUNTDOWN_SECS: RangeInclusive<u32> = 10..=3600;`
  - `pub fn clean_text(s: &str, max_chars: usize) -> String` :
    - remplace chaque caractère de contrôle (`char::is_control`) par une espace ;
    - réduit les espaces en tête et en fin ;
    - tronque à `max_chars` caractères (pas en octets).
  - `validated()` applique `clean_text` aux deux textes et borne `countdown_secs` à `COUNTDOWN_SECS`.
  - `VisualPatch` gagne `layout: Option<Layout>`, `title_text: Option<String>`, `end_text: Option<String>`, `countdown_secs: Option<u32>`, `idle_mode: Option<IdleMode>`. **Pas** de `logo_rev` : seule l'app le pose.
  - `pub fn with_logo_rev(&self, rev: u32) -> Settings`.
- Produces (`overlay/src/protocol.ts`) : `VisualSettings` miroir des nouveaux champs ; `export type Layout = "circle" | "bottom"`, `export type IdleMode = "ambient" | "transparent"`.

- [ ] **Step 1 : écrire les tests (`crates/psb-core/tests/settings.rs`).**

```rust
#[test] fn j3_file_gets_j4_defaults() { /* {"visual":{"primary_color":"#112233"}} ⇒ primary gardé, layout Circle, title "Starting Soon", end "On y va !", countdown 120, idle Ambient, logo_rev 0 */ }
#[test] fn unknown_layout_and_idle_fall_back() { /* "layout":"spirale","idle_mode":"x" ⇒ Circle, Ambient ; les autres champs du même objet sont lus */ }
#[test] fn clean_text_truncates_by_chars() { /* clean_text("é".repeat(70), 60).chars().count() == 60 ; "🎵".repeat(50) à 40 ⇒ 40 emoji, aucune panique */ }
#[test] fn clean_text_replaces_controls_and_trims() { /* "  Live\nsoon\t " ⇒ "Live soon" */ }
#[test] fn empty_title_is_kept_empty() { /* patch title_text "" ⇒ "" (l'auteur peut vouloir aucun texte) */ }
#[test] fn countdown_is_clamped() { /* 3 ⇒ 10 ; 99999 ⇒ 3600 */ }
#[test] fn patch_cannot_set_logo_rev() { /* {"visual":{"logo_rev":5}} en SettingsPatch ⇒ logo_rev inchangé */ }
#[test] fn with_logo_rev_sets_only_rev() { /* with_logo_rev(3) ⇒ logo_rev 3, le reste égal */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test settings` → FAIL (champs absents).
- [ ] **Step 3 : implémenter** dans `settings.rs`, réexporter `Layout`, `IdleMode`, `clean_text` et les constantes dans `lib.rs`, puis mettre à jour `protocol.ts`.
- [ ] **Step 4 : run.** `cargo test -p psb-core`, `npm run build -w overlay` → vert.
- [ ] **Step 5 : commit.** `feat(core): réglages visuels du thème Pulse`.

---

### Task 2 : compte à rebours (`psb-server`)

**Files:**
- Create: `crates/psb-server/src/countdown.rs`
- Modify: `crates/psb-server/src/{lib.rs, protocol.rs, server.rs}`, `crates/psb-server/tests/{protocol.rs, server.rs}`, `overlay/src/protocol.ts`

**Interfaces:**
- Consumes : rien des autres tâches.
- Produces (`psb_server::countdown`, pur, aucune horloge) :
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum Countdown { #[default] Idle, Running { total_ms: u64, started_at_ms: u64 } }`.
  - `pub fn start(total_ms: u64, now_ms: u64) -> Countdown`.
  - `pub fn view(&self, now_ms: u64) -> CountdownView`.
    - `Running` et `now_ms ≥ started_at_ms + total_ms` ⇒ `finished`, `remaining_ms` 0.
  - `#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)] pub struct CountdownView { pub state: CountdownState, pub remaining_ms: u64, pub total_ms: u64 }`.
  - `#[serde(rename_all = "lowercase")] pub enum CountdownState { Idle, Running, Finished }`.
- Produces (`psb_server::protocol`) :
  - `ServerMsg::Countdown(CountdownView)`, sérialisé `{"type":"countdown","state":…,"remaining_ms":…,"total_ms":…}` ;
  - `Hello` gagne `countdown: CountdownView`.
- Produces (`ServerHandle`) :
  - `pub fn start_countdown(&self, total_ms: u64)` : relance depuis la durée complète si un décompte est déjà en cours ;
  - `pub fn reset_countdown(&self)` ;
  - `pub fn countdown(&self) -> CountdownView`.
  - Les deux premières diffusent le message `countdown`.
  - L'horloge est un `Instant` pris au démarrage du serveur, dans `Shared` (`now_ms()`).
- Produces (`protocol.ts`) :
  - `export interface CountdownView { state: "idle" | "running" | "finished"; remaining_ms: number; total_ms: number }` ;
  - variante `{ type: "countdown" } & CountdownView` dans `ServerMsg` ;
  - `countdown` dans `hello`.

- [ ] **Step 1 : écrire les tests.**

```rust
// countdown.rs (tests unitaires)
#[test] fn running_view_counts_down() { /* start(120_000, 1_000).view(31_000) ⇒ Running, remaining 90_000, total 120_000 */ }
#[test] fn finishes_at_zero() { /* view(121_000) ⇒ Finished, remaining 0 ; view(500_000) idem */ }
#[test] fn idle_view() { /* Idle.view(x) ⇒ Idle, 0, 0 */ }
// tests/protocol.rs
#[test] fn countdown_message_shape() { /* JSON exact : {"type":"countdown","state":"running","remaining_ms":95000,"total_ms":120000} */ }
// tests/server.rs
#[tokio::test] async fn late_client_gets_countdown_in_hello() { /* start_countdown(120_000), puis connexion ⇒ hello.countdown.state == "running", 0 < remaining ≤ 120_000 */ }
#[tokio::test] async fn start_twice_restarts_full_duration() { /* start, attendre 50 ms, start ⇒ countdown().remaining_ms > 119_900 */ }
#[tokio::test] async fn countdown_changes_are_broadcast() { /* client connecté : start ⇒ message countdown running ; reset ⇒ countdown idle */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-server` → FAIL.
- [ ] **Step 3 : implémenter**, puis mettre à jour `protocol.ts`.
- [ ] **Step 4 : run.** `cargo test -p psb-server`, `npm run build -w overlay` → vert.
- [ ] **Step 5 : commit.** `feat(server): compte à rebours diffusé aux overlays`.

---

### Task 3 : route `/user/logo` (`psb-server`)

**Files:**
- Modify: `crates/psb-server/src/{assets.rs, lib.rs, server.rs}`, `crates/psb-server/tests/server.rs`

**Interfaces:**
- Produces :
  - `pub trait LogoSource: Send + Sync + 'static { fn get(&self) -> Option<Vec<u8>>; }`, octets PNG ;
  - `pub struct MemoryLogo(pub Mutex<Option<Vec<u8>>>)` (tests) ;
  - `ServerConfig` gagne `pub logo: Option<Arc<dyn LogoSource>>`, à `None` par défaut.
- Route `GET /user/logo` :
  - Host vérifié (couche `check_host` existante) ;
  - `200`, `Content-Type: image/png`, `Cache-Control: no-store` ;
  - `404` si pas de source ou pas d'image.
  - La chaîne de requête (`?v=3`) est ignorée.

- [ ] **Step 1 : écrire les tests (`tests/server.rs`).**

```rust
#[tokio::test] async fn logo_served_as_png_no_store() { /* MemoryLogo(Some(png)) ⇒ 200, image/png, no-store, octets identiques ; /user/logo?v=3 idem */ }
#[tokio::test] async fn logo_absent_is_404() { /* logo None, puis MemoryLogo(None) ⇒ 404 */ }
#[tokio::test] async fn logo_refuses_foreign_host() { /* Host: evil.com ⇒ 403 */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-server --test server` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test -p psb-server` → vert.
- [ ] **Step 5 : commit.** `feat(server): route /user/logo`.

---

### Task 4 : image et compte à rebours dans le contrôleur (`psb-control`)

**Files:**
- Create: `crates/psb-control/src/logo.rs`
- Modify: `crates/psb-control/src/{lib.rs, controller.rs}`, `crates/psb-control/tests/controller.rs`

**Interfaces:**
- Consumes :
  - `LogoSource` et `ServerConfig.logo` (tâche 3) ;
  - `ServerHandle::{start_countdown, reset_countdown}` (tâche 2) ;
  - `Settings::with_logo_rev` (tâche 1).
- Produces (`logo.rs`) :
  - `pub const MAX_LOGO_BYTES: usize = 2 * 1024 * 1024;`
  - `pub fn is_png(bytes: &[u8]) -> bool` : signature `89 50 4E 47 0D 0A 1A 0A`.
  - `pub trait LogoStore: psb_server::LogoSource { fn put(&self, png: &[u8]) -> io::Result<()>; fn remove(&self) -> io::Result<()>; fn exists(&self) -> bool; }`.
  - `pub struct FileLogo { dir: PathBuf }`, avec `FileLogo::new(dir)` :
    - fichier `logo.png` ;
    - écriture atomique (`logo.png.tmp` puis renommage) ;
    - `remove` sans erreur si le fichier est absent.
  - `pub struct MemoryLogoStore` (tests).
- Produces (`Controller`) :
  - `Controller::new` prend en plus `logo: Arc<dyn LogoStore>`. Au démarrage, `logo_rev > 0` sans fichier ⇒ réglages ramenés à `with_logo_rev(0)` et enregistrés.
  - `pub fn set_logo(&mut self, png: &[u8]) -> Result<Settings, ControlError>` :
    - refuse ce qui n'est pas un PNG ou dépasse `MAX_LOGO_BYTES` ;
    - écrit l'image, puis `logo_rev + 1` (avec `wrapping_add` ; 0 est sauté) ;
    - publie et enregistre les réglages.
  - `pub fn clear_logo(&mut self) -> Result<Settings, ControlError>` : supprime l'image et remet `logo_rev` à 0.
  - `pub fn start_countdown(&self)`, qui utilise `countdown_secs × 1000`, et `pub fn reset_countdown(&self)`.
  - `ControlError::InvalidLogo`, message `"image refusée : PNG de 2 Mo au plus attendu"`, et `ControlError::Logo(io::Error)`, message `"enregistrement de l'image impossible"`, sans chemin.

- [ ] **Step 1 : écrire les tests (`tests/controller.rs`).**

```rust
#[test] fn set_logo_bumps_rev_and_publishes() { /* PNG valide ⇒ logo_rev 1 puis 2 ; store.exists() ; réglages enregistrés */ }
#[test] fn set_logo_rejects_non_png_and_oversize() { /* b"GIF89a…" ⇒ InvalidLogo ; PNG de MAX_LOGO_BYTES + 1 ⇒ InvalidLogo ; logo_rev inchangé */ }
#[test] fn clear_logo_resets_rev() { /* après set ⇒ clear ⇒ logo_rev 0, !exists() */ }
#[test] fn missing_file_resets_rev_at_startup() { /* persisted logo_rev 4, store vide ⇒ snapshot().settings.visual.logo_rev == 0 */ }
#[test] fn countdown_uses_settings_duration() { /* countdown_secs 90 ⇒ start_countdown ⇒ server.countdown().total_ms == 90_000 */ }
// logo.rs (tests unitaires, dossier temporaire du test)
#[test] fn file_logo_put_remove_roundtrip() { /* put ⇒ get == octets ; remove ⇒ None ; remove à nouveau ⇒ Ok */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-control` → FAIL.
- [ ] **Step 3 : implémenter**, puis adapter les appels existants de `Controller::new` (tests, `app/src-tauri`) avec un `MemoryLogoStore` ou un `FileLogo`.
- [ ] **Step 4 : run.** `cargo test -p psb-control` → vert.
- [ ] **Step 5 : commit.** `feat(control): image centrale et compte à rebours`.

---

### Task 5 : commandes de l'app (`app/src-tauri`)

**Files:**
- Modify: `app/src-tauri/src/{commands.rs, main.rs}`, `app/ui/src/api.ts`

**Interfaces:**
- Consumes : tâche 4.
- Produces (commandes Tauri, via le fil du contrôleur comme les autres) :
  - `set_logo(request: tauri::ipc::Request<'_>) -> Result<Settings, String>` : corps brut (`InvokeBody::Raw`), sinon erreur `"image attendue"` ;
  - `clear_logo() -> Result<Settings, String>` ;
  - `start_countdown() -> Result<(), String>` ;
  - `reset_countdown() -> Result<(), String>`.
- `main.rs` :
  - un seul `Arc<FileLogo>` sur `app_config_dir`, passé à `ServerConfig.logo` et à `Controller::new` ;
  - les quatre commandes sont enregistrées dans `generate_handler!`.
- Produces (`api.ts`) :
  - `setLogo(png: Uint8Array): Promise<Settings>` (`invoke("set_logo", png)`) ;
  - `clearLogo()` ;
  - `startCountdown()` ;
  - `resetCountdown()`.

- [ ] **Step 1 : implémenter.**
- [ ] **Step 2 : run.** `npm run build -w overlay`, `npm run build -w app/ui`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` → vert.
- [ ] **Step 3 : commit.** `feat(app): commandes image et compte à rebours`.
- [ ] **Step 4 : point de revue** du côté Rust (tâches 1 à 5).

---

### Task 6 : géométrie et état de l'overlay (purs)

**Files:**
- Create: `overlay/src/layout.ts`, `overlay/src/layout.test.ts`
- Modify: `overlay/src/state.ts`, `overlay/src/state.test.ts`

**Interfaces:**
- Consumes : `protocol.ts` (tâches 1 et 2).
- Produces (`layout.ts`) :
  - `export interface Geometry { cx: number; cy: number; radius: number; bars: Float32Array /* par barre : x, y, angle, longueur max (4 × 128) */; titleY: number; countdownY: number }` ;
  - `export function geometry(layout: Layout, w: number, h: number): Geometry`.
  - Cercle :
    - centre `(w/2, h·0.45)`, rayon de base `h·0.16` ;
    - barre `i` (0–63) à l'angle `−π/2 + (i + 0.5)·π/64` sur le côté droit, et son miroir (symétrie verticale par rapport à `cx`) sur le côté gauche : les basses en haut, les aigus en bas ;
    - longueur maximale `h·0.14`.
  - Bas : la disposition de J2, avec le cercle au-dessus.
- Produces (`state.ts`) :
  - `ViewState` gagne `bass`, `energy`, `kick`, `shock` (0–1, part écoulée de l'onde), `shake`, `dropPower` (`intensity` du drop × `effect_intensity`), `idle: boolean`, `idleMode`, `layout`, `title`, `endText`, `logoRev`, `capture: CaptureState`.
  - `countdown: { state: "idle" | "running" | "finished"; endsAt: number; totalMs: number }`.
  - `applyMessage(s, msg, nowMs: number)` :
    - à la réception de `countdown` (ou du `countdown` de `hello`), `endsAt = nowMs + remaining_ms` ;
    - `drop` règle `flash`, `shock`, `shake` et `dropPower`.
  - `tick(s, dtMs)` :
    - `idle = !connected || capture !== "running"` ;
    - mêmes déclins exponentiels que J2 pour `kick` (beat), `flash`, `shake` ;
    - lissage de `bass` et d'`energy`.
  - `export function countdownText(s: ViewState, nowMs: number): string | null` :
    - `null` si le décompte est `idle` ;
    - `"mm:ss"` en cours, arrondi à la seconde supérieure ;
    - `endText` si fini ou si `nowMs ≥ endsAt`.
    - Indépendant du mode repos : un overlay déconnecté continue son décompte local (conception § 5.3). Seul le rendu `transparent` ne l'affiche pas.

- [ ] **Step 1 : écrire les tests.**

```ts
test("le cercle place 128 barres symétriques autour du centre") // geometry("circle",1920,1080) : bars.length === 512 ; la barre i et son miroir ont des x symétriques par rapport à cx
test("la disposition bas garde les barres sur le bord inférieur") // toutes les y === 1080
test("le compte à rebours reçu en cours de route vise la bonne fin") // applyMessage(countdown running remaining 95000, now 1000) ⇒ countdownText(s, 1000) === "01:35" ; à 96000 ⇒ endText
test("compte à rebours arrondi à la seconde supérieure") // remaining 59001 ⇒ "01:00"
test("un drop règle l'onde, le tremblement et le dosage") // drop intensity 0.5, effect_intensity 0.8 ⇒ dropPower 0.4, shock 0
test("capture arrêtée ou connexion perdue ⇒ mode repos") // status stopped ⇒ idle ; running + connecté ⇒ !idle
test("le décompte continue en mode repos") // countdown running puis connexion perdue ⇒ idle, countdownText(s, now) toujours "mm:ss"
test("hello sans champ countdown (app J3) ⇒ décompte idle") // aucune exception
```

- [ ] **Step 2 : run.** `npm test -w overlay` → FAIL.
- [ ] **Step 3 : implémenter.** Adapter l'appel de `applyMessage` dans `main.ts` (`performance.now()`).
- [ ] **Step 4 : run.** `npm test -w overlay`, `npm run build -w overlay` → vert.
- [ ] **Step 5 : commit.** `feat(overlay): géométrie des dispositions et état du thème Pulse`.

---

### Task 7 : rendu « Pulse » (particules, couches, image, repos, aperçu à demi-résolution)

**Files:**
- Create: `overlay/src/particles.ts`, `overlay/src/particles.test.ts`, `overlay/src/logo.ts`
- Modify: `overlay/src/render.ts`, `overlay/src/main.ts`

**Interfaces:**
- Consumes : `geometry`, `ViewState`, `countdownText` (tâche 6).
- Produces (`particles.ts`) :
  - `export const MAX_PARTICLES = 150` ;
  - `export class Particles { readonly x, y, vx, vy, life: Float32Array; count(): number; spawn(n: number, cx: number, cy: number, r: number, speed: number, rand: () => number): void; burst(n: number, …): void; step(dtMs: number, energy: number): void }`.
  - La réserve est fixe : `spawn` au-delà de la capacité recycle les plus anciennes, sans jamais agrandir les tableaux.
- Produces (`logo.ts`) : `export class LogoImage { update(rev: number): void; bitmap(): ImageBitmap | null }`.
  - Charge `/user/logo?v=<rev>` avec `fetch` puis `createImageBitmap`.
  - `rev 0` ou erreur ⇒ `null`, et libère l'ancien bitmap (`close()`).
- `render.ts`, `draw(ctx, s, geo, particles, logo, nowMs)`, couches dans l'ordre de la conception (§ 5.2).
  - Halo : sprite précalculé (`OffscreenCanvas` ou canvas hors DOM), régénéré seulement quand les couleurs changent.
  - Image découpée en rond (`arc` + `clip`) ; sans image, disque en dégradé.
  - Texte : `bold` + `"Segoe UI", system-ui, sans-serif`.
  - Mode repos :
    - `ambient` : barres en sinusoïdes lentes, cercle qui respire, texte et décompte visibles ;
    - `transparent` : `clearRect` seul.
- `main.ts` :
  - `?preview=1` : `canvas.width = 960`, `canvas.height = 540`, puis `ctx.setTransform(0.5, 0, 0, 0.5, 0, 0)` à chaque image ; la géométrie reste calculée en 1920×1080 ;
  - géométrie recalculée seulement au changement de `layout`.

- [ ] **Step 1 : écrire les tests (`particles.test.ts`).**

```ts
test("la réserve ne dépasse jamais MAX_PARTICLES") // 10 × spawn(50) ⇒ count() ≤ 150, x.length === 150
test("une particule meurt au bout de sa vie") // spawn(1), step jusqu'à life ≤ 0 ⇒ count() === 0
test("la vitesse suit l'énergie") // même graine : déplacement avec energy 1 > avec energy 0.1
```

- [ ] **Step 2 : run.** `npm test -w overlay` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `npm test -w overlay`, `npm run build -w overlay` → vert.
- [ ] **Step 5 : vérification visuelle rapide** avec `cargo run -p preshowbeat`, l'overlay ouvert dans un navigateur sur `http://127.0.0.1:47800/overlay` :
  - disposition « Cercle » par défaut ;
  - un drop ;
  - le repos à l'arrêt de la capture.
  - La disposition « Bas » se vérifie à la tâche 8, une fois le choix présent dans l'UI.
- [ ] **Step 6 : commit.** `feat(overlay): rendu du thème Pulse`.

---

### Task 8 : UI de contrôle (visuel, image, compte à rebours)

**Files:**
- Create: `app/ui/src/image.ts`, `app/ui/src/image.test.ts`
- Modify: `app/ui/index.html`, `app/ui/src/{main.ts, labels.ts, labels.test.ts, style.css}`

**Interfaces:**
- Consumes : `api.ts` (tâche 5), `protocol.ts` (tâches 1 et 2).
- Produces (`image.ts`) :
  - `export const LOGO_SIZE = 512` ;
  - `export function coverCrop(w: number, h: number): { sx: number; sy: number; side: number }`, carré centré pris sur le plus petit côté ;
  - `export async function toLogoPng(file: File): Promise<Uint8Array>` :
    - `createImageBitmap(file)`, puis dessin du carré sur un canvas de 512×512, puis `toBlob("image/png")` ;
    - le bitmap source est fermé aussitôt ;
    - un fichier illisible rejette avec `"image illisible"`.
- Produces (`labels.ts`) :
  - `textPatch(key: "title_text" | "end_text", v: string)`, `layoutPatch(v: Layout)`, `idlePatch(v: IdleMode)`, `countdownPatch(secs: number)` ;
  - `parseDuration("02:00") ⇒ 120`, `null` si invalide ; `formatDuration(120) ⇒ "02:00"` ;
  - `export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number): (...a: A) => void`.
- UI, sections de la conception (§ 5.5) :
  - champs texte et durée envoyés après 300 ms sans frappe ;
  - `<input type="file" accept="image/png,image/jpeg,image/webp" hidden>` derrière le bouton « Choisir » ;
  - échec ⇒ `notify(...)` ;
  - le texte de la ligne de compte à rebours suit les messages `countdown` du WebSocket.

- [ ] **Step 1 : écrire les tests.**

```ts
test("recadrage carré centré d'une photo paysage") // coverCrop(6000,4000) ⇒ { sx: 1000, sy: 0, side: 4000 }
test("recadrage d'une image portrait") // coverCrop(400,1000) ⇒ { sx: 0, sy: 300, side: 400 }
test("durée lue et écrite en mm:ss") // parseDuration("02:00") === 120 ; "2:5" ⇒ 125 ; "abc" ⇒ null ; formatDuration(3600) === "60:00"
test("debounce n'appelle qu'une fois après la pause") // 3 appels rapprochés, horloge simulée (mock.timers) ⇒ 1 appel avec le dernier argument
```

- [ ] **Step 2 : run.** `npm test -w app/ui` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `npm test -w app/ui`, `npm run build -w app/ui`, `cargo test --workspace` → vert.
- [ ] **Step 5 : commit.** `feat(ui): réglages du thème Pulse, image et compte à rebours`.
- [ ] **Step 6 : démonstration par l'auteur** (`cargo run -p preshowbeat`, OBS) : les deux dispositions, une photo, un drop, le compte à rebours dans l'aperçu et OBS en même temps, OBS rechargé en plein décompte, le mode repos.

---

### Task 9 : calage des beats

**Files:**
- Create: `tools/psb-replay/src/beats.rs`
- Modify: `tools/psb-replay/src/main.rs`, `crates/psb-core/src/beat.rs`, `crates/psb-core/tests/beat.rs`

**Interfaces:**
- Produces (`beats.rs`, pur) :
  - `pub struct BeatReport { pub onsets: usize, pub longest_gap_ms: u64 }` ;
  - `pub fn beat_report(frames: &[AnalysisFrame], windows: &[(u64, u64)]) -> BeatReport`.
    - Un onset est une trame où `beat == 1.0`.
    - `longest_gap_ms` est le plus long écart entre deux onsets, ou entre un bord de fenêtre et un onset, à l'intérieur des fenêtres.
- `psb-replay --beats` (exige `--expect`) : pour chaque trace et chaque sensibilité (0,2, 0,5, 0,8), il affiche les onsets et le plus long silence dans les fenêtres `[drop, drop + 20 s]` des drops `major`.
- `beat.rs` : ajustement libre (seuil plancher selon `k`, bande, période réfractaire), dans les limites des critères ci-dessous. La signature `process(&mut self, raw, layout, k: f32) -> BeatOut` reste inchangée.

- [ ] **Step 1 : écrire les tests.**

```rust
// beats.rs
#[test] fn gap_counts_window_edges() { /* fenêtre (0, 10_000), onsets à 2_000 et 3_000 ⇒ longest_gap 7_000, onsets 2 */ }
// crates/psb-core/tests/beat.rs
#[test] fn sensitivity_increases_onsets() { /* kick synthétique à 128 BPM noyé sous un fond musical (support existant) : onsets(k de s=0.2) ≤ onsets(s=0.5) ≤ onsets(s=0.8), et s=0.8 > s=0.2 */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test beat`, `cargo test -p psb-replay` → FAIL.
- [ ] **Step 3 : implémenter le rapport**, puis le relever avant tout réglage :
  `cargo run -p psb-replay -- traces/*.psbtrace --expect crates/psb-core/tests/reference-tracks.toml --beats`.
- [ ] **Step 4 : ajuster `beat.rs`** jusqu'à ce que :
  - à la sensibilité 0,5, aucun silence de plus de 2 000 ms dans les fenêtres, sur les quatre traces ;
  - le nombre d'onsets augmente de 0,2 à 0,8.
- [ ] **Step 5 : run.**
  - `cargo test --workspace` → vert ;
  - `cargo run -p psb-replay -- traces/*.psbtrace --expect crates/psb-core/tests/reference-tracks.toml` : les drops attendus doivent rester inchangés.
- [ ] **Step 6 : vérification par l'auteur.** Le cercle donne un coup sur les kicks, et le curseur « Sensibilité » se voit.
- [ ] **Step 7 : commit.** `feat(core): calage du détecteur de beats`, avec les rapports avant et après résumés dans le message.

---

### Task 10 : vérification J4 et notes

**Files:**
- Create: `docs/notes/2026-11-27-j4-verification.md`
- Modify: `docs/notes/2026-11-27-etat-et-suite.md`

- [ ] **Step 1 : vérifications complètes.**
  - `npm ci`, les deux builds, `npm test` (overlay et UI) ;
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` ;
  - tout doit être vert.
- [ ] **Step 2 : mesure mémoire** avec `cargo build -p preshowbeat --release`, fenêtre ouverte, capture active, aperçu affiché, selon la méthode de la note J3.
  - Critère : mémoire privée totale **≤ 272 Mo**.
  - Noter aussi le CPU de la Source Navigateur OBS.
- [ ] **Step 3 : rédiger la note J4.**
  - Contenu : démo, mesures, rapports de beats, écarts.
  - Mettre à jour la note d'état : J4 fait, suite = J5.
- [ ] **Step 4 : contrôle de confidentialité.** `git grep -i "$(whoami)"` ne doit rien renvoyer.
- [ ] **Step 5 : commit.** `docs: vérification J4 et état du projet`.
- [ ] **Step 6 : revue de fin de branche**, corrections, puis fusion dans `main` sur accord. Push uniquement sur accord.
