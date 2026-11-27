# PreShowBeat — Plan 1 : J0 (spike capture) + J1 (cœur d'analyse)

**Goal:** Valider la capture audio par application sous Windows (spike jetable), puis livrer `psb-core` : une bibliothèque Rust pure qui transforme des échantillons audio en trames d'analyse (spectre, beats, drops), testée sur signaux synthétiques, avec un format de trace et l'outil `psb-replay`.

**Architecture:** Workspace Cargo. `psb-core` ne dépend d'aucune crate d'OS, de réseau ni d'UI. Son pipeline : échantillons mono → `SpectrumAnalyzer` (FFT, saut par saut) → `RawBands` (énergies brutes, aussi le contenu des traces) → `FeatureStage` (AGC, beats, drops) → `AnalysisFrame`. L'horloge est le compteur d'échantillons. Le spike J0 vit hors workspace, dans `spikes/`, ignoré par Git.

**Tech Stack:** Rust stable, édition 2024, `rust-version = "1.85"` ; `realfft`, `serde`, `thiserror` (cœur) ; `hound`, `clap`, `toml`, `serde_json` (outil `psb-replay`) ; `wasapi`, `windows`, `sysinfo` (spike uniquement).

**Spec:** `docs/specs/2026-11-27-preshowbeat-design.md` (§ 6.2, 6.3, 6.4, 11, 12, 14).

**Hors périmètre de ce plan** (plans suivants) : `psb-audio`, `psb-server`, overlay, enregistrement de traces (`--record-trace`, J2) ; heuristique de repli « changement de spectre » et fixtures CC0 (J2b, à caler sur des données réelles) ; `Settings` complet avec réglages visuels (J3).

## Global Constraints

- Windows 11, build ≥ 20348 pour la capture par application (machine de dev : build 26200 ✓).
- `psb-core` : aucune dépendance OS/réseau/UI, aucun `println!` ni log d'écran ; il retourne des valeurs.
- Horloge = compteur d'échantillons ; aucune lecture de l'heure système dans `psb-core`.
- FFT 2048 points, saut 512, fenêtre de Hann ; 64 bandes logarithmiques 30 Hz – 16 kHz.
- Constantes du détecteur (valeurs de départ, § 6.3) : `B_s` 250 ms, `B_m` 2 s, `B_ref` = 75e percentile sur 30 s, `E_s` 500 ms, `E_l` 8 s ; Breakdown si `B_m < 0.45·B_ref` pendant ≥ 2 s avec du son ; Drop si `B_s > seuil_drop·B_ref` ET `E_s/E_l > 1.4` ET beat ; Breakdown abandonné après 30 s ; Cooldown 12 s ; WarmUp 5 s ; silence < −60 dBFS pendant > 1 s.
- Curseurs (0–1) → paramètres : `k_beat = 3.0 − 2.0·sensitivity` ; `seuil_drop = 1.1 + 0.9·drop_threshold` ; `release_ms = 60 + 340·smoothing` ; attaque fixe 10 ms. Défauts : sensitivity 0.5, drop_threshold 0.4, smoothing 0.25.
- Beats : flux spectral positif sur les basses, seuil médiane + k·MAD sur ~1 s, réfractaire 100 ms.
- Nouvelle dépendance = raison donnée dans le message de commit.
- Commits : messages courts en français (`feat(core): …`). Aucun `git push` sans accord.
- Travail sur la branche `j1-coeur-analyse` (créée en tâche 0, après le commit du spec sur `main`).

## Review Focus

1. **Fréquence d'échantillonnage 44,1 kHz** (périphérique ou app non 48 kHz) : mêmes drops et mêmes beats qu'à 48 kHz → test en tâche 6.
2. **Échantillons NaN, ±inf ou > 1.0** (pilote défaillant, saturation) : aucune panique, l'AGC n'est pas empoisonné, les trames redeviennent finies → test en tâche 6.
3. **Musique très faible (−35 dB)** : beats et drop toujours détectés grâce à l'AGC → test en tâche 5.
4. **Découpage arbitraire des blocs** (1 échantillon, 441, 4096…) : trames strictement identiques quelle que soit la taille des blocs → test en tâche 6.
5. **Contenu sans basses** (voix, piano, podcast) : aucun drop, pas de Breakdown permanent qui armerait un faux drop → test en tâche 5.

