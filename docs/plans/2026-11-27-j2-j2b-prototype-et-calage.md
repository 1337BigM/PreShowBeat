# PreShowBeat — Plan 2 : J2 (prototype bout en bout) + J2b (calage)

**Goal:** Faire réagir un overlay minimal dans OBS à la vraie musique de l'auteur (capture Windows → `psb-core` → serveur local → page web), sans UI, puis caler le détecteur de drop sur des traces réelles.

**Architecture:** `psb-audio` capte une application (ou une sortie) et suit les sessions média, derrière des traits indépendants de l'OS. `psb-engine` orchestre capture → analyse → trace dans un thread dédié ; il sera réutilisé tel quel par l'app Tauri (J3). `psb-server` sert l'overlay et diffuse les trames en WebSocket sur `127.0.0.1`. `psb-dev` est le binaire de développement (console) qui assemble le tout.

**Tech Stack:** Rust (`wasapi` 0.27, `windows` 0.62, `sysinfo` 0.40, `axum` 0.8 + `tokio`, `rust-embed` 8, `tracing`) ; overlay en TypeScript + Vite, Canvas 2D, tests via `node --test`.

**Spec:** `docs/specs/2026-11-27-preshowbeat-design.md` (§ 5, 6.1, 6.1 bis, 7, 8, 10, 12, 14). Lire aussi `docs/notes/2026-11-27-j0-capture.md` : API `wasapi` vérifiée, particularités de la machine de l'auteur.

**Hors périmètre** (plans suivants) : UI Tauri, persistance des réglages, aperçu (J3) ; thème « Pulse », logo, texte, compte à rebours, mode repos animé (J4) ; mesures de ressources, repli Windows 10 testé sur une vraie machine Windows 10 (J5) ; release (J6).
**Écart au spec à confirmer :** l'heuristique de repli « changement de spectre » (§ 6.3) est **reportée**. Le lecteur de l'auteur publie les sessions média (note J0), et l'heuristique risque de supprimer de vrais drops. À reconsidérer si un lecteur sans session média est signalé.

## Global Constraints

