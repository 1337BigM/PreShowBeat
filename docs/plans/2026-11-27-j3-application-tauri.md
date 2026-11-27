# PreShowBeat — Plan 3 : J3 (application Tauri)

**Goal:** Remplacer `psb-dev` par une vraie application Windows sans console : fenêtre de contrôle (source, curseurs, aperçu, statut, URL OBS), réglages persistés, une seule instance, fermeture qui libère tout.

**Architecture:** `psb-engine` et `psb-server` sont réutilisés ; ils reçoivent seulement les corrections ouvertes en fin de J2. Une nouvelle crate `psb-control` porte l'orchestration de l'app : choix de source, changement de source à chaud, réglages, persistance, arrêt. Elle se teste sans Tauri, avec les doublures du moteur. `app/src-tauri` n'est qu'une couche mince : commandes, cycle de vie, plugin d'instance unique. `app/ui` est l'UI de contrôle en TypeScript sans framework. Elle lit trames et statut par le même WebSocket que l'overlay (spec § 7.3) et agit via `invoke`.

**Tech Stack:** Rust (Tauri 2, `tauri-plugin-single-instance` 2, crates du dépôt) ; UI en TypeScript + Vite, tests via `node --test`.

**Spec:** `docs/specs/2026-11-27-preshowbeat-design.md` (§ 3, 5, 7, 9, 10, 11, 14). Lire aussi `docs/notes/2026-11-27-etat-et-suite.md` § 3 (points ouverts) et `docs/notes/2026-11-27-j2b-calage.md`.

**Hors périmètre** (plans suivants) :
- J4 : thème « Pulse », texte, logo et route `/user/logo`, compte à rebours, mode repos animé, calage des beats avec le visuel.
- J5 : logs fichier (`tracing-appender`), mesures CPU/RAM, repli Windows 10 vérifié sur une vraie machine.
- J6 : installeur NSIS et `release.yml`.
- Détecteur : breakdown persistant après un retour des basses non confirmé.
- Points mineurs de la première revue : `media_session_matches` en « contient », allocation par bloc, `Running` jamais émis après `Reattached`, `*.test.ts` hors `tsc`.

**Écarts au spec à confirmer :**
1. Nouvelle crate `psb-control` (spec § 11 : orchestration dans `src-tauri`). Même raison que `psb-engine` : logique testable sans compiler Tauri.
2. Copie de l'URL par `navigator.clipboard` au lieu de `tauri-plugin-clipboard-manager` : une dépendance de moins. `http://tauri.localhost` est un contexte sécurisé pour Chromium. Si la vérification manuelle échoue, le plugin sera proposé.
3. `app.withGlobalTauri` (objet `window.__TAURI__`) au lieu du paquet npm `@tauri-apps/api` : une dépendance de moins, avec un petit module typé `api.ts`.
4. Le statut du protocole gagne un champ `capture` (`stopped | starting | running | lost`). Ajout compatible, le protocole reste en v1 ; `capturing` est conservé.
5. « Dernière source si elle est active » (§ 9) est lu « si elle figure dans la liste des sources », même muette. La ré-attache gère ensuite son absence.
6. Pas encore de logs (J5) : les avertissements du moteur et les changements de morceau s'affichent dans une ligne de notification de l'UI.

## Dépendances à valider

| Où | Dépendance | Raison |
|---|---|---|
| `app/src-tauri` | `tauri` 2 | Fenêtre WebView2, commandes, cycle de vie (spec § 5) |
| `app/src-tauri` (build) | `tauri-build` 2 | Génération du contexte et des ressources Windows (icône, manifeste) |
| `app/src-tauri` | `tauri-plugin-single-instance` 2 | Second lancement : la fenêtre existante passe au premier plan, sans conflit de port (spec § 9) |
| `app/ui` (dev) | `@tauri-apps/cli` 2 | Génération des icônes (`tauri icon`), puis bundle NSIS en J6 |
| `app/ui` (dev) | `vite`, `typescript` | Déjà utilisés par l'overlay, mêmes versions |

Aucune autre crate externe : `psb-control` n'utilise que `serde`, `serde_json`, `thiserror` et `tokio` en dev, déjà présents dans le dépôt. Versions exactes relevées à l'ajout et indiquées dans le message de commit.

## Global Constraints

- **Commits :** messages courts en français, **sans ligne d'attribution** ; aucune mention d'IA dans les commits ni dans les docs. Ne jamais créer ni modifier `README*` ni `LICENSE*`. Aucun `git push` sans accord explicite.
- **Confidentialité :** aucun chemin du profil Windows dans les fichiers suivis, les logs, les messages d'erreur montrés à l'UI ou les sorties. Le chemin du dossier de config n'est jamais affiché. Avant tout push : `git grep -i "$(whoami)"` → aucun résultat.
- **Dépendances :** uniquement celles du tableau ci-dessus.
- `psb-core` reste sans dépendance OS, réseau ou UI. `psb-engine` ne journalise plus rien : il remonte des événements. `psb-control` ne dépend ni de Tauri ni du DOM.
- Serveur lié **uniquement à `127.0.0.1`**, port 47800 puis 47801–47809. **Host** vérifié sur toutes les routes, **Origin** vérifié sur `/ws`, avant tout message client.
- Protocole JSON **v1** ; seul ajout : `status.capture`.
- Persistance : `settings.json` dans le dossier de config de l'app (`app_config_dir`), écriture regroupée **500 ms** après le dernier changement, écriture atomique (fichier temporaire puis renommage).
- Fenêtre unique d'environ **900×640**. Fermer la fenêtre = quitter (capture, serveur et WebView arrêtés). Une seule instance.
- La capture, l'analyse et le serveur ne dépendent pas de la fenêtre : réduite ou cachée, l'overlay OBS continue (anti-objectif § 2).
- `cargo test --workspace` compile l'app Tauri, qui exige `app/ui/dist` : lancer `npm run build -w overlay` **et** `npm run build -w app/ui` avant.
- Branche de travail : `j3`, créée depuis `main`.

