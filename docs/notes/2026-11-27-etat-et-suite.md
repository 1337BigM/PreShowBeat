# État du projet et suite — J2 clôturé

Date : 2026-11-27 · Document de reprise : à lire en premier.

## Documents de référence

- Conception : `docs/specs/2026-11-27-preshowbeat-design.md`
- Plan 1 (J0 + J1, terminé) : `docs/plans/2026-11-27-j0-j1-capture-et-coeur-analyse.md`
- Plan 2 (J2 + J2b, terminé) : `docs/plans/2026-11-27-j2-j2b-prototype-et-calage.md`
- Notes : `docs/notes/2026-11-27-j0-capture.md`, `docs/notes/2026-11-27-j2-verification.md`, `docs/notes/2026-11-27-j2b-calage.md`

## Branches et dépôt

- `main` : J0, J1, J2 et J2b (plan 2 complet, corrections des deux revues comprises). Poussée sur le dépôt privé `origin` (GitHub).
- `j2-prototype` : fusionnée dans `main` (avance rapide) ; locale, peut être supprimée.
- `backup/avant-nettoyage` : sauvegarde locale de l'historique avant le nettoyage du 2026-11-27. Ne pas pousser.
- Règles : messages de commit courts en français, sans ligne d'attribution ; ne pas créer ni modifier README ni LICENSE ; aucun `git push` sans accord ; aucun chemin du profil Windows dans les fichiers, logs ou sorties.

## Fait dans le plan 2 (tâches 0 à 9)

- 0 : dette du plan 1 (en-tête de trace validé, moyennes du détecteur corrigées du biais de démarrage, anneau fixe des beats, `fmt_time`).
- 1–3 : `crates/psb-audio` (types, logique pure, capture WASAPI par application et système, sessions média).
- 4 : `crates/psb-engine` (capture → analyse → trace, file bornée non bloquante).
- 5–7 : protocole v1 et décimation 60 Hz, overlay minimal (`overlay/`), serveur HTTP/WebSocket `crates/psb-server` (127.0.0.1, ports 47800–47809).
- 8 : `tools/psb-dev` ; vérification OBS faite par l'auteur (voir la note J2).
- 9 : `tools/psb-replay --write-trace` et `--sweep`.
- 129 tests Rust + 7 tests de l'overlay au vert (après le calage et les corrections des deux revues).

## À faire, dans l'ordre

### 1. Corrections issues de la revue de code de fin de J2 (avant le calage)