---

### Task 0 : Outils et squelette du workspace

**Files:**
- Create: `Cargo.toml`, `crates/psb-core/Cargo.toml`, `crates/psb-core/src/lib.rs`, `.gitattributes`
- Modify: `.gitignore` (déjà fait : `spikes/`)

**Interfaces:**
- Produces : workspace avec `members = ["crates/psb-core", "tools/psb-replay"]` (le second ajouté en tâche 8) ; `[workspace.package] edition = "2024", rust-version = "1.85", license = "MIT"`.

- [ ] **Step 1 : (utilisateur) installer les outils.** Rust et les Build Tools C++ sont absents de la machine. L'utilisateur exécute :
  `winget install Rustlang.Rustup`
  `winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`
  puis rouvre le terminal.
- [ ] **Step 2 : vérifier.** Run : `cargo --version` → `cargo 1.85` ou plus récent.
- [ ] **Step 3 : commit du spec sur `main`.** `git add .gitignore docs/specs docs/plans` ; `git commit -m "docs: spec de conception et plan 1"`. Puis `git switch -c j1-coeur-analyse`.
- [ ] **Step 4 : créer le workspace et `psb-core` vide.** `.gitattributes` : `* text=auto eol=lf`.
- [ ] **Step 5 : vérifier.** Run : `cargo build` → succès ; `cargo clippy --all-targets -- -D warnings` → aucun avertissement.
- [ ] **Step 6 : commit.** `chore: workspace Cargo et crate psb-core`.

---

### Task 1 : Spike J0 — capture par application (jetable)

**Files:**
- Create: `spikes/capture-probe/` (projet Cargo autonome, hors workspace, ignoré par Git)
- Create: `docs/notes/2026-11-27-j0-capture.md` (seul livrable versionné)

**Interfaces:**
- Produces : une note qui fixe, pour le plan J2, la version de `wasapi` retenue, le nom exact de l'API de capture par processus, le format obtenu, le comportement d'`include_tree` avec Spotify et YouTube Music, et la faisabilité de l'abonnement aux sessions média.