## Review Focus

1. **Changement de source pendant la capture**, ou arrêt puis reprise : l'overlay OBS reçoit les trames du nouveau moteur sans pause. Le temps des trames repart de 0 ; le décimateur ne doit pas se figer. Le statut passe par `starting`, puis `running` ou `lost`, sans retour à l'ancien état → tests en tâches 2 et 6.
2. **Changements de source rapprochés** (clics répétés) : aucun interblocage entre le rappel du moteur et l'arrêt du moteur précédent, aucun événement de l'ancien moteur après le changement → test en tâche 6.
3. **Fichier de réglages absent, corrompu, d'une version future ou aux valeurs hors bornes** : l'app démarre avec des valeurs valides. Un fichier corrompu est mis de côté (`.bak`), et l'UI le signale → tests en tâche 5.
4. **Page web tierce** ouverte dans le navigateur de l'utilisateur, qui tente `ws://127.0.0.1:47800/ws`, ou attaque par rebinding DNS (Host étranger) : `403` avant tout échange → tests en tâche 3 et vérification manuelle en tâche 9.
5. **Fermeture de l'app** pendant une écriture différée des réglages, ou alors que la source est perdue : le dernier réglage est écrit, tout est joint, aucun processus ne reste → test en tâche 6 et vérification manuelle en tâche 9.

## Points de revue

- **Après la tâche 3** : revue des changements de `psb-engine` et `psb-server`, puis vérification que `psb-dev` fonctionne toujours (`--source Metrolist.exe`, overlay dans OBS).
- **Après la tâche 6** : revue de `psb-control` (verrous, ordre des statuts, persistance), avant toute ligne de Tauri.
- **Après la tâche 8** : démonstration de l'app par l'auteur, avant la CI et la note.
- **Fin de branche** : revue de toute la branche, corrections, puis fusion dans `main` (avance rapide) sur accord.

---

### Task 1 : `psb-engine`, événements au lieu de journaux et réglages non bloquants

**Files:**
- Modify: `crates/psb-engine/{Cargo.toml, src/lib.rs}`, `crates/psb-engine/tests/{engine.rs, support/fake.rs}`, `tools/psb-dev/src/main.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum EngineWarning { BlocksDropped { total: u64 }, Discontinuities { total: u64 }, MediaUnavailable(String), TraceInterrupted(String) }`
  - `EngineEvent` gagne `Warning(EngineWarning)`.
  - `EngineHandle::set_settings(&self, s: AnalysisSettings)` ne bloque plus jamais.
- Fonctionnement :
  - Le canal non borné des statuts devient un canal de contrôle : `enum Control { Status(CaptureStatus), Warning(EngineWarning), Settings(AnalysisSettings) }`. La file bornée ne porte plus que `Samples`, `Media` et `Stop`.
  - `BlocksDropped` et `Discontinuities` sont émis quand le total est une puissance de deux, comme les journaux actuels.
  - `MediaUnavailable` est posté dans le canal de contrôle quand `subscribe` échoue dans `start`.
  - `TraceInterrupted` est émis une seule fois ; `stop()` renvoie toujours `Err(Io)` dans ce cas.
  - La dépendance `tracing` est retirée de `psb-engine`.
- Support de test : `FakeBackend::starting_with(status: CaptureStatus) -> Self` remplace le `Running` initial ; `FakeBackend::stopped(&self) -> Arc<AtomicBool>` permet d'observer l'arrêt.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn set_settings_never_blocks_with_a_full_queue() {
    // on_event bloque sur la 1re Frame (canal de libération) ; capture unpaced ⇒ file pleine
    // 1000 set_settings depuis un autre thread se terminent en < 1 s ; libération ; stop() Ok
}
#[test] fn queue_overflow_is_reported_as_events() {
    // même montage ; après libération : Warning(BlocksDropped{total}) avec total = 1, 2, 4… strictement croissants
    // et le dernier total ≤ dropped_blocks()
}
#[test] fn discontinuities_are_reported_as_events() {
    // FakeBackend.then(5, Running) ⇒ Discontinuities{total} = [1, 2, 4] ; discontinuities() == 5
}
#[test] fn media_subscribe_failure_is_an_event() {
    // MediaEvents qui renvoie Err(AudioError::Os("x")) ⇒ un Warning(MediaUnavailable(_)) ; scénario classique ⇒ 1 drop quand même
}
#[test] fn trace_write_failure_is_an_event() {
    // writer en erreur après 1 Kio ⇒ exactement un Warning(TraceInterrupted(_)) ; les trames continuent ; stop() ⇒ Err(EngineError::Io(_))
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-engine` → FAIL (`EngineWarning` absent).
- [ ] **Step 3 : implémenter** dans `src/lib.rs`, puis adapter `psb-dev` : les `EngineEvent::Warning` deviennent des lignes `tracing::warn!` aux textes actuels.
- [ ] **Step 4 : run.** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, puis `git grep -n tracing crates/psb-engine` → vert, aucune occurrence.
- [ ] **Step 5 : commit.** `refactor(engine): avertissements remontés en événements, réglages non bloquants`.

---

### Task 2 : `psb-server`, décimateur qui repart et état de capture explicite

**Files:**
- Modify: `crates/psb-server/src/{decimate.rs, protocol.rs, server.rs, lib.rs}`, `crates/psb-server/tests/{protocol.rs, server.rs}`, `tools/psb-dev/src/main.rs`, `overlay/src/protocol.ts`

**Interfaces:**
- Produces (`psb_server::protocol`) :
  - `#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)] #[serde(rename_all = "lowercase")] pub enum CaptureState { Stopped, Starting, Running, Lost }`
  - `Status { pub capturing: bool, pub capture: CaptureState, pub source: Option<String>, pub clients: usize }` avec `capturing == (capture == Running)`.