- **Commits :** messages courts en français, **sans ligne d'attribution**. Ne jamais créer ni modifier `README*` ni `LICENSE*`. Aucun `git push` sans accord explicite.
- **Confidentialité :** aucun chemin absolu du profil utilisateur (nom d'utilisateur Windows) dans les fichiers suivis, les logs ou les sorties console. Avant tout push, vérifier par `git grep -i "$(whoami)"` → aucun résultat.
- **Dépendances :** chaque nouvelle dépendance est justifiée dans le message de commit. Liste prévue : `wasapi`, `windows`, `sysinfo`, `thiserror` (psb-audio) ; `crossbeam-channel` (psb-engine) ; `axum` (feature `ws`), `tokio`, `rust-embed`, `serde_json`, `tracing`, et `tokio-tungstenite` en dev (psb-server) ; `clap`, `tracing-subscriber` (psb-dev) ; `vite`, `typescript` en dev (overlay).
- `psb-core` reste sans dépendance OS, réseau ou UI. Le code Windows vit sous `#[cfg(windows)]`, et la logique pure est testable sur tous les OS.
- Capture demandée en **f32, 48 kHz, stéréo, autoconversion**, mode événementiel, `include_tree = true` sur le **PID racine**. Capture par application seulement si le build Windows est ≥ **20348** ; sinon, sortie système uniquement.
- Les apps sont énumérées sur **toutes** les sorties de rendu (note J0), dédoublonnées par exe racine, en excluant le PID 0 et les processus sans nom. Une source se désigne par son **nom d'exécutable**, jamais par son PID.
- Serveur lié **uniquement à `127.0.0.1`**. Port 47800, avec repli sur 47801–47809. Routes `GET /overlay`, `/overlay/assets/*`, `GET /ws`.
- Protocole JSON **v1** (§ 7.2) : `hello`, `frame`, `drop`, `settings`, `status`. Trames envoyées à **60 Hz** ; décimation qui conserve le maximum de `beat` et ne perd **aucun** `drop`.
- Overlay : canevas 1920×1080, fond transparent ; reconnexion après 1 s, puis délai croissant plafonné à 5 s.
- Node ≥ 24 pour l'overlay (`node --test` exécute directement le TypeScript).
- Branche de travail : `j2-prototype` créée depuis `main`.

## Review Focus

1. **Application cible fermée puis relancée** pendant la capture : le statut passe à « source perdue », puis la capture reprend seule avec le nouveau PID → tests en tâche 2 (logique pure) et en tâche 9 (vérification manuelle).
2. **OBS recharge la page, plusieurs clients, ou client coupé brutalement** : le serveur continue, le compteur de clients reste juste, aucun blocage → test en tâche 7.
3. **Port 47800 déjà pris** : repli sur le suivant, port effectif rapporté ; les 10 ports pris → erreur claire → test en tâche 7.
4. **Session média au titre vide** (pub, transition) **ou session d'une autre application** : aucun `TrackChanged` parasite → test en tâche 2.
5. **Format de capture autre que 48 kHz stéréo** (sortie système en 44,1 kHz ou en mono) : le moteur utilise le format réel renvoyé par `start` → test en tâche 4.

---

### Task 0 : Dette du plan 1

**Files:**
- Modify: `crates/psb-core/src/{trace.rs, drop.rs, beat.rs}`, `tools/psb-replay/src/main.rs`
- Test: `crates/psb-core/tests/{trace.rs, drop.rs}`, `tools/psb-replay/src/main.rs` (module de tests)

Mineurs reportés par la revue finale du plan 1, utiles avant le calage J2b.

- [ ] **Step 1 : écrire les tests.**

```rust
// trace.rs
#[test] fn rejects_zero_sample_rate_and_foreign_hop() {
    // en-tête sample_rate = 0 ⇒ Err(TraceError::BadHeader) ; hop = 256 ⇒ Err(TraceError::BadHeader)
}
// drop.rs — pilote directement SpectrumAnalyzer + BeatDetector + DropDetector
#[test] fn energy_ratio_is_neutral_on_steady_music_after_reset() {
    // on_track_changed() puis edm_verse(10) à niveau constant ⇒ à t = 6 s, energy_ratio() ∈ [0.8, 1.25]
    // (avant correction : E_l amorcée à 0 ⇒ ≈ 1,9, la garde E_s/E_l > 1,4 est acquise d'office)
}
// main.rs (tests unitaires)
#[test] fn fmt_time_never_shows_60_seconds() { assert_eq!(fmt_time(59_960), "01:00.0"); }
```

- [ ] **Step 2 : run.** `cargo test --workspace` → les 3 tests échouent.
- [ ] **Step 3 : implémenter.**
  - `TraceError::BadHeader` : levée si `sample_rate == 0` ou `hop != HOP`.
  - Les EMAs `b_s`, `b_m`, `e_s`, `e_l` et `share` sont amorcées avec la première valeur reçue après une remise à zéro (au lieu de 0). Drapeau `primed: bool`. Nouvel accesseur de diagnostic `DropDetector::energy_ratio(&self) -> f32` (= `e_s / e_l`, 1.0 si `e_l == 0`).
  - `BeatDetector` : remplacer le `VecDeque<Vec<f32>>` par un anneau fixe `[[f32; MAX_BASS_BANDS]; LAG]` avec `MAX_BASS_BANDS = 16`.
  - `fmt_time` : arrondir au dixième **avant** de découper en minutes et secondes.
- [ ] **Step 4 : run.** `cargo test --workspace` et `cargo clippy --workspace --all-targets -- -D warnings` → vert.
- [ ] **Step 5 : commit.** `fix: dette du plan 1 (en-tête de trace, amorçage des EMAs, anneau fixe, fmt_time)`.

---

### Task 1 : `psb-audio`, types et traits

**Files:**
- Create: `crates/psb-audio/{Cargo.toml, src/lib.rs, src/types.rs}`
- Modify: `Cargo.toml` (membre `crates/psb-audio`)

**Interfaces:**
- Produces (`psb_audio::`) :
  - `#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)] pub enum SourceId { App { exe: String }, System { device_id: Option<String> } }` (`None` = sortie par défaut)
  - `pub struct SourceInfo { pub id: SourceId, pub label: String, pub active: bool }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct CaptureFormat { pub sample_rate: u32, pub channels: u16 }`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum CaptureStatus { Running, SourceLost, Reattached }`
  - `pub trait AudioSink: Send + 'static { fn on_samples(&mut self, interleaved: &[f32]); fn on_status(&mut self, status: CaptureStatus); }`
  - `pub trait AudioBackend: Send { fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError>; fn supports_app_capture(&self) -> bool; fn start(&mut self, source: &SourceId, sink: Box<dyn AudioSink>) -> Result<CaptureFormat, AudioError>; fn stop(&mut self); }`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum MediaEvent { TrackChanged { app_id: String, title: String, artist: String }, PlaybackPaused, PlaybackResumed }`
  - `pub trait MediaEvents: Send { fn subscribe(&mut self, target_exe: Option<String>, sink: Box<dyn FnMut(MediaEvent) + Send>) -> Result<(), AudioError>; fn unsubscribe(&mut self); }`
  - `#[derive(thiserror::Error, Debug)] pub enum AudioError { #[error("source introuvable : {0}")] SourceNotFound(String), #[error("capture par application non prise en charge (Windows < build 20348)")] AppCaptureUnsupported, #[error("erreur système : {0}")] Os(String) }`
  - `SourceId::parse(s: &str) -> SourceId` : `"system"` ⇒ `System { device_id: None }` ; `"system:<id>"` ⇒ `System { device_id: Some(id) }` ; sinon `App { exe }`. `SourceId::label_hint(&self) -> String`.

- [ ] **Step 1 : écrire les tests** (`src/types.rs`, module de tests).

```rust
#[test] fn parses_source_ids() {
    assert_eq!(SourceId::parse("Metrolist.exe"), SourceId::App { exe: "Metrolist.exe".into() });
    assert_eq!(SourceId::parse("system"), SourceId::System { device_id: None });
    assert_eq!(SourceId::parse("system:{0.0.0.00000000}.{abc}"), SourceId::System { device_id: Some("{0.0.0.00000000}.{abc}".into()) });
}
#[test] fn source_id_roundtrips_in_json() { /* serde_json aller-retour pour App et System */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-audio` → FAIL.
- [ ] **Step 3 : implémenter** les types ci-dessus. Dépendances : `serde`, `thiserror`, et `serde_json` en dev.
- [ ] **Step 4 : run.** `cargo test -p psb-audio` → PASS.
- [ ] **Step 5 : commit.** `feat(audio): types et traits de capture et de sessions média`.

---

### Task 2 : `psb-audio`, logique pure (sources, PID racine, sessions média)

**Files:**
- Create: `crates/psb-audio/src/logic.rs`, `crates/psb-audio/tests/logic.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Debug)] pub struct ProcEntry { pub pid: u32, pub parent: Option<u32>, pub exe: String }`
  - `pub fn root_pid(procs: &[ProcEntry], pid: u32) -> u32` : remonte les parents tant qu'ils ont le même exe (comparaison sans tenir compte de la casse).
  - `pub fn find_target(procs: &[ProcEntry], exe: &str) -> Option<u32>` : PID racine d'un processus de cet exe ; `None` s'il n'en existe aucun.
  - `pub fn sources_from_sessions(sessions: &[(u32, bool)], procs: &[ProcEntry]) -> Vec<SourceInfo>` : entrée = `(pid, active)`, toutes sorties confondues. Exclut le PID 0 et les PID absents de `procs`. Dédoublonne par exe racine (`active` = OU logique). Tri : actives d'abord, puis par label. Label = exe sans `.exe`.
  - `pub fn media_session_matches(app_id: &str, exe: &str) -> bool` : radical de l'exe (sans `.exe`, en minuscules) contenu dans `app_id` en minuscules.
  - `pub struct TrackTracker` ; `new() -> Self` ; `observe(&mut self, snapshot: &MediaSnapshot) -> Option<MediaEvent>` ; `#[derive(Clone, Debug)] pub struct MediaSnapshot { pub app_id: String, pub title: String, pub artist: String, pub playing: bool }`.
  - `pub fn supports_app_capture(build: u32) -> bool` (≥ 20348).
  - `pub fn silence_frames(waited_ms: u32, sample_rate: u32) -> usize` : nombre de trames de silence à injecter quand une sortie système muette ne livre rien.
  - `pub struct ReattachWatcher` ; `new(exe: String) -> Self` ; `poll(&mut self, procs: &[ProcEntry]) -> WatchEvent` ; `#[derive(Debug, PartialEq, Eq)] pub enum WatchEvent { Unchanged, Lost, Found(u32) }`.

- [ ] **Step 1 : écrire les tests.**

```rust
fn procs() -> Vec<ProcEntry> { /* Metrolist 1960 (parent 900 explorer.exe) → enfant 13716 Metrolist ; Discord 50352 → 40448 ; System pid 0 */ }
#[test] fn root_pid_climbs_same_exe_parents() { assert_eq!(root_pid(&procs(), 13716), 1960); }
#[test] fn sources_are_deduped_across_outputs() {
    // sessions [(13716,false),(13716,true),(40448,false),(0,false),(9999,true)] ⇒ 2 sources ; Metrolist active en premier ; 9999 (inconnu) et 0 exclus
}
#[test] fn media_app_ids_match_exe_names() {
    assert!(media_session_matches("Metrolist.Desktop", "Metrolist.exe"));
    assert!(media_session_matches("Chrome", "chrome.exe"));
    assert!(media_session_matches("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify.exe"));
    assert!(!media_session_matches("Chrome", "Metrolist.exe"));
}
// Review Focus 4
#[test] fn tracker_ignores_baseline_empty_titles_and_repeats() {
    // 1er instantané (« starly », lecture) ⇒ None (référence, pas d'événement)
    // même titre ⇒ None ; titre vide (pub) ⇒ None ; « Loop » ⇒ Some(TrackChanged{title:"Loop",..})
    // lecture → pause ⇒ Some(PlaybackPaused) ; pause → lecture ⇒ Some(PlaybackResumed)
}
#[test] fn app_capture_needs_build_20348() { assert!(!supports_app_capture(19045)); assert!(supports_app_capture(20348)); }
#[test] fn silence_frames_cover_waited_time() { assert_eq!(silence_frames(200, 48_000), 9_600); }
// Review Focus 1
#[test] fn watcher_reports_loss_then_new_pid() {
    // poll(avec Metrolist) ⇒ Found(1960) ; poll(sans) ⇒ Lost ; poll(sans) ⇒ Unchanged ; poll(Metrolist relancé, racine 2222) ⇒ Found(2222)
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-audio --test logic` → FAIL.
- [ ] **Step 3 : implémenter** dans `logic.rs`. `TrackTracker` ne suit que les instantanés qu'on lui passe : le filtrage par application se fait en amont, avec `media_session_matches`.
- [ ] **Step 4 : run.** `cargo test -p psb-audio` → PASS.
- [ ] **Step 5 : commit.** `feat(audio): logique pure de sources, PID racine et suivi des morceaux`.

---

### Task 3 : `psb-audio`, implémentation Windows

**Files:**
- Create: `crates/psb-audio/src/windows/{mod.rs, capture.rs, sessions.rs, media.rs}`, `crates/psb-audio/tests/windows_smoke.rs`

**Interfaces:**
- Consumes : tâches 1 et 2.
- Produces : `pub struct WasapiBackend` (`new() -> Result<Self, AudioError>`, implémente `AudioBackend`) ; `pub struct SystemMediaEvents` (`new() -> Result<Self, AudioError>`, implémente `MediaEvents`) ; `pub fn windows_build() -> u32`.
- Dépendances : `wasapi = "0.27"`, `windows = "0.62"` (features `Media_Control`, `Foundation`, `Foundation_Collections`), `sysinfo = "0.40"`, toutes sous `[target.'cfg(windows)'.dependencies]`.

- [ ] **Step 1 : écrire les tests de fumée** (`#[cfg(windows)]`, `#[ignore]` : ils dépendent de la machine).

```rust
#[test] #[ignore] fn lists_at_least_the_system_source() { /* list_sources() Ok, contient SourceId::System { device_id: None } */ }
#[test] #[ignore] fn system_capture_delivers_samples_or_silence() {
    // start(System{None}) ⇒ format 48000/2 ; en 1 s, le sink reçoit ≥ 40 000 trames (vraies ou silence injecté)
}
#[test] #[ignore] fn unknown_app_waits_without_error() {
    // start(App{"NexistePas.exe"}) ⇒ Ok ; le premier statut reçu est SourceLost
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-audio --test windows_smoke -- --ignored` → FAIL (types absents).
- [ ] **Step 3 : implémenter.**
  - `sessions.rs` : parcourt `get_device_collection(Direction::Render)`, puis les sessions de chaque sortie, et passe le résultat à `sources_from_sessions`. Ajoute en tête `System { device_id: None }`, puis une entrée `System { device_id: Some(id) }` par sortie, avec son nom convivial.
  - `capture.rs` : un thread par capture, avec `initialize_mta`, puis la séquence d'initialisation de la note J0.
    - Sources applications : `ReattachWatcher`, sondé toutes les 1 s via `sysinfo`. `Lost` ⇒ arrêt du client et `on_status(SourceLost)` ; `Found(pid)` ⇒ nouveau client et `on_status(Reattached)`, puis `Running`.
    - Sortie système : si `wait_for_event(50)` expire, injecter `silence_frames(attente, 48 000)` trames de zéros.
    - Priorité MMCSS « Pro Audio » via `AvSetMmThreadCharacteristicsW` ; un échec est ignoré.
    - `stop()` : drapeau atomique, puis `join`.
  - `media.rs` : thread qui sonde `GlobalSystemMediaTransportControlsSessionManager` toutes les **250 ms**. Il garde la session dont `media_session_matches(app_id, target_exe)` est vrai, ou à défaut la seule session en lecture, et passe l'instantané à `TrackTracker`.
  - `windows_build()` : via `sysinfo::System::kernel_version()`, convertie en nombre ; 0 si illisible. `supports_app_capture()` s'appuie sur `logic::supports_app_capture(windows_build())`, et `start(App{..})` renvoie `AppCaptureUnsupported` quand elle est fausse.
- [ ] **Step 4 : run.** `cargo test -p psb-audio -- --ignored` sur la machine de l'auteur → PASS ; `cargo clippy --workspace --all-targets -- -D warnings` → vert.
- [ ] **Step 5 : commit.** `feat(audio): capture WASAPI par application et système, sessions média Windows`.

---

### Task 4 : `psb-engine`, orchestration

**Files:**
- Create: `crates/psb-engine/{Cargo.toml, src/lib.rs}`, `crates/psb-engine/tests/{engine.rs, support/fake.rs}`
- Modify: `Cargo.toml` (membre)

*Choix de conception (écart à la structure du spec § 11) :* une crate d'orchestration partagée, pour que `psb-dev` (J2) et `src-tauri` (J3) n'aient pas à dupliquer la logique.

**Interfaces:**
- Consumes : `psb_audio::{AudioBackend, AudioSink, MediaEvents, MediaEvent, SourceId, CaptureFormat, CaptureStatus}` ; `psb_core::{Analyzer, AnalysisSettings, AnalysisFrame, TraceWriter, TraceHeader, TraceRecord, downmix_interleaved, HOP, N_BANDS}`.
- Produces :
  - `pub struct EngineConfig { pub source: SourceId, pub settings: AnalysisSettings, pub trace: Option<Box<dyn std::io::Write + Send>> }`
  - `#[derive(Clone, Debug)] pub enum EngineEvent { Frame(AnalysisFrame), Capture(CaptureStatus), Media(MediaEvent) }`
  - `pub fn start(backend: Box<dyn AudioBackend>, media: Option<Box<dyn MediaEvents>>, cfg: EngineConfig, on_event: Box<dyn FnMut(EngineEvent) + Send>) -> Result<EngineHandle, EngineError>`
  - `impl EngineHandle { pub fn format(&self) -> CaptureFormat; pub fn set_settings(&self, s: AnalysisSettings); pub fn stop(self) -> Result<(), EngineError> }` : `stop` arrête la capture et le suivi média, vide la file, écrit et ferme la trace, puis joint le thread.
  - `#[derive(thiserror::Error, Debug)] pub enum EngineError { Audio(#[from] AudioError), Io(#[from] std::io::Error) }`
- Fonctionnement : un thread d'analyse unique reçoit `Input::{Samples(Vec<f32>), Media(MediaEvent), Status(CaptureStatus), Settings(AnalysisSettings), Stop}` via `crossbeam_channel::bounded(256)`. Le sink de capture copie les blocs dans la file. Si la file est pleine, le bloc est **perdu**, compté et journalisé (`tracing::warn`) : la capture n'est jamais bloquée. Ordre d'application : à la réception. `TrackChanged` ⇒ `analyzer.on_track_changed()` + enregistrement de trace ; `Paused`/`Resumed` ⇒ enregistrement de trace seulement.
- Support de test : `FakeBackend::new(format, samples: Vec<f32>)` pousse les échantillons par blocs de 480 trames depuis un thread, puis s'arrête ; `FakeMedia` expose `emit(MediaEvent)`.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn fake_capture_of_classic_scenario_yields_one_drop() { /* Gen::classic stéréo dupliqué ⇒ 1 EngineEvent::Frame avec drop, |t − 28 s| ≤ 1,5 */ }
#[test] fn media_track_change_reaches_the_analyzer() { /* scénario « fondu » de psb-core, FakeMedia émet TrackChanged à 25 s ⇒ 0 drop */ }
#[test] fn recorded_trace_replays_to_identical_frames() { /* trace écrite dans un Vec partagé ; rejeu via process_raw/on_track_changed ⇒ mêmes trames */ }
#[test] fn stop_flushes_trace_and_joins() { /* stop() Ok ; la trace se relit sans erreur Truncated */ }
// Review Focus 5
#[test] fn uses_the_real_capture_format() { /* FakeBackend en 44 100 Hz mono ⇒ format() == {44100,1} ; en-tête de trace sample_rate 44100 ; drop toujours détecté */ }
#[test] fn full_queue_drops_blocks_without_blocking_capture() { /* sink appelé 10 000 fois sans consommateur actif ⇒ ne bloque pas ; compteur de pertes > 0 */ }
```

Le générateur de signaux est partagé avec psb-core via `#[path = "../../psb-core/tests/support/mod.rs"] mod support;`.

- [ ] **Step 2 : run.** `cargo test -p psb-engine` → FAIL.
- [ ] **Step 3 : implémenter** dans `src/lib.rs`. Dépendances : `crossbeam-channel` (file bornée multi-producteurs), `tracing`, `thiserror`.
- [ ] **Step 4 : run.** `cargo test --workspace` → PASS.
- [ ] **Step 5 : commit.** `feat(engine): orchestration capture → analyse → trace`.

---

### Task 5 : réglages complets et protocole

**Files:**
- Modify: `crates/psb-core/src/settings.rs`, `crates/psb-core/src/lib.rs`
- Create: `crates/psb-server/{Cargo.toml, src/lib.rs, src/protocol.rs, src/decimate.rs}`
- Modify: `Cargo.toml` (membre)

**Interfaces:**
- Produces (`psb_core`) : `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] pub struct VisualSettings { pub primary_color: String, pub secondary_color: String, pub effect_intensity: f32 }` (défauts `"#00E5FF"`, `"#FF2BD6"`, `0.8`) ; `pub struct Settings { pub analysis: AnalysisSettings, pub visual: VisualSettings }` + `Default`. J3 l'étendra (texte, logo, compte à rebours).
- Produces (`psb_server::protocol`) :
  - `#[derive(Serialize)] #[serde(tag = "type", rename_all = "lowercase")] pub enum ServerMsg { Hello { v: u32, settings: Settings, status: Status }, Frame(FrameMsg), Drop { t: u64, intensity: f32 }, Settings { settings: Settings }, Status(Status) }`
  - `pub struct FrameMsg { pub t: u64, pub b: Vec<u8>, pub bass: f32, pub mid: f32, pub high: f32, pub energy: f32, pub beat: f32, pub state: DetectorState }` : flottants arrondis à 3 décimales à la sérialisation.
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct Status { pub capturing: bool, pub source: Option<String>, pub clients: usize }`
  - `#[derive(Deserialize)] #[serde(tag = "type", rename_all = "lowercase")] pub enum ClientMsg { Hello { role: Role } }` ; `#[serde(rename_all = "lowercase")] pub enum Role { Overlay, Preview }`
  - `pub const PROTOCOL_VERSION: u32 = 1;`
- Produces (`psb_server::decimate`) : `pub struct Decimator` ; `new(rate_hz: u32) -> Self` ; `push(&mut self, f: &AnalysisFrame) -> Decimated` ; `pub struct Decimated { pub frame: Option<FrameMsg>, pub drop: Option<(u64, f32)> }`.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn frame_json_matches_protocol() {
    // ServerMsg::Frame ⇒ {"type":"frame","t":…,"b":[64 entiers],"bass":0.823,…,"state":"normal"} ; taille < 400 octets
}
#[test] fn hello_carries_version_settings_and_status() { /* "type":"hello","v":1, settings.visual.primary_color == "#00E5FF" */ }
#[test] fn client_hello_parses_roles() { /* {"type":"hello","role":"overlay"} ⇒ Role::Overlay ; rôle inconnu ⇒ Err */ }
#[test] fn decimator_outputs_60_per_second() { /* 94 trames (t_ms espacés de 10,67 ms) ⇒ 60 ± 1 FrameMsg */ }
#[test] fn decimator_keeps_beat_peaks_and_every_drop() {
    // un beat = 1.0 sur une trame non émise ⇒ la trame émise suivante a beat == 1.0
    // un drop sur une trame non émise ⇒ Decimated.drop == Some immédiatement
}
```

- [ ] **Step 2 : run.** `cargo test -p psb-server -p psb-core` → FAIL.
- [ ] **Step 3 : implémenter.** Décimation calée sur `t_ms` : une trame est émise dès que `t_ms ≥ prochaine_échéance` (pas de 1000/60 ms, en accumulation fractionnaire). La valeur `beat` émise est le maximum des trames depuis la dernière émission.
- [ ] **Step 4 : run.** `cargo test --workspace` → PASS.
- [ ] **Step 5 : commit.** `feat(server): protocole v1, réglages complets et décimation 60 Hz`.

---

### Task 6 : overlay minimal

**Files:**
- Create: `package.json` (racine, `"private": true, "workspaces": ["overlay"]`), `overlay/{package.json, tsconfig.json, vite.config.ts, index.html, src/main.ts, src/connection.ts, src/state.ts, src/render.ts, src/connection.test.ts, src/state.test.ts}`
- Modify: `.gitignore` (`overlay/dist/` déjà couvert par `dist/` ; vérifier)

**Interfaces:**
- Consumes : protocole de la tâche 5 (JSON).
- Produces :
  - `connection.ts` : `export function nextDelayMs(attempt: number): number` (1000, 2000, 4000, puis 5000 au maximum) ; `export function connect(url: string, handlers: { onMessage(msg: ServerMsg): void; onOpen(): void; onClose(): void }, role: "overlay" | "preview"): () => void`. `connect` envoie `{"type":"hello","role":…}` à l'ouverture et retourne une fonction d'arrêt.
  - `state.ts` : `export interface ViewState { bars: Float32Array; flash: number; pulse: number; connected: boolean; colors: [string, string]; intensity: number }` ; `export function initialState(): ViewState` ; `export function applyMessage(s: ViewState, msg: ServerMsg): void` ; `export function tick(s: ViewState, dtMs: number): void`.
  - `render.ts` : `export function draw(ctx: CanvasRenderingContext2D, s: ViewState, w: number, h: number): void`. 128 barres (64 en miroir) centrées en bas, dégradé des deux couleurs, cercle pulsant au centre (rayon modulé par `pulse`), flash plein écran d'opacité `flash × intensity`.
- Comportement : `tick` fait tendre chaque barre vers sa cible (attaque immédiate, relâche ~120 ms) ; `flash` passe à 1 sur `drop` et décroît en ~400 ms ; `pulse` suit `beat`. Déconnecté ⇒ les cibles tombent à 0. `?preview=1` ⇒ fond damier.
- Vite : `base: "/overlay/"`, sortie `overlay/dist`. Scripts : `build` = `tsc --noEmit && vite build` ; `test` = `node --test src/`. `tsconfig` : `allowImportingTsExtensions`, `noEmit`, `strict`.

- [ ] **Step 1 : écrire les tests** (`node:test`, `node:assert/strict`).

```ts
test("backoff 1 s, 2 s, 4 s puis plafond 5 s", () => { assert.deepEqual([0,1,2,3,9].map(nextDelayMs), [1000,2000,4000,5000,5000]); });
test("une trame fixe les cibles des barres", () => { /* applyMessage(frame b=[255,…]) puis tick(16) ⇒ bars[0] > 0.9 */ });
test("un drop déclenche le flash qui décroît", () => { /* drop ⇒ flash == 1 ; tick(400) ⇒ flash < 0.1 */ });
test("settings met à jour couleurs et intensité", () => {});
test("déconnecté : les barres retombent", () => { /* connected=false ; tick(500) ⇒ max(bars) < 0.05 */ });
```

- [ ] **Step 2 : run.** `npm install -D -w overlay vite typescript`, puis `npm test -w overlay` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `npm test -w overlay` → PASS ; `npm run build -w overlay` → `overlay/dist/index.html` créé.
- [ ] **Step 5 : commit.** `feat(overlay): overlay minimal Canvas 2D (barres, pulsation, flash de drop)`. Dépendances npm en dev : `vite` (build), `typescript` (vérification de types). `package-lock.json` est versionné.

---

### Task 7 : `psb-server`, HTTP + WebSocket

**Files:**
- Create: `crates/psb-server/src/{server.rs, assets.rs}`, `crates/psb-server/tests/server.rs`
- Modify: `.github/workflows/ci.yml`

**Interfaces:**
- Consumes : tâche 5 (protocole, décimateur), `psb_core::{AnalysisFrame, Settings}`.
- Produces :
  - `pub struct Asset { pub bytes: std::borrow::Cow<'static, [u8]>, pub mime: &'static str }` ; `pub trait AssetSource: Send + Sync + 'static { fn get(&self, path: &str) -> Option<Asset>; }` ; `pub struct EmbeddedOverlay` (`rust-embed`, `#[folder = "../../overlay/dist"]`, `#[allow_missing = true]`) ; `pub struct MemoryAssets(pub HashMap<String, Asset>)` pour les tests.
  - `pub struct ServerConfig { pub ports: std::ops::RangeInclusive<u16>, pub assets: Arc<dyn AssetSource> }` ; `impl Default` (47800..=47809, `EmbeddedOverlay`).
  - `pub async fn start(cfg: ServerConfig, settings: Settings) -> Result<ServerHandle, ServerError>`
  - `impl ServerHandle { pub fn local_addr(&self) -> std::net::SocketAddr; pub fn port(&self) -> u16; pub fn overlay_url(&self) -> String; pub fn publish_frame(&self, f: &AnalysisFrame); pub fn publish_settings(&self, s: &Settings); pub fn set_status(&self, capturing: bool, source: Option<String>); pub fn overlay_clients(&self) -> usize; pub async fn shutdown(self) }`. `publish_*` sont synchrones, donc appelables depuis le thread du moteur.
  - `#[derive(thiserror::Error, Debug)] pub enum ServerError { #[error("aucun port libre entre {0} et {1}")] NoFreePort(u16, u16), #[error(transparent)] Io(#[from] std::io::Error) }`