- [ ] **Step 1 : liste des apps.** Le binaire liste les sessions audio actives (nom d'exécutable, PID, PID racine via `sysinfo`).
- [ ] **Step 2 : capture d'une app.** `capture-probe <NomExe>` : capture par processus sur le PID racine, `include_tree = true`, f32 48 kHz stéréo avec autoconversion, mode événementiel. Affiche le niveau RMS en dBFS toutes les 100 ms.
- [ ] **Step 3 : capture système.** `capture-probe --system` : loopback du périphérique de sortie par défaut, même affichage.
- [ ] **Step 4 : sessions média.** `capture-probe --media` : s'abonne aux sessions média (`GlobalSystemMediaTransportControlsSessionManager`) et affiche app / titre / artiste à chaque changement de morceau, pause et reprise.
- [ ] **Step 5 : vérification manuelle** (l'utilisateur lance l'app) :
  - Spotify joue → les niveaux bougent ; parler au micro, ou jouer un son dans une autre app → aucun effet.
  - Spotify en pause → aucun paquet ou −inf dBFS, sans erreur.
  - Même chose avec YouTube Music, en application et dans le navigateur.
  - `--media` : un passage au morceau suivant affiche le bon titre, y compris en fondu enchaîné.
- [ ] **Step 6 : écrire la note J0** : réponses aux points ci-dessus, extraits de code clés, surprises.
- [ ] **Step 7 : commit.** `docs: conclusions du spike de capture J0`.

---

### Task 2 : Découpage en bandes, downmix, analyse spectrale

**Files:**
- Create: `crates/psb-core/src/{bands.rs, downmix.rs, spectrum.rs}`
- Create: `crates/psb-core/tests/support/mod.rs`, `crates/psb-core/tests/spectrum.rs`
- Modify: `crates/psb-core/Cargo.toml` (ajout de `realfft` : FFT réelle en pur Rust)

**Interfaces:**
- Produces :
  - `pub const N_BANDS: usize = 64; pub const FFT_SIZE: usize = 2048; pub const HOP: usize = 512;`
  - `pub struct BandLayout { pub ranges: Vec<std::ops::Range<usize>>, pub centers_hz: Vec<f32> }` ; `BandLayout::new(sample_rate: u32) -> Self` ; `BandLayout::indices_between(&self, lo_hz: f32, hi_hz: f32) -> std::ops::Range<usize>` (bandes dont le centre est dans l'intervalle).
  - `pub fn downmix_interleaved(input: &[f32], channels: u16, out: &mut Vec<f32>)`
  - `#[derive(Clone, Debug, PartialEq)] pub struct RawBands { pub energies: [f32; N_BANDS], pub rms: f32 }` (puissance linéaire par bande, RMS de la fenêtre)
  - `pub struct SpectrumAnalyzer` ; `new(sample_rate: u32) -> Self` ; `push(&mut self, mono: &[f32], on_hop: impl FnMut(&RawBands))`
  - Support de test (`tests/support/mod.rs`, utilisé par toutes les tâches suivantes) : `SR: u32 = 48_000`, `sine(freq, secs, amp)`, `noise(secs, amp, seed)` (LCG déterministe), `band_noise(secs, lo_hz, hi_hz, amp, seed)` (somme de 40 sinus de fréquences tirées dans la bande), `kicks(bpm, secs, amp)` (sinus 55→45 Hz, décroissance 150 ms), `silence(secs)`, `mix(&[&[f32]]) -> Vec<f32>`, `concat(Vec<Vec<f32>>) -> Vec<f32>`, `gain_db(&mut [f32], db)`, et les sections `edm_verse(secs)`, `edm_breakdown(secs)`, `edm_drop(secs)`, définies au Step 1.

- [ ] **Step 1 : écrire les tests.** Les sections : `edm_verse` = kicks 128 BPM amp 0.5 + `sine(55, 0.3)` + hats `band_noise(6000–12000, 0.05)` ; `edm_breakdown` = pads `band_noise(300–2000, 0.2)` + hats ; `edm_drop` = kicks amp 0.7 + `sine(55, 0.45)` + hats.

```rust
#[test] fn layout_has_64_contiguous_nonempty_bands() {
    let l = BandLayout::new(48_000);
    assert_eq!(l.ranges.len(), 64);
    for w in l.ranges.windows(2) { assert_eq!(w[0].end, w[1].start); }
    assert!(l.ranges.iter().all(|r| r.end > r.start));
    assert!(l.centers_hz[0] >= 30.0 && *l.centers_hz.last().unwrap() <= 16_000.0 * 1.05);
}
#[test] fn sine_1khz_peaks_in_band_containing_1khz() { /* bande d'énergie max ⇒ centers_hz ∈ [900, 1100] */ }
#[test] fn one_second_yields_90_hops() { /* 48 000 échantillons ⇒ (48000-2048)/512+1 = 90 appels à on_hop */ }
#[test] fn silence_gives_zero_energy_and_rms() {}
#[test] fn downmix_stereo_averages_channels() { /* [1.0, 0.0, 0.5, 0.5] ⇒ [0.5, 0.5] */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test spectrum` → FAIL (types absents).
- [ ] **Step 3 : implémenter.** Bords log entre 30 et 16 000 Hz, convertis en bins (`df = sr/FFT_SIZE`). Chaque bande prend au moins un bin ; quand le bord log tombe dans un bin déjà pris, on décale vers le haut. Énergie = somme de |X|² normalisée. `SpectrumAnalyzer` garde un tampon circulaire de 2048 échantillons et émet un `RawBands` tous les 512 échantillons, une fois le tampon plein.
- [ ] **Step 4 : run.** `cargo test -p psb-core` → PASS.
- [ ] **Step 5 : commit.** `feat(core): bandes log, downmix et analyse spectrale`.

---

### Task 3 : Trames, réglages d'analyse, AGC et agrégats

**Files:**
- Create: `crates/psb-core/src/{frame.rs, settings.rs, agc.rs}`, `crates/psb-core/tests/agc.rs`
- Modify: `crates/psb-core/Cargo.toml` (ajout de `serde` avec `derive` : trames et réglages sérialisables pour le protocole)

**Interfaces:**
- Produces :
  - `frame.rs` (spec § 6.4) : `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct AnalysisFrame { pub t_ms: u64, pub bands: [u8; N_BANDS], pub bass: f32, pub mid: f32, pub high: f32, pub energy: f32, pub beat: f32, pub drop: Option<DropEvent>, pub state: DetectorState }` ; `pub struct DropEvent { pub t_ms: u64, pub intensity: f32 }` ; `#[serde(rename_all = "lowercase")] pub enum DetectorState { WarmUp, Normal, Breakdown, Cooldown, Silence }` (`WarmUp` sérialisé `"warmup"`).
  - `settings.rs` : `#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)] pub struct AnalysisSettings { pub sensitivity: f32, pub drop_threshold: f32, pub smoothing: f32 }` + `Default` (0.5 / 0.4 / 0.25) ; `fn clamped(self) -> Self` (borne à 0–1) ; `fn k_beat(&self) -> f32`, `fn drop_ratio(&self) -> f32`, `fn release_ms(&self) -> f32` (formules des Global Constraints).
  - `agc.rs` : `pub struct Agc` ; `new(hop_secs: f32, settings: &AnalysisSettings) -> Self` ; `process(&mut self, raw: &RawBands, layout: &BandLayout, silent: bool) -> AgcOut` ; `pub struct AgcOut { pub bands: [u8; N_BANDS], pub bass: f32, pub mid: f32, pub high: f32, pub energy: f32 }`. Agrégats = moyennes des bandes normalisées, via `indices_between(30,150)`, `(150,2000)`, `(2000,16000)` ; `energy` = RMS court terme (~300 ms) normalisé.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn settings_mapping_matches_spec() {
    let s = AnalysisSettings::default();
    assert!((s.k_beat() - 2.0).abs() < 1e-6);
    assert!((s.drop_ratio() - 1.46).abs() < 1e-6);
    assert!((s.release_ms() - 145.0).abs() < 1e-3);
    assert_eq!(AnalysisSettings { sensitivity: 7.0, ..s }.clamped().sensitivity, 1.0);
}
#[test] fn output_is_loudness_invariant_after_settling() {
    // même edm_verse(12 s) à 0 dB et à −20 dB : moyenne de `bass` sur les 2 dernières secondes à ±15 % près
}
#[test] fn reference_is_frozen_during_silence() {
    // edm_verse(10) + silence(5) + edm_verse(2) : `bass` de la première seconde après le silence ≤ 1.2 × la valeur avant le silence
}
#[test] fn release_follows_smoothing() {
    // sur un kick isolé, le temps pour que `bass` passe sous 10 % du pic est plus long avec smoothing 1.0 qu'avec 0.0
}
#[test] fn frame_serializes_state_lowercase() { /* serde_json en dev-dependency : "warmup", "breakdown" */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test agc` → FAIL.
- [ ] **Step 3 : implémenter.** Référence par bande en dB = maximum glissant à décroissance lente (~10 s), gelé quand `silent`. Normalisation sur une plage de 60 dB sous la référence, puis attaque 10 ms / relâche `release_ms`, puis quantification en u8.
- [ ] **Step 4 : run.** `cargo test -p psb-core` → PASS.
- [ ] **Step 5 : commit.** `feat(core): AGC, lissage et agrégats basses/médiums/aigus`.