- Produces (`ServerHandle`) : `set_capture(&self, state: CaptureState, source: Option<String>)` remplace `set_status` ; `status(&self) -> Status`. État initial : `Stopped`, `None`.
- `Decimator::push` : si `t_ms` est inférieur au `t_ms` précédent (nouveau moteur), il repart de zéro (échéance = `t_ms`, maximum de beat remis à 0), puis émet immédiatement.
- `psb-dev` corrige son statut initial : `set_capture(Starting, label)` **avant** `psb_engine::start`, puis uniquement les événements (`Running`/`Reattached` ⇒ `Running`, `SourceLost` ⇒ `Lost`). `Stopped` après `Ctrl+C`. L'appel `set_status(true, …)` postérieur au démarrage disparaît.
- `overlay/src/protocol.ts` : `Status` gagne `capture: "stopped" | "starting" | "running" | "lost"`.

- [ ] **Step 1 : écrire les tests.**

```rust
// decimate (tests/protocol.rs)
#[test] fn decimator_restarts_when_time_goes_back() {
    // 94 trames de t = 60 000 ms à 61 000 ms, puis une trame t = 0 ⇒ frame Some avec t == 0
    // puis 94 trames de t = 0 à 1 000 ms ⇒ 60 ± 1 FrameMsg
}
#[test] fn status_json_carries_capture_state() { /* Status{Lost} ⇒ "capture":"lost","capturing":false */ }
// server
#[tokio::test] async fn stream_restart_keeps_frames_flowing() {
    // publish_frame jusqu'à t = 30 s, puis trames depuis t = 0 ⇒ le client reçoit une frame t < 1000 en moins de 1 s
}
#[tokio::test] async fn status_reflects_capture_state() {
    // (remplace le test actuel) hello : capture "stopped" ; set_capture(Starting) ⇒ status "starting", capturing false ;
    // Running ⇒ capturing true ; Lost ⇒ capturing false, source conservée
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-server` → FAIL.
- [ ] **Step 3 : implémenter**, puis adapter `psb-dev` et `protocol.ts`.
- [ ] **Step 4 : run.** `npm test -w overlay`, `npm run build -w overlay`, `cargo test --workspace`, clippy → vert.
- [ ] **Step 5 : commit.** `fix(server): décimateur relancé quand le temps recule, état de capture explicite`.

---

### Task 3 : `psb-server`, vérification de Host et d'Origin

**Files:**
- Create: `crates/psb-server/src/guard.rs`
- Modify: `crates/psb-server/src/{server.rs, lib.rs}`, `crates/psb-server/tests/server.rs`, `tools/psb-dev/src/main.rs` (champ de config)

**Interfaces:**
- Produces :
  - `pub fn host_allowed(host: Option<&str>) -> bool` : le nom avant un `:port` facultatif est `127.0.0.1` ou `localhost` (sans tenir compte de la casse). Sans Host ⇒ refusé.
  - `pub fn origin_allowed(origin: Option<&str>, port: u16, extra: &[String]) -> bool` :
    - absent ⇒ accepté (client hors navigateur) ;
    - `null` ⇒ refusé ;
    - sinon, égalité exacte (casse ignorée) avec `http://127.0.0.1:{port}`, `http://localhost:{port}` ou une entrée de `extra`.
  - `ServerConfig` gagne `pub allowed_origins: Vec<String>` (vide par défaut). L'app y mettra les origines de sa WebView (tâche 7).
- Comportement :
  - Un middleware axum sur toutes les routes renvoie `403` (« hôte refusé ») si `host_allowed` est faux.
  - `/ws` vérifie `origin_allowed` avec le port effectif **avant** `on_upgrade` ⇒ `403`, sans mise à niveau ni lecture.

- [ ] **Step 1 : écrire les tests.**

```rust
// guard.rs (module de tests)
#[test] fn host_must_be_loopback() {
    // ok : "127.0.0.1:47800", "LOCALHOST:47801", "127.0.0.1" ; refusé : "evil.com:47800", "127.0.0.1.evil.com", "[::1]:47800", None
}
#[test] fn origin_rules() {
    // port 47800 : None ok ; "http://127.0.0.1:47800" ok ; "http://localhost:47800" ok ;
    // "http://127.0.0.1:3000" refusé ; "https://evil.com" refusé ; "null" refusé ; "http://127.0.0.1:47800.evil.com" refusé ;
    // "http://tauri.localhost" refusé sans extra, accepté avec extra = ["http://tauri.localhost"]
}
// tests/server.rs
#[tokio::test] async fn ws_rejects_foreign_origin() { /* en-tête Origin: https://evil.com ⇒ poignée de main en erreur HTTP 403 */ }
#[tokio::test] async fn ws_accepts_self_and_allowed_origins() { /* Origin http://127.0.0.1:{port} ⇒ hello ; allowed_origins = ["http://tauri.localhost"] et Origin correspondante ⇒ hello */ }
#[tokio::test] async fn foreign_host_is_rejected_on_every_route() { /* requête brute Host: evil.com sur /overlay et /ws ⇒ 403 */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-server` → FAIL.
- [ ] **Step 3 : implémenter.** Le client de test fixe les en-têtes via `IntoClientRequest` et `headers_mut()`.
- [ ] **Step 4 : run.** `cargo test --workspace`, clippy → vert. **Point de revue** (voir plus haut) avec la vérification de `psb-dev` dans OBS.
- [ ] **Step 5 : commit.** `fix(server): Host vérifié sur toutes les routes, Origin sur /ws`.