- Comportement : chaque message est sérialisé une seule fois, puis diffusé (`tokio::sync::broadcast`, capacité 256) en `Arc<str>`. Un client en retard (`Lagged`) saute des messages sans se déconnecter. À la connexion, `hello` est envoyé avec les réglages courants (`watch`) et le statut. `status.clients` = nombre de clients `overlay` ; un `status` est rediffusé à chaque connexion ou déconnexion. `/overlay` et `/overlay/` servent `index.html` ; `/overlay/assets/*` sert le fichier demandé. Overlay non compilé : `503` avec le texte « overlay non compilé : npm run build -w overlay ».

- [ ] **Step 1 : écrire les tests** (`tokio::test`, client `tokio-tungstenite` en dépendance de dev, `MemoryAssets`).

```rust
#[tokio::test] async fn binds_loopback_only() { /* local_addr().ip() == 127.0.0.1 */ }
#[tokio::test] async fn serves_overlay_index_and_assets() { /* GET /overlay ⇒ 200 text/html ; /overlay/assets/app.js ⇒ 200 ; /overlay/absent.js ⇒ 404 */ }
#[tokio::test] async fn missing_overlay_build_is_503() {}
#[tokio::test] async fn ws_client_gets_hello_then_frames_and_drops() { /* hello v=1 ; publish_frame × 94 ⇒ ~60 frame ; trame avec drop ⇒ message drop */ }
#[tokio::test] async fn settings_are_broadcast() {}
// Review Focus 2
#[tokio::test] async fn clients_are_counted_and_abrupt_disconnect_is_harmless() {
    // 2 clients overlay + 1 preview ⇒ overlay_clients() == 2 ; un client coupé sans fermeture ⇒ 1 en moins de 1 s ; publish continue sans erreur
}
#[tokio::test] async fn slow_client_does_not_block_others() { /* un client qui ne lit pas + 10 000 publish ⇒ l'autre client reçoit le dernier message */ }
// Review Focus 3
#[tokio::test] async fn falls_back_to_next_free_port() { /* port 47900 occupé, plage 47900..=47901 ⇒ port() == 47901 */ }
#[tokio::test] async fn errors_when_all_ports_are_taken() { /* plage 47910..=47911, tous occupés ⇒ Err(NoFreePort(47910, 47911)) */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-server` → FAIL.
- [ ] **Step 3 : implémenter.** Dépendances : `axum` 0.8 (`ws`), `tokio` (`rt-multi-thread`, `macros`, `net`, `sync`, `time`, `signal`), `rust-embed` 8, `serde_json`, `tracing`, `thiserror` ; en dev, `tokio-tungstenite`.
- [ ] **Step 4 : CI.** Ajouter `actions/setup-node@v4` (Node 24) puis `npm ci`, `npm test -w overlay` et `npm run build -w overlay` **avant** les étapes cargo.
- [ ] **Step 5 : run.** `npm run build -w overlay && cargo test --workspace` → PASS ; clippy vert.
- [ ] **Step 6 : commit.** `feat(server): serveur HTTP/WebSocket local et overlay embarqué`.