---

### Task 4 : Détection des beats

**Files:**
- Create: `crates/psb-core/src/beat.rs`, `crates/psb-core/tests/beat.rs`

**Interfaces:**
- Consumes : `RawBands`, `BandLayout`, `AnalysisSettings::k_beat`.
- Produces : `pub struct BeatDetector` ; `new(hop_secs: f32) -> Self` ; `process(&mut self, raw: &RawBands, layout: &BandLayout, k: f32) -> BeatOut` ; `pub struct BeatOut { pub onset: bool, pub pulse: f32 }` (`pulse` vaut 1.0 à l'onset, puis décroît vers 0 en ~200 ms).

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn counts_kicks_at_120_bpm() { /* kicks(120, 10 s) : onsets sur [1 s, 10 s] = 18 ± 1 */ }
#[test] fn no_onsets_on_steady_tone_or_noise() { /* sine(55, 10 s) puis noise(10 s) : 0 onset après 1 s */ }
#[test] fn refractory_blocks_double_triggers() { /* deux onsets jamais à moins de 100 ms */ }
#[test] fn higher_sensitivity_finds_more_onsets_on_soft_kicks() { /* kicks à −30 dB + noise : onsets(k=1.0) ≥ onsets(k=3.0) */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test beat` → FAIL.
- [ ] **Step 3 : implémenter.** Flux = somme des différences positives d'énergie en log (dB) entre deux sauts, sur les bandes `indices_between(30, 150)`. Historique d'environ 1 s (94 valeurs). Seuil = médiane + k·MAD (avec un plancher pour éviter MAD = 0). Réfractaire de 100 ms.
- [ ] **Step 4 : run.** `cargo test -p psb-core` → PASS.
- [ ] **Step 5 : commit.** `feat(core): détection de beats par flux spectral`.

---

### Task 5 : Détecteur de drop (machine à états)

**Files:**
- Create: `crates/psb-core/src/drop.rs`, `crates/psb-core/tests/drop.rs`

**Interfaces:**
- Consumes : `RawBands`, `BandLayout`, `BeatOut`, `AnalysisSettings::drop_ratio`, `DetectorState`, `DropEvent`.
- Produces : `pub struct DropDetector` ; `new(hop_secs: f32) -> Self` ; `process(&mut self, t_ms: u64, raw: &RawBands, layout: &BandLayout, beat: &BeatOut, ratio: f32) -> DropOut` ; `on_track_changed(&mut self)` (retour en WarmUp, remise à zéro des historiques `B_m`, `B_ref`, `E_l`) ; `pub fn is_silent(&self) -> bool` ; `pub struct DropOut { pub state: DetectorState, pub drop: Option<DropEvent> }`.
- Les tests passent par `Analyzer` (tâche 6). Cette tâche crée donc aussi le squelette `crates/psb-core/src/analyzer.rs`, celui de l'Interfaces de la tâche 6, pour que les scénarios tournent de bout en bout.

- [ ] **Step 1 : écrire les tests** avec un helper `run(samples, track_changes_s: &[f32]) -> Vec<AnalysisFrame>` dans `support`, qui pousse par blocs de 480 échantillons et appelle `on_track_changed` aux instants donnés, et `drops(&frames) -> Vec<f32>` (secondes).

```rust
#[test] fn classic_edm_structure_gives_one_drop_at_return() {
    // edm_verse(20) + edm_breakdown(8) + edm_drop(10) ⇒ drops == [t] avec |t − 28.0| ≤ 1.5
}
#[test] fn silence_then_loud_start_is_not_a_drop() { /* silence(3) + edm_drop(20) ⇒ 0 drop */ }
#[test] fn ad_break_is_not_a_drop() { /* edm_verse(20) + silence(2) + edm_drop(10) ⇒ 0 drop */ }
#[test] fn crossfade_with_track_change_signal_is_not_a_drop() {
    // edm_verse(15) + edm_breakdown(10) + edm_drop(15), on_track_changed à 25.0 ⇒ 0 drop
}
#[test] fn cooldown_suppresses_second_drop() {
    // verse(20) + breakdown(4) + drop(2) + breakdown(4) + drop(10) ⇒ 1 drop (le second tombe 6 s après le premier)
}
#[test] fn breakdown_times_out_after_30s() { /* verse(20) + breakdown(35) + drop(10) ⇒ 0 drop */ }
#[test] fn stronger_return_gives_higher_intensity() {
    // même scénario, edm_drop à +6 dB vs +0 dB ⇒ intensity(+6) > intensity(+0), toutes deux dans [0, 1]
}
#[test] fn state_sequence_is_observable() {
    // scénario classique : on rencontre WarmUp → Normal → Breakdown → Cooldown → Normal, dans cet ordre
}
// Review Focus 3 et 5
#[test] fn quiet_music_still_drops() { /* scénario classique à −35 dB ⇒ 1 drop à 28 s ± 1,5 */ }
#[test] fn content_without_bass_never_drops() { /* band_noise(300–3000, 0.3, 60 s) modulé à 2 Hz ⇒ 0 drop */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test drop` → FAIL.
- [ ] **Step 3 : implémenter** la machine du spec § 6.3, avec les constantes des Global Constraints. Les durées sont comptées en sauts (`hop_secs`). `B_s`, `B_m`, `E_s` et `E_l` sont des moyennes exponentielles de constantes de temps données. `B_ref` = 75e percentile d'un anneau de `B_s` échantillonné à ~10 Hz sur 30 s, recalculé tous les 10 sauts. « Son présent » = non silencieux. Après un abandon de Breakdown (30 s), pas de nouveau Breakdown tant que `B_m` n'est pas repassé au-dessus de `0.45·B_ref`. L'intensité, bornée entre 0 et 1, croît avec `B_s/(ratio·B_ref)` et `E_s/E_l` : formule libre, tant qu'elle passe le test d'intensité.
- [ ] **Step 4 : run.** `cargo test -p psb-core` → PASS. Si le scénario classique échoue, ajuster les constantes de départ dans les plages du spec et noter l'écart dans le commit.
- [ ] **Step 5 : commit.** `feat(core): détecteur de drop à états avec gardes anti faux positifs`.

---

### Task 6 : Façade `Analyzer` et robustesse

**Files:**
- Modify: `crates/psb-core/src/{analyzer.rs, lib.rs}`
- Create: `crates/psb-core/tests/analyzer.rs`

**Interfaces:**
- Consumes : tâches 2 à 5.
- Produces (API publique du cœur, utilisée par J2) :
  - `pub struct Analyzer` ; `new(sample_rate: u32, settings: AnalysisSettings) -> Self`
  - `push_samples(&mut self, mono: &[f32], on_hop: impl FnMut(&RawBands, &AnalysisFrame))`
  - `process_raw(&mut self, raw: &RawBands) -> AnalysisFrame` (rejoue une trace ; incrémente l'horloge d'un saut)
  - `on_track_changed(&mut self)` ; `set_settings(&mut self, s: AnalysisSettings)` (appliqué au saut suivant, sans remise à zéro)
  - `t_ms` = index de saut × `HOP` × 1000 / `sample_rate`

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn chunk_size_does_not_change_output() { // Review Focus 4
    // scénario classique poussé par blocs de 1, 441, 480 et 4096 échantillons ⇒ Vec<AnalysisFrame> identiques
}
#[test] fn works_at_44100() { // Review Focus 1
    // scénario classique généré à 44 100 Hz ⇒ 1 drop à 28 s ± 1,5 ; onsets de kicks(120,10) = 18 ± 1
}
#[test] fn non_finite_samples_do_not_poison_state() { // Review Focus 2
    // 0,5 s de NaN/inf/±4.0 au milieu d'edm_verse ⇒ aucune panique ; toutes les trames après +1 s ont des champs finis ; le drop du scénario classique est toujours détecté
}
#[test] fn identical_input_gives_identical_frames() {}
#[test] fn process_raw_matches_push_samples() {
    // RawBands récupérés via on_hop, rejoués dans un second Analyzer avec process_raw ⇒ mêmes trames
}
#[test] fn settings_change_applies_without_reset() { /* set_settings en cours de route : l'état n'est pas WarmUp */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test analyzer` → FAIL.
- [ ] **Step 3 : implémenter.** Tout échantillon non fini est remplacé par 0 et tout échantillon est borné à [−1, 1], à l'entrée de `push_samples`. `process_raw` et `push_samples` passent par la même fonction interne de traitement d'un saut.
- [ ] **Step 4 : run.** `cargo test -p psb-core` puis `cargo clippy -p psb-core --all-targets -- -D warnings` → PASS, 0 avertissement.
- [ ] **Step 5 : commit.** `feat(core): façade Analyzer, robustesse aux entrées invalides`.