---

### Task 4 : réglages, correctif partiel et validation ; identifiant de source en texte

**Files:**
- Modify: `crates/psb-core/src/{settings.rs, lib.rs}`, `crates/psb-core/tests/settings.rs`, `crates/psb-audio/src/types.rs`, `tools/psb-dev/src/main.rs` (`--list`)

**Interfaces:**
- Produces (`psb_core`) :
  - `#[serde(default)]` sur `AnalysisSettings`, `VisualSettings` et `Settings` : un champ manquant prend sa valeur par défaut, un champ inconnu est ignoré.
  - `pub fn is_hex_color(s: &str) -> bool` (`#RRGGBB`, hexadécimal sans tenir compte de la casse).
  - `Settings::validated(self) -> Settings` : `analysis.clamped()`. Une couleur invalide reprend sa valeur par défaut. `effect_intensity` est borné à [0, 1], et une valeur non finie reprend sa valeur par défaut.
  - `#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)] pub struct SettingsPatch { pub analysis: Option<AnalysisPatch>, pub visual: Option<VisualPatch> }` ; `AnalysisPatch { sensitivity, drop_threshold, smoothing: Option<f32> }` ; `VisualPatch { primary_color: Option<String>, secondary_color: Option<String>, effect_intensity: Option<f32> }` (tous `#[serde(default)]`).
  - `Settings::apply(&self, patch: &SettingsPatch) -> Settings` : ne touche que les champs fournis, ignore une couleur invalide (la valeur précédente est gardée), puis `validated()`.
- Produces (`psb_audio`) : `SourceId::to_arg(&self) -> String`, l'inverse de `parse` (`exe`, `system`, `system:<id>`). `psb-dev --list` l'utilise.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn missing_fields_take_defaults() { /* {"visual":{"primary_color":"#112233"}} ⇒ analysis par défaut, secondary "#FF2BD6" */ }
#[test] fn unknown_fields_are_ignored() { /* {"analysis":{"sensitivity":0.7,"futur":1},"autre":true} ⇒ Ok, sensitivity 0.7 */ }
#[test] fn validated_clamps_and_repairs() { /* sensitivity 7 ⇒ 1 ; effect_intensity NaN ⇒ 0.8 ; primary "red" ⇒ "#00E5FF" */ }
#[test] fn patch_changes_only_given_fields() { /* patch drop_threshold 0.6 ⇒ seul ce champ change */ }
#[test] fn invalid_color_in_patch_keeps_previous() { /* primary "#123456" puis patch "bleu" ⇒ "#123456" */ }
// psb-audio types.rs
#[test] fn to_arg_roundtrips_with_parse() { /* App, System{None}, System{Some} : parse(to_arg(x)) == x */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core -p psb-audio` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test --workspace`, clippy → vert.
- [ ] **Step 5 : commit.** `feat(core): correctif partiel et validation des réglages`.

---

### Task 5 : `psb-control`, persistance des réglages

**Files:**
- Create: `crates/psb-control/{Cargo.toml, src/lib.rs, src/persist.rs}`, `crates/psb-control/tests/persist.rs`
- Modify: `Cargo.toml` (membre `crates/psb-control`)