---

### Task 8 : binaire `psb-dev`

**Files:**
- Create: `tools/psb-dev/{Cargo.toml, src/main.rs}`
- Modify: `Cargo.toml` (membre)

**Interfaces:**
- Consumes : `psb_audio::{WasapiBackend, SystemMediaEvents, SourceId, AudioBackend}`, `psb_engine::{start, EngineConfig, EngineEvent}`, `psb_server::{start, ServerConfig, ServerHandle}`, `psb_core::{Settings, AnalysisSettings}`.
- Produces : la CLI

```
psb-dev --list
psb-dev --source <Exe.exe | system | system:<device_id>> [--port <N>] [--record-trace <FICHIER>]
        [--sensitivity F] [--drop-threshold F] [--smoothing F]
```

- Comportement :
  - `--list` affiche les sources (label, id, active) et indique si la capture par application est disponible.
  - Sinon : démarre le serveur (si `--port` est donné, la plage se réduit à ce seul port), affiche `Overlay OBS : http://127.0.0.1:<port>/overlay`, démarre le moteur (avec `SystemMediaEvents` pour une source application) et relaie :
    - `EngineEvent::Frame` → `publish_frame` ;
    - `Capture` → `set_status` et une ligne de log ;
    - `Media(TrackChanged)` → une ligne de log `morceau : <titre> — <artiste>` ;
    - chaque drop → une ligne `DROP t=… intensité=…`.
  - `Ctrl+C` ⇒ `engine.stop()` (trace écrite) puis `server.shutdown()` ; code de sortie 0.
  - Logs via `tracing-subscriber` sur stderr. **Aucun chemin absolu affiché** : le chemin de trace est montré tel que saisi.