---

### Task 7 : Format de trace

**Files:**
- Create: `crates/psb-core/src/trace.rs`, `crates/psb-core/tests/trace.rs`
- Modify: `crates/psb-core/Cargo.toml` (ajout de `thiserror` : erreurs typées du lecteur de traces)

**Interfaces:**
- Produces :
  - `pub struct TraceHeader { pub sample_rate: u32, pub hop: u32, pub n_bands: u16 }`
  - `pub enum TraceRecord { Hop(RawBands), TrackChanged { title: String, artist: String }, Paused, Resumed }`
  - `pub struct TraceWriter<W: std::io::Write>` ; `new(w: W, h: &TraceHeader) -> std::io::Result<Self>` ; `write(&mut self, r: &TraceRecord) -> std::io::Result<()>` ; `finish(self) -> std::io::Result<W>`
  - `pub struct TraceReader<R: std::io::Read>` ; `new(r: R) -> Result<(Self, TraceHeader), TraceError>` ; `next_record(&mut self) -> Result<Option<TraceRecord>, TraceError>`
  - `#[derive(thiserror::Error, Debug)] pub enum TraceError { Io(std::io::Error), BadMagic, UnsupportedVersion(u16), BandCountMismatch(u16), Truncated, BadTag(u8) }`
- Format binaire, little-endian : en-tête `b"PSBT"`, version `u16 = 1`, `sample_rate u32`, `hop u32`, `n_bands u16`. Chaque enregistrement commence par un tag `u8` : 0 = Hop (64 × f32 + rms f32) ; 1 = TrackChanged (titre puis artiste, chacun `u16` longueur + UTF-8) ; 2 = Paused ; 3 = Resumed. Environ 25 Ko/s à 48 kHz.