**Interfaces:**
- Produces (`psb_control::`) :
  - `pub const PERSIST_VERSION: u32 = 1;`
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(default)] pub struct Persisted { pub version: u32, pub settings: Settings, pub last_source: Option<SourceId> }` + `Default` (version = `PERSIST_VERSION`).
  - `pub trait SettingsStore: Send + 'static { fn load(&self) -> std::io::Result<Option<Vec<u8>>>; fn save(&self, bytes: &[u8]) -> std::io::Result<()>; fn backup_corrupt(&self) -> std::io::Result<()>; }`
  - `pub struct FileStore` ; `FileStore::new(dir: PathBuf) -> Self`. Il gère `settings.json` : écriture dans `settings.json.tmp` puis renommage ; `backup_corrupt` renomme en `settings.json.bak` (remplace un `.bak` existant) ; `create_dir_all` à la première sauvegarde.
  - `#[derive(Clone, Default)] pub struct MemoryStore` ; `MemoryStore::with(bytes: Option<&[u8]>) -> Self` ; `writes(&self) -> usize` ; `last(&self) -> Option<Persisted>` ; `backed_up(&self) -> bool`. Public : sert aussi aux tests de la tâche 6.
  - `#[derive(Debug, PartialEq)] pub enum LoadOutcome { Fresh, Loaded, Recovered }` ; `pub fn load(store: &dyn SettingsStore) -> (Persisted, LoadOutcome)`.
    - fichier absent ⇒ `Fresh` ;
    - JSON illisible ⇒ `backup_corrupt`, défauts, `Recovered` ;
    - erreur de lecture ⇒ défauts, `Recovered`, sans sauvegarde de côté ;
    - sinon `Loaded`, avec `settings.validated()`. Une version future est lue au mieux.
  - `pub struct Saver` ; `Saver::spawn(store: Box<dyn SettingsStore>, delay: Duration) -> Saver` (thread `psb-save`, `mpsc::recv_timeout`) ; `save(&self, p: Persisted)` ; `finish(self) -> std::io::Result<()>` (écrit ce qui est en attente, joint le thread, renvoie la dernière erreur d'écriture). JSON indenté. Délai de l'app : 500 ms.
- Aucune erreur ne contient de chemin : les messages viennent de `std::io::Error` sans le chemin.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn missing_file_gives_defaults() { /* MemoryStore::with(None) ⇒ (Persisted::default(), Fresh) */ }
// Review Focus 3
#[test] fn corrupt_file_is_backed_up_and_defaults_used() { /* b"{pas du json" ⇒ Recovered, backed_up() ; aucune écriture avant un save */ }
#[test] fn out_of_range_values_are_clamped_on_load() { /* sensitivity 5, primary "x" ⇒ 1.0, "#00E5FF" ; Loaded */ }
#[test] fn future_version_and_unknown_fields_are_tolerated() { /* version 2 + champ inconnu ⇒ Loaded, champs connus gardés */ }
#[test] fn saves_are_coalesced() { /* délai 100 ms, 20 save en < 50 ms ⇒ après 400 ms, writes() == 1 et last() == 20e valeur */ }
#[test] fn finish_writes_pending_immediately() { /* délai 10 s, 1 save, finish() ⇒ writes() == 1 en < 1 s */ }
#[test] fn file_store_roundtrips_and_replaces_atomically() {
    // dossier temporaire unique (std::env::temp_dir) ; 2 save ⇒ load relit le 2e ; aucun .tmp restant ; backup_corrupt ⇒ .bak présent
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-control` → FAIL.
- [ ] **Step 3 : implémenter.** Dépendances : `psb-core`, `psb-audio`, `serde`, `serde_json`, `thiserror`.
- [ ] **Step 4 : run.** `cargo test --workspace`, clippy → vert.
- [ ] **Step 5 : commit.** `feat(control): persistance des réglages (écriture regroupée et atomique)`.

---

### Task 6 : `psb-control`, contrôleur de l'application

**Files:**
- Create: `crates/psb-control/src/{controller.rs, platform.rs}`, `crates/psb-control/tests/controller.rs`
- Modify: `crates/psb-control/{Cargo.toml, src/lib.rs}`

**Interfaces:**
- Consumes : tâches 1 à 5 ; `psb_engine::{start, EngineConfig, EngineEvent, EngineWarning, EngineHandle}` ; `psb_server::{ServerHandle, protocol::CaptureState}`.
- Produces :
  - `pub trait Platform: Send + Sync + 'static { fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError>; fn supports_app_capture(&self) -> bool; fn backend(&self) -> Result<Box<dyn AudioBackend>, AudioError>; fn media(&self) -> Option<Box<dyn MediaEvents>>; }`
  - `#[cfg(windows)] pub struct WindowsPlatform;` : `WasapiBackend::new()`, `SystemMediaEvents::new().ok()`.
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct SourceView { pub id: String, pub label: String, pub active: bool }` (`id` = `to_arg`).
  - `pub fn visible_sources(sources: Vec<SourceInfo>, app_capture: bool) -> Vec<SourceView>` : sans capture par application, seules les sorties restent.
  - `pub fn startup_source(last: Option<&SourceId>, sources: &[SourceInfo], app_capture: bool) -> Option<SourceId>` :
    - `System { None }` ⇒ toujours ;
    - `System { Some(id) }` ⇒ si la sortie est listée ;
    - `App { exe }` ⇒ si `app_capture` et si l'exe est listé, actif ou non (casse ignorée) ;
    - sinon `None`.
  - `#[derive(Clone, Debug, PartialEq)] pub enum Notice { Engine(EngineWarning), TrackChanged { title: String, artist: String }, CaptureFailed(String), SettingsRecovered }`. Pas de texte d'affichage ici : il est formaté par l'app.
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct Snapshot { pub settings: Settings, pub source: Option<String>, pub source_label: Option<String>, pub capture: CaptureState, pub overlay_url: String, pub app_capture_supported: bool }`
  - `#[derive(thiserror::Error, Debug)] pub enum ControlError { #[error(transparent)] Engine(#[from] EngineError), #[error(transparent)] Audio(#[from] AudioError) }`
  - `pub struct Controller`, avec :
    - `new(platform: Arc<dyn Platform>, server: Arc<ServerHandle>, persisted: Persisted, outcome: LoadOutcome, saver: Saver, on_notice: Arc<dyn Fn(Notice) + Send + Sync>) -> Self` ;
    - `snapshot(&self) -> Snapshot` ;
    - `list_sources(&self) -> Result<Vec<SourceView>, ControlError>` ;
    - `auto_start(&mut self) -> Result<Option<SourceId>, ControlError>` ;
    - `select_source(&mut self, id: SourceId) -> Result<(), ControlError>` ;
    - `stop_capture(&mut self) -> Result<(), ControlError>` ;
    - `update_settings(&mut self, patch: &SettingsPatch) -> Settings` ;
    - `shutdown(self) -> Result<(), ControlError>`.
- Fonctionnement :
  - `new` publie les réglages chargés au serveur et émet `SettingsRecovered` si `outcome == Recovered`.
  - `select_source` :
    1. arrête le moteur courant ;
    2. incrémente la **génération** ;
    3. `set_capture(Starting, label)` ;
    4. démarre le moteur avec les réglages d'analyse courants, et `platform.media()` pour une application.
    - En cas de succès, `last_source` est enregistré via le `Saver`. En cas d'échec : `set_capture(Stopped, None)`, `Notice::CaptureFailed`, puis `Err`.
  - Rappel du moteur : il ne capture que `Arc<ServerHandle>`, la génération attendue (`Arc<AtomicU64>`), le libellé et `on_notice`, **jamais le contrôleur ni un verrou partagé avec lui**.
    - `Frame` ⇒ `publish_frame` ;
    - `Capture` ⇒ `set_capture` (`Running`/`Reattached` ⇒ `Running`, `SourceLost` ⇒ `Lost`), ignoré si la génération a changé ;
    - `Media(TrackChanged)` ⇒ `Notice::TrackChanged` ;
    - `Warning` ⇒ `Notice::Engine`.
  - `stop_capture` ⇒ arrêt du moteur, puis `set_capture(Stopped, None)` ; `last_source` est conservé.
  - `update_settings` ⇒ `settings.apply(patch)`. Si l'analyse change ⇒ `engine.set_settings`. Puis `publish_settings` et `saver.save`.
  - `shutdown` ⇒ arrêt du moteur, puis `saver.finish()`. L'arrêt du serveur reste à l'appelant (asynchrone).
- Tests : `FakeBackend` et le générateur, via `#[path]` vers `psb-engine/tests/support/fake.rs` et `psb-core/tests/support/mod.rs`. `FakePlatform { sources, app_capture, make: Box<dyn Fn() -> Result<FakeBackend, AudioError> + Send + Sync> }`. Serveur réel sur le port 0 avec `MemoryAssets`, dans un runtime tokio de test.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn startup_source_rules() {
    // dernière = Metrolist.exe listée inactive ⇒ Some ; absente ⇒ None ; listée mais app_capture faux ⇒ None ;
    // System{None} ⇒ Some ; aucune dernière ⇒ None ; "metrolist.EXE" listé "Metrolist.exe" ⇒ Some
}
#[test] fn windows10_lists_only_system_outputs() { /* visible_sources(app_capture = false) ⇒ aucune entrée App */ }
#[test] fn select_then_stop_reports_states() { /* status().capture : Starting puis Running ; stop_capture ⇒ Stopped */ }
#[test] fn initial_source_lost_is_not_overwritten() { /* FakeBackend::starting_with(SourceLost) ⇒ Lost après 200 ms, toujours Lost à 500 ms */ }
// Review Focus 1
#[test] fn switching_source_keeps_overlay_fed() {
    // client WS ; source A pendant 5 s d'audio ; select_source(B) ⇒ frame t < 1000 reçue en < 1 s ; statut final Running, source B
}
// Review Focus 2
#[test] fn rapid_switches_never_deadlock() {
    // 10 select_source alternés A/B en boucle serrée, sous chien de garde 5 s ; aucun set_capture d'une génération périmée (dernier statut = source B)
}
#[test] fn settings_update_reaches_engine_server_and_store() { /* patch ⇒ message WS "settings" ; MemoryStore writes() == 1 après 1 s ; snapshot().settings à jour */ }
#[test] fn start_failure_is_reported_and_state_is_stopped() { /* make ⇒ Err(Os) ⇒ Err ; Notice::CaptureFailed ; Stopped */ }
#[test] fn recovered_settings_emit_a_notice() { /* outcome Recovered ⇒ Notice::SettingsRecovered reçu par on_notice */ }
// Review Focus 5
#[test] fn shutdown_stops_capture_and_flushes_settings() {
    // source perdue (starting_with(SourceLost)) + patch non encore écrit (délai 10 s) ; shutdown() Ok en < 1 s ; stopped() vrai ; last() == réglages patchés
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-control` → FAIL.
- [ ] **Step 3 : implémenter.** Dépendances : `psb-engine`, `psb-server` ; `tokio` en dev.
- [ ] **Step 4 : run.** `cargo test --workspace`, clippy → vert. **Point de revue.**
- [ ] **Step 5 : commit.** `feat(control): contrôleur de l'app (source, réglages, arrêt)`.