- Dépendances : `clap` (derive), `tokio`, `tracing-subscriber`.

- [ ] **Step 1 : test de la CLI** (`tests/cli.rs`) : `psb-dev --help` sort en 0 et mentionne `--record-trace` ; `--source` vide ⇒ code 2.
- [ ] **Step 2 : run.** `cargo test -p psb-dev` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test --workspace` → PASS.
- [ ] **Step 5 : vérification manuelle (auteur), le jalon J2 :**
  - `npm run build -w overlay` puis `cargo run -p psb-dev -- --source Metrolist.exe`.
  - Dans OBS : Source navigateur, URL affichée, 1920×1080, 60 FPS, « Arrêter la source quand elle n'est pas visible » coché, « Actualiser le navigateur quand la scène devient active » décoché.
  - Musique dans Metrolist : les barres bougent, le cercle pulse sur les kicks, un flash apparaît aux drops. Parler au micro ou jouer un son dans Chrome : aucun effet.
  - Fermer puis relancer Metrolist pendant la capture : logs « source perdue » puis « ré-attachée », et l'overlay repart (Review Focus 1).
  - Recharger la source OBS : l'overlay se reconnecte.
  - Changer de morceau : la ligne `morceau : …` apparaît en moins d'1 s.
  - Consigner les observations dans `docs/notes/<date>-j2-verification.md`.
- [ ] **Step 6 : commit.** `feat(dev): binaire psb-dev (capture live, serveur, enregistrement de traces)`.

---

### Task 9 : J2b, outils de calage

**Files:**
- Modify: `tools/psb-replay/src/main.rs`, `tools/psb-replay/tests/cli.rs`

**Interfaces:**
- Produces : `psb-replay` accepte **plusieurs** entrées et deux options.
  - `--write-trace <SORTIE>` : une seule entrée WAV ⇒ trace équivalente. Avec `--track "Titre|Artiste"`, un `TrackChanged` est inséré à t = 0.
  - `--sweep` (exige `--expect`) : rejoue toutes les entrées pour chaque combinaison `drop_threshold ∈ {0.0, 0.1, …, 1.0}` × `sensitivity ∈ {0.3, 0.5, 0.7}`. Affiche une ligne par combinaison : `dt=0.4 sens=0.5  majeurs 5/5  inattendus 0  optionnels 1/1`, puis la meilleure combinaison : 0 inattendu, puis le plus de majeurs, puis le plus d'optionnels, puis la plus proche des défauts.

- [ ] **Step 1 : écrire les tests.**
  - `write_trace_from_wav_replays_identically` : WAV du scénario classique ⇒ `--write-trace` ⇒ rejouer la trace donne les mêmes lignes `drop` que le WAV.
  - `sweep_reports_every_combination_and_a_best` : deux traces synthétiques (« Loop » à 0:39 et « 3am » à 0:29, construites avec le support) ⇒ 33 lignes de combinaisons et une ligne `meilleure :`.
- [ ] **Step 2 : run.** `cargo test -p psb-replay` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test --workspace` → PASS.
- [ ] **Step 5 : commit.** `feat(tools): psb-replay --write-trace et --sweep pour le calage`.