- [ ] **Step 1 : écrire les tests.**

```rust
#[test] fn roundtrip_preserves_all_records() {}
#[test] fn rejects_bad_magic_and_future_version() {}
#[test] fn truncated_record_is_an_error_not_a_panic() {}
#[test] fn replaying_a_trace_reproduces_frames() {
    // push_samples avec un TraceWriter branché sur on_hop (+ TrackChanged à 25 s) → relecture avec
    // process_raw / on_track_changed ⇒ mêmes trames qu'en direct
}
#[test] fn rate_is_about_25_kb_per_second() { /* 10 s ⇒ taille dans [230 Ko, 260 Ko] */ }
```

- [ ] **Step 2 : run.** `cargo test -p psb-core --test trace` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 : run.** `cargo test -p psb-core` → PASS.
- [ ] **Step 5 : commit.** `feat(core): format de trace d'analyse versionné`.

---

### Task 8 : Outil `psb-replay` et morceaux de référence

**Files:**
- Create: `tools/psb-replay/{Cargo.toml, src/main.rs, src/reference.rs}`, `crates/psb-core/tests/reference-tracks.toml`, `tools/psb-replay/tests/cli.rs`
- Modify: `Cargo.toml` (membre `tools/psb-replay`)

**Interfaces:**
- Consumes : `Analyzer`, `TraceReader`, `AnalysisSettings`, `downmix_interleaved`.
- Produces :
  - CLI : `psb-replay <FICHIER.wav|FICHIER.psbtrace> [--sensitivity F] [--drop-threshold F] [--smoothing F] [--csv SORTIE.csv] [--expect reference-tracks.toml]`
  - Sortie standard : une ligne par drop, `drop  t=00:28.3  intensity=0.72`. Avec `--expect`, pour chaque `TrackChanged` dont le titre correspond, un verdict par drop attendu (`OK` / `MANQUÉ` / `optionnel absent`) et la liste des drops inattendus dans les 90 premières secondes. Code de sortie 1 si un drop « major » est manqué ou s'il y a un drop inattendu.
  - CSV : `t_ms,bass,mid,high,energy,beat,state,drop_intensity`.
  - `reference.rs` : `pub struct ReferenceTrack { pub title: String, pub artist: String, pub drops: Vec<ExpectedDrop> }` ; `pub struct ExpectedDrop { pub at_s: f32, pub kind: DropKind, pub optional: bool }` ; `pub enum DropKind { Light, Major }` ; `fn parse_mmss(&str) -> Result<f32, String>` ; tolérance ± 1,5 s.