---

### Task 7 : `app/src-tauri`, squelette de l'application

**Files:**
- Create: `app/src-tauri/{Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, src/main.rs, src/commands.rs, src/notice.rs}`, `app/src-tauri/icons/{icon.ico, 32x32.png, 128x128.png, 128x128@2x.png, icon.png}`, `app/ui/{package.json, tsconfig.json, vite.config.ts, index.html, icon.svg, src/main.ts}`
- Modify: `Cargo.toml` (membre `app/src-tauri`), `package.json` (workspace `app/ui`), `package-lock.json`

**Interfaces:**
- Consumes : `psb_control::{Controller, WindowsPlatform, FileStore, Saver, load, Notice, Snapshot, SourceView}`, `psb_server::{start, ServerConfig}`, `psb_core::SettingsPatch`, `psb_audio::SourceId`.
- Produces :
  - Crate `preshowbeat` (binaire `preshowbeat`), `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
  - `const WEBVIEW_ORIGINS: &[&str] = &["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost"];` passé à `ServerConfig.allowed_origins`.
  - Commandes (`commands.rs`), toutes `async`. Le travail bloquant passe par `tauri::async_runtime::spawn_blocking`, sur un `Arc<Mutex<Option<Controller>>>`. Les erreurs sont renvoyées en `String` (affichage `Display`, sans chemin).
    - `get_state() -> Result<UiState, String>`, où `#[derive(Serialize)] struct UiState { snapshot: Option<Snapshot>, startup_error: Option<String> }` ;
    - `list_sources() -> Result<Vec<SourceView>, String>` ;
    - `select_source(source: String) -> Result<Snapshot, String>` ;
    - `stop_capture() -> Result<Snapshot, String>` ;
    - `update_settings(patch: SettingsPatch) -> Result<Settings, String>` ;
    - `quit(app: AppHandle)`.
  - Événement `psb://notice` (charge : `String`), texte français produit par `notice::text(&Notice) -> String`. Exemples : « Analyse en retard : 4 blocs audio perdus », « Morceau : Loop — Jerri », « Réglages illisibles : valeurs par défaut (ancien fichier mis de côté) ».
