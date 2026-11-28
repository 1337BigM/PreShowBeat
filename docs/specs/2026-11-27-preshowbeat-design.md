# PreShowBeat — Document de conception

Date : 2026-11-27 · Statut : validé

## 1. Intention

Animer en temps réel l'écran d'intro (« Starting Soon », 1–2 min) d'un stream Kick / Twitch avec un visuel façon TrapNation (spectre circulaire, pulsations sur les basses, effets sur les drops), réactif à **n'importe quelle musique jouée en direct**, sans pré-analyse.

Premier projet open-source de l'auteur : d'abord pour son propre setup (Windows), publiable sur GitHub avec une release exécutable que d'autres streamers installent sans friction. Gratuit, 100 % local, aucun serveur cloud.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs V1**
- Exécutable Windows léger avec UI propre (pas de console) : choix de la source audio, curseurs (sensibilité, seuil de drop, lissage, couleurs), aperçu live, statut, bouton « Copier l'URL OBS », démarrage/arrêt, quitter.
- Capture de la musique **d'une seule application** (Spotify, navigateur, lecteur…) pour l'isoler du micro, du jeu et des alertes.
- Analyse locale : spectre, basses/médiums/aigus, énergie, beats, drops — avec très peu de faux positifs.
- Overlay HTML/Canvas transparent servi localement, chargé en *Source Navigateur* OBS, alimenté par WebSocket.
- Réglages synchronisés en direct entre l'UI et l'overlay, persistés entre deux lancements.
- Fermer l'app libère toutes les ressources (aucun processus résiduel).
- Release GitHub : installeur Windows produit par CI.

**Non-objectifs V1**
- macOS / Linux (architecture prête, implémentation plus tard).
- Plusieurs thèmes visuels, éditeur de thème, WebGL.
- Mise à jour automatique, signature de code payante.
- Intégration Twitch/Kick (chat, alertes), contrôle d'OBS via obs-websocket.
- Lecture de musique intégrée.