- Dépendances : `hound` (lecture WAV), `clap` derive (arguments), `toml` + `serde` (fichier d'attentes). Uniquement dans cet outil de dev, rien côté cœur.

`reference-tracks.toml` (données de l'auteur, spec § 12) :

```toml
[[track]]
title = "Starly (Slowed)"
artist = "LONOWN"
drops = [ { at = "0:10", kind = "light", optional = true }, { at = "0:42", kind = "major" } ]

[[track]]
title = "Take Me (To The Moon)"
artist = "Ian Asher"
drops = [ { at = "0:24", kind = "major" } ]

[[track]]
title = "Loop"
artist = "Jerri"
drops = [ { at = "0:39", kind = "major" } ]

[[track]]
title = "3am"
artist = "Laszewo"
drops = [ { at = "0:29", kind = "major" } ]
```

- [ ] **Step 1 : écrire les tests.** Unitaires `parse_mmss("0:42") == 42.0` et `parse_mmss("1:05.5") == 65.5`. Le fichier toml d'exemple se parse avec 4 morceaux. Test CLI : un WAV généré dans un dossier temporaire avec le scénario classique (`hound` en écriture) → la sortie contient une ligne `drop  t=00:2`, et le code de sortie vaut 0.
- [ ] **Step 2 : run.** `cargo test -p psb-replay` → FAIL.
- [ ] **Step 3 : implémenter.** Un WAV stéréo est mixé en mono, et les WAV entiers sont convertis en f32. La comparaison `--expect` ne fonctionne que sur une trace, car un WAV ne contient pas d'événement `TrackChanged`.
- [ ] **Step 4 : run.** `cargo test --workspace` → PASS.
- [ ] **Step 5 : commit.** `feat(tools): psb-replay et morceaux de référence`.

---

### Task 9 : Intégration continue

**Files:**
- Create: `.github/workflows/ci.yml`

- [ ] **Step 1 : écrire le workflow.** Déclenché sur push et PR, runner `windows-latest`, `dtolnay/rust-toolchain@stable` avec `rustfmt` et `clippy`, cache `Swatinem/rust-cache@v2`. Étapes : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- [ ] **Step 2 : vérifier en local** les trois commandes → succès. Le workflow tournera au premier push (pas avant l'accord de l'utilisateur).
- [ ] **Step 3 : commit.** `ci: fmt, clippy et tests sur Windows`.

---

## Fin du plan 1

Critères de sortie :
- `cargo test --workspace` est vert.
- La note J0 répond à toutes les questions de la tâche 1.
- `psb-replay` détecte le drop du scénario synthétique.

Ensuite, plan 2 (J2 + J2b), écrit à partir de la note J0 : `psb-audio`, `psb-server`, overlay minimal, `psb-dev --record-trace`, calage sur les 4 morceaux de référence, heuristique de repli et fixtures CC0.