- `tauri.conf.json` :
  - `productName` « PreShowBeat », `identifier` « io.github.preshowbeat » ;
  - fenêtre `main` de 900×640 (minimum 760×560), centrée ;
  - `app.withGlobalTauri: true` ;
  - `build.frontendDist: "../ui/dist"`, **sans `devUrl`** : `cargo run -p preshowbeat` sert le build, sans serveur Vite ;
  - `bundle.active: false` (J6) ;
  - CSP : `default-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:*; frame-src http://127.0.0.1:*; img-src 'self' data:; style-src 'self' 'unsafe-inline'`.
- `capabilities/default.json` : fenêtre `main`, `core:default`.
- Cycle de vie (`main.rs`) :
  1. Plugin d'instance unique enregistré en premier. Au second lancement, la fenêtre `main` est restaurée, affichée et mise au premier plan.
  2. `setup` :
     - `load(&FileStore::new(app_config_dir))` ;
     - `block_on(psb_server::start(…))`, qui démarre le serveur avec les réglages chargés ; si aucun port n'est libre, `startup_error` = « Aucun port libre entre 47800 et 47809 », et l'app reste ouverte pour l'afficher ;
     - `Controller::new` avec `Saver::spawn(…, 500 ms)` ;
     - `auto_start` dans `spawn_blocking`.
  3. `RunEvent::Exit` : `controller.shutdown()`, puis `Arc::try_unwrap(server)` et `block_on(server.shutdown())`.
- Icône : `app/ui/icon.svg` (cercle et barres aux deux couleurs par défaut), puis `npx tauri icon app/ui/icon.svg -o app/src-tauri/icons`. Seules les icônes Windows listées sont versionnées. Si la CLI refuse le SVG : script Node jetable hors du dépôt (`zlib`) qui produit un PNG 1024², converti de la même façon.
- `app/ui` minimal à ce stade : `index.html` affiche « PreShowBeat » et le JSON de `get_state`. Scripts : `build` = `tsc --noEmit && vite build`, `test` = `node --test "src/**/*.test.ts"`.

- [ ] **Step 1 : test.** `notice_texts_are_french_and_pathless` (module de tests de `notice.rs`) : chaque variante de `Notice` donne un texte non vide, sans `\` ni `:/`.
- [ ] **Step 2 : run.** `npm install -w app/ui -D @tauri-apps/cli vite typescript`, `npm run build -w app/ui`, puis `cargo test -p preshowbeat` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test --workspace`, clippy → vert. Puis `cargo run -p preshowbeat` :
  - la fenêtre affiche l'état, et l'overlay répond sur `http://127.0.0.1:<port>/overlay` ;
  - un second `cargo run` met la première fenêtre au premier plan et se termine ;
  - fermer la fenêtre termine le processus (`tasklist | findstr preshowbeat` vide).
- [ ] **Step 5 : commit.** `feat(app): squelette Tauri (serveur, contrôleur, instance unique, arrêt propre)`. Dépendances justifiées dans le message.

---

### Task 8 : `app/ui`, interface de contrôle

**Files:**
- Create: `app/ui/src/{api.ts, live.ts, live.test.ts, labels.ts, labels.test.ts, style.css}`
- Modify: `app/ui/{index.html, src/main.ts, tsconfig.json}`, `overlay/src/main.ts`

**Interfaces:**
- Consumes : commandes et événement de la tâche 7 ; protocole v1 ; `connect` et les types de `overlay/src/{connection.ts, protocol.ts}`, importés par chemin relatif (pas de paquet partagé).
- Produces :
  - `api.ts` : wrappers typés autour de `window.__TAURI__.core.invoke` et `window.__TAURI__.event.listen` : `getState()`, `listSources()`, `selectSource(id)`, `stopCapture()`, `updateSettings(patch)`, `quit()`, `onNotice(cb)`.
  - `labels.ts` (pur) :
    - `captureLabel(status: Status | null, startupError: string | null): { text: string; tone: "ok" | "warn" | "idle" | "error" }` :
      - `running` ⇒ « Capture active » (`ok`) ;
      - `starting` ⇒ « Démarrage… » (`idle`) ;
      - `lost` ⇒ « Source perdue, en attente de son retour » (`warn`) ;
      - `stopped` ⇒ « Capture arrêtée » (`idle`) ;
      - `null` ⇒ « Connexion… » (`idle`) ;
      - erreur de démarrage ⇒ son texte (`error`).
    - `obsLabel(clients: number): string` : « OBS non connecté », sinon « OBS connecté (n) ».
    - `stateLabel(s: DetectorState): string` : « Préchauffage », « Normal », « Breakdown », « Cooldown », « Silence ».
    - `sliderPatch(key: "sensitivity" | "drop_threshold" | "smoothing" | "effect_intensity", value: number): SettingsPatch`, et `colorPatch(which: "primary" | "secondary", hex: string): SettingsPatch`.
  - `live.ts` (pur) :
    - `interface Live { level: number; bass: number; beat: number; drop: number; state: DetectorState | null; status: Status | null; connected: boolean }` ;
    - `initialLive()`, `applyMessage(l, msg)`, `tick(l, dtMs)` : `drop` passe à 1 et s'éteint en ~1 s, `beat` en ~150 ms. Déconnecté ⇒ `level` et `bass` tombent à 0.