Importantes — **faites** (sélection média en logique pure `MediaFollower`, nouvel essai après échec d'ouverture, sondage des processus dans le thread `psb-watch`, discontinuités comptées via `EngineHandle::discontinuities()`, canal de statut dédié non borné) :
1. `crates/psb-audio/src/windows/media.rs` (fonction `pick`) : le repli « seule session en lecture » s'applique même quand une application cible est désignée. Le spec § 6.1 bis demande d'ignorer le signal si rien ne correspond. Risque : changements de morceau parasites (vidéo Chrome). Correctif : repli seulement pour une source système, remise à zéro du `TrackTracker` quand l'application suivie change, sélection extraite en logique pure et testée.
2. `crates/psb-audio/src/windows/capture.rs` (`run_app`) : si l'ouverture du flux échoue après `WatchEvent::Found`, aucune nouvelle tentative et aucun statut. Correctif : émettre `SourceLost` et recréer le `ReattachWatcher` pour réessayer.
3. Thread de capture :
   - le sondage `sysinfo` tourne dans le thread temps réel ;
   - `BufferInfo` et les discontinuités WASAPI sont ignorés ;
   - `on_status` fait un `send` bloquant dans `crates/psb-engine/src/lib.rs`.

   Correctif : sondage dans un thread séparé, discontinuités comptées, `try_send` ou canal de statut dédié.

Mineures (à garder en tête, surtout avant J3) :
- `/ws` ne vérifie ni `Origin` ni `Host` : à faire avant tout message client.
- `media_session_matches` en « contient » plutôt qu'en préfixe.
- `find_target` non déterministe avec plusieurs processus racines du même exe : garder le PID courant tant qu'il vit.
- `set_status(true)` initial de `psb-dev` peut écraser un `SourceLost`.
- Allocation par bloc sur le thread de capture.
- `Running` jamais émis après `Reattached`.
- Arrêt du serveur avec un client bloqué non testé.
- Fichiers `*.test.ts` hors vérification `tsc`.

### 2. Calage (tâche 10 du plan 2) — **fait**

Voir `docs/notes/2026-11-27-j2b-calage.md` : 8 drops majeurs sur 8 et 1 faux drop connu (Flying Temple, 0:14), réglages par défaut inchangés. Les éléments ci-dessous sont conservés pour mémoire.

Traces de l'auteur (dossier `traces/`, ignoré par Git, ~90 s chacune) :

| Trace | Changement de morceau | État |
|---|---|---|
| `take-me.psbtrace` | à 0,9 s, « Take Me (To The Moon) » — « Ian Asher, D A N N Y » | exploitable |
| `loop.psbtrace` | à 1,2 s, « Loop » — « Jerri » | exploitable |
| `3am.psbtrace` | à 0,9 s, « 3am » — « Łaszewo » | l'artiste publié porte un **Ł** : adapter `crates/psb-core/tests/reference-tracks.toml` (ou rendre la comparaison insensible aux diacritiques) |
| `starly.psbtrace` | **aucun** (seulement « reprise » à 2,0 s : le morceau était déjà chargé) | réenregistrer en sélectionnant d'abord un autre morceau, ou marquer le début sur la reprise |

Morceaux CC0 téléchargés (dossier `cc0-sources/`, ignoré par Git), pack « Free Rhythm Game Music Pack 1 » de Tricks & Traps, licence CC0, https://opengameart.org/content/free-rhythm-game-music-pack-1 :
- `5_flying_temple.wav` (128 BPM, 24,2 Mo)
- `1_ascend.wav` (130 BPM, 40 Mo)
- `7_lost_utopia.wav` (127 BPM, 33 Mo)

Les instants des drops de ces trois morceaux doivent être **notés à l'écoute par l'auteur** (90 premières secondes) avant de les convertir en traces (`psb-replay x.wav --write-trace … --track "Titre|Tricks & Traps"`) et de les versionner avec `cc0-tracks.toml`.

Ensuite : `psb-replay traces/*.psbtrace … --expect … --sweep`, choix des réglages par défaut, note de calage (tâche 10, étapes 4 à 7).

### 3. Clôture de J2 — **faite**

Revue de la branche entière : 4 constats importants corrigés (réarmement en Cooldown borné, PID cible stable, session média reconnue à son titre, sortie système rouverte après une perte ou un changement de sortie par défaut). Fusion dans `main` et push.

Restent ouverts, à traiter avant ou pendant J3 :
- Breakdown qui persiste après un retour des basses non confirmé : une hausse d'énergie ultérieure peut donner un faux drop (défaut antérieur au calage).
- Décimateur figé si le temps des trames recule (nouveau moteur sur le même serveur, au changement de source en J3).
- Statut initial de `psb-dev` qui peut écraser un `SourceLost`.
- `set_settings` bloquant quand la file audio est pleine.
- `/ws` sans vérification de `Origin` ni de `Host` (avant tout message client).
- Journaux formatés dans `psb-engine` au lieu d'événements remontés à l'appelant.
- Vérification manuelle : brancher ou débrancher un casque pendant `psb-dev --source system`.
- Points mineurs de la première revue non repris : `media_session_matches` en « contient », allocation par bloc sur le thread de capture, `Running` jamais émis après `Reattached`, arrêt du serveur avec un client bloqué non testé, `*.test.ts` hors vérification `tsc`.
- Calage des beats (le curseur « Sensibilité » n'agit pas sur les drops).

### 4. Suite

Plan 3 : J3, application Tauri, qui s'appuie sur `psb-engine` et `psb-server`.

## Commandes utiles

```
npm ci
npm run build -w overlay
cargo test --workspace
npm test -w overlay
cargo run -p psb-dev -- --list
cargo run -p psb-dev -- --source Metrolist.exe [--record-trace traces/<nom>.psbtrace]
cargo run -p psb-replay -- <fichiers> [--expect crates/psb-core/tests/reference-tracks.toml] [--sweep]
```