---

### Task 10 : J2b, fixtures CC0 et calage sur la musique de l'auteur

**Files:**
- Create: `crates/psb-core/tests/fixtures/cc0/*.psbtrace`, `crates/psb-core/tests/fixtures/cc0-tracks.toml`, `tools/psb-replay/tests/fixtures.rs`, `docs/notes/<date>-j2b-calage.md`
- Modify (si le calage l'exige) : `crates/psb-core/src/{drop.rs, beat.rs, settings.rs}` et leurs tests

*Choix de conception :* on versionne des **traces** des morceaux CC0 (environ 1,5 Mo par minute) plutôt que les WAV (environ 5 Mo par minute), qui restent hors du dépôt.

- [ ] **Step 1 : fixtures CC0.** Rechercher 3 morceaux EDM sous licence CC0 avec des drops nets et, si possible, un morceau sans drop. Présenter à l'auteur, pour chacun, titre, auteur, lien de licence, URL et taille. **Ne télécharger qu'après son accord**, dans un dossier temporaire vide hors du dépôt. Noter les instants des drops à l'écoute, sur les 90 premières secondes.
- [ ] **Step 2 :** convertir chaque morceau (`psb-replay x.wav --write-trace … --track "Titre|Auteur"`), puis écrire `cc0-tracks.toml` (même format que `reference-tracks.toml`, avec un champ `source` pour l'URL). Le test `fixtures.rs` rejoue chaque trace avec `--expect` et exige le code 0.
- [ ] **Step 3 : traces de l'auteur** (manuel). Pour chacun des 4 morceaux de référence : lancer `cargo run -p psb-dev -- --source Metrolist.exe --record-trace traces/<nom>.psbtrace`, puis **sélectionner le morceau dans Metrolist, depuis le début**. Le premier instantané ne sert que de référence ; c'est le changement de titre qui marque t = 0. Laisser jouer 90 s, puis `Ctrl+C`. Enregistrer aussi un enchaînement en fondu de deux morceaux, si Metrolist le permet.
- [ ] **Step 4 : balayage.** `psb-replay traces/*.psbtrace crates/psb-core/tests/fixtures/cc0/*.psbtrace --expect … --sweep`, avec le fichier de référence fusionné (morceaux de l'auteur + CC0).
- [ ] **Step 5 : calage.**
  - Si une combinaison passe tout (0 inattendu, tous les majeurs) : elle devient la valeur par défaut des curseurs. Mettre à jour `AnalysisSettings::default()` et le test `settings_mapping_matches_spec`.
  - Sinon : ajuster les constantes de `drop.rs` **dans les plages du spec** (§ 6.3), une à la fois. Après chaque changement, `cargo test --workspace` (les tests synthétiques restent verts), puis un nouveau balayage.
- [ ] **Step 6 : note de calage** : tableau par morceau (attendu / trouvé / écart), valeurs retenues, constantes modifiées et raison, cas non résolus.
- [ ] **Step 7 : run.** `cargo test --workspace`, `npm test -w overlay`, clippy → vert.
- [ ] **Step 8 : commit.** `feat(core): calage du détecteur sur traces réelles et fixtures CC0`.

---

## Fin du plan 2

Critères de sortie :
- `cargo test --workspace` et `npm test -w overlay` sont verts.
- La vérification manuelle J2 dans OBS est consignée.
- Les 4 morceaux de référence et les fixtures CC0 passent `--expect` avec les réglages par défaut, ou les écarts restants sont documentés dans la note de calage.

Ensuite : plan 3 (J3, app Tauri), qui s'appuie sur `psb-engine` et `psb-server`.