- `main.ts` (DOM), disposition du spec § 9, sans texte, logo ni compte à rebours (J4) :
  - **source** : liste et bouton ↻, vumètre (`level`), bandeau « Windows 10 : capture de tout le système » si `app_capture_supported` est faux ;
  - **analyse** : 3 curseurs ;
  - **visuel** : 2 couleurs et l'intensité ;
  - **aperçu** : `<iframe src="{overlay_url}?preview=1">` ;
  - **voyants** : Basses, Beat et Drop, avec l'état du détecteur ;
  - **URL OBS** : bouton « Copier l'URL » (`navigator.clipboard.writeText`, retour « Copiée ») et `obsLabel` ;
  - **boutons** « Arrêter la capture » / « Lancer la capture » (selon `status.capture`) et « Quitter » ;
  - **notification** : ligne qui affiche la dernière notification pendant 8 s.
  - Les curseurs envoient `updateSettings` sur `input`.
  - Le WebSocket de l'UI se connecte avec le rôle `preview` : il n'est pas compté comme client OBS.
- Fenêtre cachée (`visibilitychange`) : l'UI coupe son WebSocket et sa boucle d'animation. `overlay/src/main.ts`, **en mode aperçu seulement**, fait de même et reprend au retour (spec § 9).

- [ ] **Step 1 : écrire les tests** (`node:test`).

```ts
test("étiquette de capture pour chaque état", () => { /* running ok, starting idle, lost warn, stopped idle, null « Connexion… », erreur ⇒ error */ });
test("OBS : aucun client puis n clients", () => { assert.equal(obsLabel(0), "OBS non connecté"); assert.equal(obsLabel(2), "OBS connecté (2)"); });
test("patch d'un curseur d'analyse et d'un curseur visuel", () => { /* sliderPatch("drop_threshold", 0.6) ⇒ {analysis:{drop_threshold:0.6}} ; effect_intensity ⇒ {visual:{…}} */ });
test("une trame allume basses et niveau, un drop s'éteint en 1 s", () => { /* frame bass 0.9 energy 0.7 ⇒ bass 0.9, level 0.7 ; drop ⇒ 1 ; tick(1000) ⇒ < 0.05 */ });
test("déconnecté : le niveau retombe", () => { /* connected false ; tick(500) ⇒ level < 0.05 */ });
```

- [ ] **Step 2 : run.** `npm test -w app/ui` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `npm test -w app/ui`, `npm test -w overlay`, les deux builds, puis `cargo run -p preshowbeat`. Contrôle visuel :
  - l'aperçu réagit à la musique ;
  - un changement de couleur se voit dans l'aperçu en moins de 100 ms ;
  - le changement de source fonctionne.
  **Point de revue** (démonstration).
- [ ] **Step 5 : commit.** `feat(ui): interface de contrôle (source, curseurs, aperçu, statut, URL OBS)`.

---

### Task 9 : CI, vérification manuelle J3 et notes

**Files:**
- Modify: `.github/workflows/ci.yml`, `docs/notes/2026-11-27-etat-et-suite.md`
- Create: `docs/notes/<date>-j3-verification.md`

- [ ] **Step 1 : CI.** Ajouter `npm test -w app/ui` et `npm run build -w app/ui` avant les étapes cargo. Vérifier localement la même séquence : `npm ci`, les tests et builds front, puis `cargo fmt --all --check`, clippy et `cargo test --workspace`.
- [ ] **Step 2 : vérification manuelle (auteur), le jalon J3 « usage complet sans console ».** Build `cargo build -p preshowbeat --release`, puis lancement de `target/release/preshowbeat.exe` par double-clic :
  - aucune console ne s'ouvre. Choisir Metrolist : l'aperçu et le vumètre réagissent ;
  - copier l'URL dans OBS (réglages du spec § 8) : « OBS connecté (1) ». Les couleurs et l'intensité changent en direct dans OBS ;
  - réduire la fenêtre : l'overlay OBS continue sans ralentir (anti-objectif) ;
  - changer de source (Metrolist → sortie système → Metrolist) : l'overlay OBS reprend aussitôt (Review Focus 1) ;
  - fermer Metrolist : « Source perdue… ». Le relancer : la capture reprend ;
  - second lancement de l'exe : la fenêtre existante passe au premier plan ;
  - depuis un onglet de navigateur sur un site quelconque, console : `new WebSocket("ws://127.0.0.1:<port>/ws")` ⇒ échec (Review Focus 4) ;
  - fermer la fenêtre : dans le Gestionnaire des tâches, aucun `preshowbeat.exe` ni processus WebView2 enfant ne reste (Review Focus 5) ;
  - relancer : réglages et source retrouvés, capture relancée seule ;
  - noter la RAM totale fenêtre ouverte (app et WebView2). La cible est inférieure à 120 Mo ; les mesures précises sont en J5 ;
  - **en attente, dès que possible** : brancher ou débrancher un casque pendant une capture de la sortie système (avec l'app ou `psb-dev --source system`).
- [ ] **Step 3 : notes.** Consigner les observations dans `docs/notes/<date>-j3-verification.md`. Mettre à jour `docs/notes/2026-11-27-etat-et-suite.md` : J3 fait, points ouverts restants, commandes utiles (`npm run build -w app/ui`, `cargo run -p preshowbeat`).
- [ ] **Step 4 : run.** Séquence complète de l'étape 1 → vert ; `git grep -i "$(whoami)"` → aucun résultat.
- [ ] **Step 5 : commit.** `docs: vérification J3 et état du projet`.

---

## Fin du plan 3

Critères de sortie :
- `cargo test --workspace`, `npm test -w overlay` et `npm test -w app/ui` sont verts, ainsi que clippy et `fmt`.
- La vérification manuelle J3 est consignée. Seul le test du casque peut rester en attente.
- Les points ouverts de J2 traités ici sont clos dans la note d'état : décimateur, Origin/Host, `set_settings`, journaux du moteur, statut initial.

Ensuite : plan 4 (J4, thème « Pulse »).