**Anti-objectifs** (ce qui ferait échouer le projet même s'il « marche »)
- Les visuels se figent ou ralentissent quand la fenêtre est réduite / en arrière-plan pendant le live.
- Des drops déclenchés au hasard (début de morceau, pub Spotify, changement de titre) : l'effet perd tout son sens.
- L'utilisateur doit installer un câble audio virtuel, ouvrir une console ou éditer un fichier pour un usage normal.
- Empreinte d'un Electron (> 200 Mo RAM) ou CPU notable pendant un stream.
- Écoute réseau au-delà de la machine (pas d'ouverture sur le LAN, pas d'invite pare-feu).

## 3. Contraintes

- Windows 11 en cible principale. La capture par application exige le build Windows **≥ 20348** (Windows 11). Windows 10 : repli sur capture de tout le système, avec avertissement dans l'UI.
- WebView2 : présent sur Windows 11 ; l'installeur embarque le bootstrapper pour Windows 10.
- Tout reste sur `127.0.0.1`.
- Cœur métier indépendant de l'UI, de l'OS et du réseau (règle de l'auteur) : accès audio, fichiers, horloge derrière des traits.
- Licence open-source, dépôt privé jusqu'à la publication.

## 4. Approches envisagées

| Approche | Pour | Contre | Décision |
|---|---|---|---|
| **A. Tauri 2 + cœur Rust (capture + analyse) + serveur HTTP/WS embarqué + overlay web** | Un seul rendu (l'aperçu de l'UI = la vraie page overlay), UI soignée pour peu d'effort, cœur Rust réutilisable sur d'autres OS, analyse insensible au throttling de la WebView | ~60–100 Mo RAM quand la fenêtre est ouverte (WebView2) | **Retenue** par l'auteur |
| B. Rust + UI native egui | ~20 Mo RAM, aucun navigateur embarqué | Aperçu à réécrire en Rust en doublon de l'overlay, rendu UI plus « outil » | Écartée |
| C. Tauri avec FFT dans l'overlay JS (audio brut envoyé au navigateur) | Moins de Rust | Logique métier dans l'UI, dupliquée entre aperçu et OBS | Écartée |
| D. Plugin OBS natif (C++) | Pas de pont réseau | Plus un logiciel autonome, build par version d'OBS | Écartée |

## 5. Architecture

Un seul processus (le binaire Tauri) contenant :

```
 ┌──────────────────────────── PreShowBeat.exe ─────────────────────────────┐
 │                                                                           │
 │  [Thread capture]          [Thread analyse]          [Runtime tokio]      │
 │  psb-audio (WASAPI)  ──►   psb-core (FFT, drop) ──►  psb-server (axum)    │
 │  événementiel, ~10 ms      trames AnalysisFrame      HTTP + WebSocket     │
 │        ▲                          ▲                    │  127.0.0.1:port   │
 │        │ commandes                │ Settings (watch)   │                   │
 │  ┌─────┴──────────────────────────┴──────────┐         │                   │
 │  │ src-tauri : orchestration, commandes UI,  │         │                   │
 │  │ persistance réglages, cycle de vie        │         │                   │
 │  └─────────────────┬─────────────────────────┘         │                   │
 │                    │ invoke()                          │                   │
 │  [WebView2] UI de contrôle (TS) + aperçu (canvas) ◄────┤ ws://.../ws       │
 └───────────────────────────────────────────────────────┼───────────────────┘
                                                         ▼
                                     OBS Source Navigateur : http://127.0.0.1:port/overlay
```

**Principe clé** : la capture, l'analyse et le serveur ne dépendent pas de la fenêtre. Réduire ou masquer la fenêtre n'a aucun effet sur l'overlay OBS.

### Stack

| Couche | Choix | Raison |
|---|---|---|
| Langage cœur | Rust stable, édition 2024 (MSRV 1.85, imposée par `wasapi`) | Perf, binaire unique, pas de GC |
| Capture | crate `wasapi` (HEnquist) — `new_application_loopback_client(pid, include_tree)` ; repli loopback du périphérique de sortie par défaut | Expose déjà la capture par processus ; vérifier le nom exact de l'API selon la version (0.23 vs `ProcessAudioClient` en 0.26) |
| Énumération des apps | Sessions audio WASAPI (`IAudioSessionManager2`, via `wasapi` ou crate `windows`) + `sysinfo` pour nom/PID racine | Ne lister que les apps qui ont une session audio |
| FFT | `realfft` (sur `rustfft`) | Pur Rust, rapide, FFT réelle |
| Serveur | `axum` 0.8 (feature `ws`) + `tokio` | Léger, WebSocket intégré |
| Assets overlay | `rust-embed` (overlay compilé embarqué dans le binaire) | Un seul fichier à distribuer |
| Sérialisation | `serde`, `serde_json` | Réglages et protocole lisibles |
| Logs | `tracing` + `tracing-appender` vers fichier dans le dossier de données de l'app | Pas de console ; diagnostic pour les issues GitHub |
| Erreurs | `thiserror` (crates), `anyhow` (app) | Standard |
| App | Tauri 2 + `tauri-plugin-single-instance` + `tauri-plugin-clipboard-manager` | Une seule instance = pas de conflit de port |
| Front (UI + overlay) | TypeScript + Vite, **sans framework**, Canvas 2D pour l'overlay | Peu d'écrans, zéro poids inutile, contributions faciles |
| Gestionnaire JS | npm (workspaces) | Rien à installer en plus pour les contributeurs |

## 6. Pipeline audio

### 6.1 Capture (`psb-audio`)

Trait (cœur indépendant de l'OS) :

```rust
pub trait AudioBackend {
    fn list_sources(&self) -> Result<Vec<SourceInfo>>;   // apps actives + "Tout le système"
    fn start(&mut self, source: SourceId, sink: Box<dyn FnMut(&[f32], Timestamp) + Send>) -> Result<()>;
    fn stop(&mut self);
}
```

Implémentation Windows :
- Format demandé : **f32, 48 kHz, stéréo** avec autoconversion (la capture par processus n'accepte pas `GetMixFormat`), puis mixage mono dans le cœur.
- Mode événementiel, buffer ~10 ms, thread dédié avec priorité MMCSS « Pro Audio » si disponible.
- `include_tree = true` sur le **PID racine** de l'application : Spotify et les navigateurs jouent le son depuis un processus enfant.
- Aucun paquet reçu = silence, pas une erreur (la capture par processus ne livre rien si l'app est muette).
- Surveillance : si le processus cible meurt ou redémarre, statut « Source perdue » et ré-attache automatique quand une app du même nom réapparaît.
- `SourceId` persisté par **nom d'exécutable** (ex. `Spotify.exe`), pas par PID.

### 6.1 bis Signal « nouveau morceau » (`psb-audio`, module `media`)

Trait :

```rust
pub trait MediaEvents {
    fn subscribe(&mut self, sink: Box<dyn FnMut(MediaEvent) + Send>) -> Result<()>;
}
pub enum MediaEvent { TrackChanged { app_id: String, title: String, artist: String }, PlaybackPaused, PlaybackResumed }
```

- Implémentation Windows : sessions média système (`Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager`, via la crate `windows`, déjà utilisée). Spotify, YouTube Music (application ou navigateur) et la plupart des lecteurs y publient titre, artiste et état.
- On ne retient que les événements de la session dont l'application correspond à la source capturée. Si rien ne correspond (lecteur qui ne publie pas), on ignore le signal et la détection reste purement audio.
- Le titre et l'artiste ne servent qu'au détecteur et aux logs. Ils ne sont **pas** affichés sur l'overlay en V1.
- Côté cœur, l'événement entre comme une entrée horodatée (`Detector::on_track_changed(t)`), aligné sur le compteur d'échantillons au moment de la réception.

### 6.2 Analyse (`psb-core`)

Entrée : échantillons mono f32 + fréquence d'échantillonnage. **L'horloge est le compteur d'échantillons**, pas l'heure murale : déterministe et testable hors ligne.

- **Fenêtrage** : FFT 2048 points (~43 ms), saut 512 (~10,7 ms), fenêtre de Hann → ~94 analyses/s.
- **Bandes** : 64 bandes logarithmiques de 30 Hz à 16 kHz, en dB, puis :
  - AGC adaptatif : référence = maximum glissant à décroissance lente (~10 s), gelé pendant les silences. Rend le visuel indépendant du volume de l'app.
  - Lissage attaque/relâche par bande (attaque ~10 ms, relâche ~150 ms, réglable via « Lissage »).
- **Agrégats** : `bass` (30–150 Hz), `mid` (150 Hz–2 kHz), `high` (2–16 kHz), `energy` (RMS court terme ~300 ms, normalisé).
- **Beats** : flux spectral positif sur les basses, seuil adaptatif = médiane + k·MAD sur ~1 s (k piloté par « Sensibilité »), période réfractaire 100 ms. Sortie : `beat` (impulsion 0–1 qui décroît).
- **Silence** : < −60 dBFS pendant > 1 s → état `Silence`.

### 6.3 Détection de drop (machine à états explicite, sérialisable)

Un drop est le **retour brutal et massif des basses et de l'énergie après une phase sonore mais pauvre en basses** (breakdown/build-up). Le passage silence → son n'en est pas un.

Grandeurs suivies :
- `B_s` : énergie basses court terme (~250 ms)
- `B_m` : énergie basses moyen terme (~1 s)
- `B_ref` : niveau de basses « normal » du morceau (75e percentile sur ~30 s)
- `E_s` / `E_l` : énergie totale court terme (~500 ms) / long terme (~8 s)
- `part` : part des basses dans le spectre (~500 ms)

```
 WarmUp ──(≥ 5 s de son non silencieux)──► Normal
 n'importe quel état ──(TrackChanged)──► WarmUp   (historiques B_m, B_ref, E_l réinitialisés)
 Normal ──((B_m OU B_s) < 0.45·B_ref pendant ≥ 1 s ET son non silencieux)──► Breakdown
 Breakdown ──(retour confirmé, voir ci-dessous)──► Drop (événement émis, daté du début du retour)
 Breakdown ──(> 30 s sans retour)──► Normal
 Drop ──(immédiat)──► Cooldown (12 s)
 Cooldown ──(B_s < 0.45·B_ref pendant ≥ 0,75 s)──► Breakdown « renforcé » (jusqu'à la fin du Cooldown)
 Cooldown ──► Normal
 n'importe quel état ──(Silence)──► Silence ──(son revenu)──► WarmUp
```

- **Retour confirmé** : il démarre quand `B_s > seuil_drop·B_ref`, puis doit **tenir 0,3 s**. Pendant ce temps :
  - l'énergie reste haute : `E_s/E_l > 1.4` ;
  - les basses dominent : `part ≥ 0,1` ;
  - les basses ne retombent pas sous `0,85·B_ref`. Elles peuvent pulser avec les kicks, mais une montée rythmée par des kicks seuls retombe entre les coups, alors qu'un vrai drop apporte des basses soutenues ;
  - un beat est vu, soit dans la seconde qui précède le retour, soit pendant la confirmation.
- **Breakdown renforcé** (après un réarmement en Cooldown) : le drop n'est accepté que si sa force (`pic de B_s/(seuil·B_ref)` × `E_s/(1,4·E_l)`) vaut au moins **4 fois** celle du drop précédent, **jusqu'à la fin du Cooldown d'origine** ; ensuite c'est un Breakdown ordinaire. Ce cas sert à récupérer un vrai drop survenu juste après une montée prise à tort pour un drop, sans allonger la suppression au-delà des 12 s.
- « Seuil de drop » (UI) pilote `seuil_drop` (plage ~1,1–2,0) ; « Sensibilité » pilote le `k` des beats.
- Chaque drop porte une **intensité 0–1** (amplitude du saut) que l'overlay utilise pour doser l'effet.
- Gardes anti faux positifs : WarmUp après chaque silence (pub, pause) **et à chaque changement de morceau signalé par le lecteur** (fondu enchaîné, lecture sans blanc), Breakdown exigeant du son non silencieux, Cooldown, retour confirmé (basses soutenues + énergie + part des basses + beat). La part des basses est vérifiée **au retour** et non à l'armement : les intros pauvres en basses peuvent armer, la parole et les contenus sans basses ne déclenchent pas.
- Repli sans signal lecteur : un saut brutal et durable du spectre moyen (distance entre profils spectraux sur ~4 s) est traité comme un changement de morceau probable. Moins fiable ; quelques faux drops résiduels sont acceptés dans ce cas.
- WarmUp court (5 s) : un drop placé dès ~0:10 (ex. *Starly (Slowed)*) reste détectable. Pendant le WarmUp, `B_ref` se construit sur l'historique disponible.
- Les seuils ci-dessus sont **calés** sur les traces de l'auteur et les fixtures CC0 (J2b, note `docs/notes/2026-11-27-j2b-calage.md`). Limite connue : un drop précédé d'une intro **totalement** dépourvue de basses n'est pas détecté, car aucun niveau `B_ref` n'existe encore.

### 6.4 Sortie du cœur

```rust
pub struct AnalysisFrame {
    pub t_ms: u64,            // depuis le démarrage de la capture (compteur d'échantillons)
    pub bands: [u8; 64],      // 0–255
    pub bass: f32, pub mid: f32, pub high: f32, pub energy: f32,  // 0–1
    pub beat: f32,            // impulsion 0–1
    pub drop: Option<DropEvent>, // Some uniquement sur la trame du déclenchement
    pub state: DetectorState, // WarmUp | Normal | Breakdown | Cooldown | Silence
}
```

Le cœur ne fait aucun affichage ni log formaté pour l'écran : il retourne des trames et des événements.

## 7. Communication locale et synchronisation des réglages

### 7.1 Serveur (`psb-server`)

- Écoute **uniquement `127.0.0.1`** (pas d'invite du pare-feu Windows). Port par défaut **47800**, essai des 10 suivants si occupé ; le port effectif apparaît dans l'UI et dans l'URL copiée.
- Routes :
  - `GET /overlay` : page overlay (assets embarqués)
  - `GET /overlay?preview=1` : même page (conservée ; depuis J5, l'aperçu de l'app est dessiné dans sa propre page, voir la conception J5, § 5.1)
  - `GET /user/logo` : image choisie par l'utilisateur, recopiée en 512×512 dans le dossier de configuration de l'app (voir la conception J4, § 5.4). Lisible par la page de l'UI de l'app (en-tête CORS pour ses seules origines, comme `/ws`)
  - `GET /ws` : WebSocket
- Envoi des trames à **60 Hz** (décimation des ~94 analyses/s, en gardant les maxima de `beat` et tout `drop`). ~250 octets par trame en JSON → ~15 Ko/s par client.
- Diffusion multi-clients via `tokio::sync::broadcast` (trames) et `tokio::sync::watch` (réglages). Un client lent perd des trames, il ne bloque rien.

### 7.2 Protocole (JSON, versionné)

Serveur → client :
```json
{"type":"hello","v":1,"settings":{...},"status":{...}}
{"type":"frame","t":123456,"b":[...64 entiers...],"bass":0.82,"mid":0.4,"high":0.2,"energy":0.7,"beat":1.0,"state":"normal"}
{"type":"drop","t":123460,"intensity":0.9}
{"type":"settings","settings":{...}}
{"type":"status","capturing":true,"source":"Spotify.exe","clients":2}
{"type":"countdown","state":"running","remaining_ms":95000,"total_ms":120000}
```
`hello` porte aussi l'état du compte à rebours (champ `countdown`). Ajouts de J4 : un client ignore les types et champs inconnus, la version reste 1.
Client → serveur : rien en V1, sauf `{"type":"hello","role":"overlay"|"preview"}` pour compter les clients OBS. Un client dont `v` ne correspond pas affiche un message « version incompatible ».

### 7.3 Réglages

- Source unique de vérité : `Settings` (struct Rust, serde) dans `psb-core`.
  - Réglages d'analyse (sensibilité, seuil de drop, lissage) : appliqués dans le cœur.
  - Réglages visuels (couleurs, texte, logo, compte à rebours, intensité des effets) : seulement relayés à l'overlay.
- Flux : UI → `invoke("update_settings", patch)` → validation dans le cœur → `watch` → diffusion `settings` à tous les clients WS (aperçu compris) → persistance.
- Persistance : `settings.json` dans le dossier de config de l'app, derrière un trait `SettingsStore` (écriture regroupée ~500 ms après le dernier changement).
- L'UI de contrôle lit trames et statut **par le même WebSocket** (vumètre, voyants beat/drop) : un seul canal de données.

### 7.4 Overlay côté navigateur

- Boucle `requestAnimationFrame`, interpolation entre les deux dernières trames, décroissances calculées en temps réel (le visuel reste fluide même avec des trames irrégulières).
- Reconnexion automatique (1 s, puis jusqu'à 5 s).
- App fermée ou capture arrêtée **alors que la page tourne déjà** : l'overlay passe en **mode repos** (animation ambiante lente aux couleurs du thème, texte toujours affiché) ; un réglage permet de choisir « transparent » à la place. Les derniers réglages reçus sont gardés en mémoire de la page pour ce mode.
- *Choix de conception* : l'app est censée tourner pendant l'intro. Si OBS charge la page alors que l'app est fermée, la source reste vide (transparente) : c'est accepté, la scène d'intro n'est pas utilisée hors de ce moment. Pour la même raison, on **ne recommande pas** « Actualiser le navigateur quand la scène devient active » : la page se reconnecte d'elle-même.

## 8. Overlay visuel V1 (thème unique « Pulse »)

Canevas 1920×1080, fond transparent, mise à l'échelle CSS pour d'autres résolutions.

- Spectre circulaire (64 bandes en miroir = 128 barres) autour d'un logo central. Seconde disposition au choix : barres en bas (overlay de J2). Détails : `docs/specs/2026-11-27-j4-theme-pulse-design.md`.
- Logo et cercle qui grossissent avec `bass` ; halo modulé par `energy`.
- Particules dont la vitesse suit `energy`.
- Sur drop : flash, onde de choc, léger tremblement, dosés par `intensity` × curseur « Intensité des effets ».
- Texte « Starting Soon » (modifiable) + **compte à rebours optionnel** (durée réglée dans l'UI, démarré depuis l'UI ; à zéro, texte de fin modifiable, ex. « On y va ! »).
- Couleurs primaire / secondaire choisies dans l'UI.

Réglages OBS recommandés (affichés dans l'UI et le README) : 1920×1080, 60 FPS, « Arrêter la source quand elle n'est pas visible » coché, « Actualiser le navigateur quand la scène devient active » **décoché** (voir § 7.4). Avec « Arrêter la source… » coché, OBS recharge la page à chaque affichage de la scène : l'app doit donc être lancée avant d'afficher la scène d'intro.

## 9. UI de contrôle

Fenêtre unique d'environ 900×640 :

```
┌ PreShowBeat ─────────────────────────────────────────── ● Capture active ┐
│ SOURCE AUDIO                         │  APERÇU                            │
│ [Spotify.exe            ▼] [↻]       │ ┌───────────────────────────────┐ │
│ niveau ▕████████░░░░▏                │ │   (aperçu dessiné, 25 i/s)    │ │
│ ⚠ Windows 10 : tout le système       │ └───────────────────────────────┘ │
│                                       │  Basses ● Beat ● Drop ●  État: Normal
│ ANALYSE                               │                                   │
│ Sensibilité     ──●──────             │  URL OBS : http://127.0.0.1:47800/overlay
│ Seuil de drop   ────●────             │  [ Copier l'URL ]   OBS connecté (1)│
│ Lissage         ───●─────             │                                   │
│ VISUEL                                │  COMPTE À REBOURS [02:00] [▶ Lancer]│
│ Couleurs [■] [■]  Intensité ──●──     │                                   │
│ Texte [Starting Soon      ] Logo [..] │  [ ■ Arrêter la capture ] [ Quitter ]│
└───────────────────────────────────────┴───────────────────────────────────┘
```

Cycle de vie :
- Au lancement : la capture démarre automatiquement sur la dernière source si elle est active, sinon l'utilisateur choisit.
- **Fermer la fenêtre = quitter l'application** (capture, serveur et WebView arrêtés). Pas d'icône dans la barre des tâches en V1.
- Fenêtre réduite : l'UI et l'aperçu se mettent en pause, signalés par l'app (WebView2 ne prévient pas la page) ; capture, serveur et OBS continuent.
- Une seule instance : un second lancement remet la fenêtre existante au premier plan.

Cibles de ressources (revues en J5, voir `docs/specs/2026-11-28-j5-robustesse-design.md`, § 6) :
- mémoire privée totale (app et WebView2) ≤ 110 Mo fenêtre ouverte, aperçu compris ; la cible initiale de 120 Mo est tenue. Plancher constaté de WebView2 : environ 97 Mo sans aperçu ;
- CPU de l'app : environ 10 % d'un cœur fenêtre ouverte (aperçu à 25 i/s, sans GPU), ≤ 3 % fenêtre réduite ; analyse < 2 % d'un cœur ;
- fermeture en moins de 3 s, 0 processus après fermeture.

## 10. Pièges et angles morts

| Piège | Conséquence | Parade |
|---|---|---|
| Capture « tout le système » | Micro (s'il est écouté), jeu, sons Discord, alertes déclenchent les visuels | Capture par application par défaut ; repli système signalé |
| Windows < build 20348 | Pas de capture par application | Détection de version, repli + avertissement, README |
| Navigateur comme source | Tous les onglets mélangés (YouTube + autre son) | Documenter : utiliser un navigateur dédié ou Spotify. Les alertes OBS vivent dans le processus OBS, donc non captées |
| App relancée / PID changé | Plus de son capté | Ré-attache par nom d'exécutable |
| Début de morceau, pub, pause | Faux drop (silence → fort) | État WarmUp après tout silence, Breakdown exige du son |
| Volume de l'app bas ou variable | Visuel mou ou saturé | AGC adaptatif, gelé en silence |
| Latence visuel/son | Le visuel arrive ~40–70 ms après le son | Latence minimisée (buffers courts, 60 Hz, interpolation) + conseil README : décalage de synchro OBS (« Propriétés audio avancées → Décalage de synchronisation ») sur la piste musique, à régler une fois |
| Fenêtre réduite / WebView ralentie | Visuels figés ; CPU gaspillé par l'UI | Rien ne dépend de la WebView (§ 5) ; l'app signale la réduction à l'UI, qui se met en pause (J5) |
| Source navigateur OBS cachée | CPU consommé pour rien | « Arrêter la source quand elle n'est pas visible » |
| Port occupé | Overlay injoignable | Essai de 10 ports, port effectif affiché ; l'URL OBS change alors, statut visible |
| Écoute sur 0.0.0.0 | Invite pare-feu, exposition LAN | Liaison stricte à 127.0.0.1 |
| Exécutable non signé | SmartScreen : « Windows a protégé votre PC » | README avec capture d'écran (« Informations complémentaires → Exécuter quand même ») ; signature hors V1 |
| Antivirus et capture audio | Faux positifs possibles | Build reproductible en CI, sommes SHA-256 dans la release |
| WebView2 absent (Win10 ancien) | L'app ne démarre pas | Bootstrapper WebView2 dans l'installeur NSIS |
| Droits musicaux | DMCA sur Twitch (VOD, live) | Section README : musique libre de droits / sans DMCA recommandée |

## 11. Structure du dépôt

```
PreShowBeat/
├─ Cargo.toml                 # workspace Rust
├─ package.json               # workspaces npm (ui, overlay)
├─ crates/
│  ├─ psb-core/               # analyse, détecteur, Settings, protocole — pur, sans E/S
│  │  └─ tests/fixtures/      # WAV courts libres de droits (CC0) + attentes
│  ├─ psb-audio/              # trait AudioBackend + impl Windows (cfg(windows))
│  └─ psb-server/             # axum, WS, assets embarqués
├─ app/
│  ├─ src-tauri/              # orchestration, commandes, persistance, cycle de vie
│  └─ ui/                     # UI de contrôle (TS + Vite)
├─ overlay/                   # page overlay (TS + Vite, Canvas 2D) → dist embarqué
├─ tools/
│  ├─ psb-replay/             # binaire dev : WAV ou trace → psb-core → rapport/CSV des drops
│  └─ psb-dev/                # binaire dev J2 : capture + serveur sans UI, --record-trace
├─ docs/
├─ .github/workflows/         # ci.yml (tests, clippy, build), release.yml (tauri-action)
├─ .gitignore  LICENSE (MIT)  README.md
```

`psb-core` ne dépend d'aucune crate d'OS, de réseau ou d'UI ; il compile et se teste sur n'importe quel OS.

## 12. Stratégie de test

- `psb-core` : tests unitaires sur signaux synthétiques (sinus par bande, bruit, kick synthétique à 128 BPM, scénario EDM « couplet → breakdown sans basses → drop », silence → morceau fort, pub courte).
- Fixtures WAV réelles (CC0) via `psb-replay` : nombre de drops attendus (± tolérance), zéro drop sur les morceaux sans drop. Exécuté en CI.
- **Traces d'analyse sur la vraie musique de l'auteur** (calage local, hors CI) :
  - Les morceaux ne sont disponibles qu'en streaming (Spotify, YouTube Music). On n'enregistre donc **pas l'audio**, mais une *trace* : par saut d'analyse, les énergies brutes des 64 bandes (avant AGC) et le RMS, plus les événements lecteur (`TrackChanged`, pause). Environ 25 Ko/s ; impossible d'en reconstituer la musique.
  - Le détecteur fonctionne en aval de ces grandeurs : `psb-replay` rejoue une trace avec d'autres seuils, sans réécouter le morceau.
  - Instant zéro du morceau = événement `TrackChanged`. Tolérance de détection ± 1,5 s.
  - Traces stockées hors dépôt (`traces/` ignoré par Git). Seule la table des attentes ci-dessous est versionnée (`crates/psb-core/tests/reference-tracks.toml`).

| Morceau | Drops attendus |
|---|---|
| *Starly (Slowed)* — LONOWN | 0:10 léger (intensité faible, détection souhaitée mais tolérée absente), 0:42 important |
| *Take Me (To The Moon)* — Ian Asher | 0:24,8 important, 1:09 important |
| *Loop* — Jerri | 0:39 |
| *3am* — Łaszewo | 0:29 |

  Critère : tous les drops « importants » détectés, aucun drop hors des instants listés sur la première minute et demie de chaque morceau. Des morceaux enchaînés en fondu sont aussi testés (aucun drop au changement de titre).
- `psb-server` : test d'intégration (client WS de test : réception de `hello`, trames, diffusion de réglages).
- Capture Windows : test manuel guidé (liste de contrôle dans `docs/`), non automatisable en CI.
- Front : `tsc --noEmit` + build Vite en CI.

## 13. Packaging et release

- Bundler Tauri **NSIS**, installation par utilisateur (sans droits admin), bootstrapper WebView2.
- `release.yml` : sur tag `v*`, runner `windows-latest`, `tauri-apps/tauri-action` → release GitHub en brouillon avec l'installeur `.exe` + SHA-256.
- `ci.yml` : sur push/PR, `cargo fmt --check`, `clippy -D warnings`, `cargo test`, build front.
- Versionnage SemVer ; `CHANGELOG.md`.

## 14. Plan d'attaque incrémental

| Jalon | Contenu | Testable par |
|---|---|---|
| **J0 — Spike capture** (jetable) | Binaire dev : capture de Spotify par processus, niveaux affichés. Valide l'API `wasapi` (nom exact, format, `include_tree`) | Lancer Spotify, voir les niveaux bouger, micro ignoré |
| **J1 — Cœur d'analyse** | `psb-core` : FFT, bandes, AGC, beats, détecteur de drop (y compris `on_track_changed`), format de trace + tests synthétiques + `psb-replay` (WAV et traces) | `cargo test`, rapport de drops sur fixtures |
| **J2 — Prototype bout en bout** | `psb-audio` propre (capture + sessions média) + `psb-server` + overlay minimal (barres + flash drop), lancé par un binaire dev sans UI, avec option `--record-trace` | Overlay réactif dans OBS sur de la vraie musique |
| **J2b — Calage** | Enregistrer les traces des 4 morceaux de référence (+ un enchaînement en fondu), ajuster les seuils avec `psb-replay` | Critère du § 12 atteint |
| **J3 — App Tauri** | Fenêtre, choix de source, curseurs, aperçu, statut, copier l'URL, persistance, single-instance, quitter propre | Usage complet sans console |
| **J4 — Thème « Pulse »** | Spectre circulaire (et disposition en bas), logo, particules, effets de drop, texte, compte à rebours, mode repos, calage des beats | Rendu final dans OBS |
| **J5 — Robustesse** | Ré-attache, repli Windows 10, fallback de port, mesures CPU/RAM, logs fichier | Liste de contrôle manuelle, cibles § 9 |
| **J6 — Publication** | CI, release NSIS, README (installation, OBS, synchro, SmartScreen, DMCA), licence, captures | Tag `v1.0.0` → installeur téléchargeable |

## 15. Laissé au builder

- Valeurs exactes des constantes de l'analyse (fenêtres, seuils), à caler sur les fixtures dans les plages indiquées.
- Design graphique détaillé de l'UI de contrôle et du thème « Pulse » (dans l'esprit des maquettes ci-dessus).
- Choix des fixtures audio CC0.
- Détails d'implémentation de l'énumération des sessions audio (crate `wasapi` ou `windows`).
