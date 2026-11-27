# État du projet et suite — J3 terminé

Date : 2026-11-27 · Document de reprise : à lire en premier.

## Documents de référence

- Conception : `docs/specs/2026-11-27-preshowbeat-design.md`
- Plan 1 (J0 + J1, terminé) : `docs/plans/2026-11-27-j0-j1-capture-et-coeur-analyse.md`
- Plan 2 (J2 + J2b, terminé) : `docs/plans/2026-11-27-j2-j2b-prototype-et-calage.md`
- Plan 3 (J3, terminé sur la branche `j3`) : `docs/plans/2026-11-27-j3-application-tauri.md`
- Notes :
  - `docs/notes/2026-11-27-j0-capture.md` ;
  - `docs/notes/2026-11-27-j2-verification.md` ;
  - `docs/notes/2026-11-27-j2b-calage.md` ;
  - `docs/notes/2026-11-27-j3-verification.md`.

## Branches et dépôt

- `main` : J0, J1, J2 et J2b. Poussée sur le dépôt privé `origin` (GitHub).
- `j3` : plan 3 complet, créée depuis `main`. Revue de fin de branche, puis fusion dans `main` sur accord de l'auteur.
- `backup/avant-nettoyage` : sauvegarde locale de l'historique avant le nettoyage du 2026-11-27. Ne pas pousser.
- Règles :
  - messages de commit courts en français, sans ligne d'attribution ;
  - ne pas créer ni modifier README ni LICENSE ;
  - aucun `git push` sans accord ;
  - aucun chemin du profil Windows dans les fichiers, logs ou sorties ;
  - toute nouvelle dépendance est justifiée et validée par l'auteur.

## Fait dans le plan 3 (tâches 1 à 9)

- 1 : `psb-engine` remonte des événements `EngineWarning` au lieu de journaux. `set_settings` passe par un canal de contrôle non bloquant.
- 2 : le décimateur repart quand le temps des trames recule (changement de source). Le statut porte un état explicite `capture` : `stopped`, `starting`, `running` ou `lost`. Le statut initial de `psb-dev` est corrigé.
- 3 : Host vérifié sur toutes les routes et Origin sur `/ws`, avant tout message client. Origines de la WebView autorisées par configuration.
- 4 : réglages tolérants (champs manquants ou inconnus), validés, modifiables par correctif partiel ; `SourceId::to_arg`.
- 5–6 : nouvelle crate `psb-control`, testable sans Tauri :
  - persistance (`settings.json`, écriture regroupée en 500 ms, atomique ; un fichier corrompu est mis de côté en `.bak`) ;
  - contrôleur : source, changement à chaud, réglages, arrêt.
- 7 : app Tauri `app/src-tauri` (crate `preshowbeat`) : serveur, contrôleur, instance unique, arrêt propre, notifications.
- 8 : UI de contrôle `app/ui` (TypeScript sans framework) et pause de l'aperçu quand la fenêtre est cachée.
- 9 : CI (tests et build de l'UI), vérification J3 (démo de l'auteur, contrôles de l'exécutable final).
- Après la revue de fin de branche :
  - commandes de l'UI exécutées dans leur ordre d'arrivée, seul le dernier changement de source appliqué ;
  - cinq correctifs mineurs :
    - un moteur précédent mort ne bloque plus un changement de source ;
    - un fichier de réglages illisible n'est jamais écrasé (`LoadOutcome::Unreadable`) ;
    - un fichier relu est ramené à la version courante ;
    - la liste des sources s'ouvre sur une option vide ;
    - une fermeture tardive de l'ancien WebSocket est ignorée.
- Tests : 172 tests Rust, 8 de l'overlay et 8 de l'UI.

Points ouverts de J2 **clos** par le plan 3 :
- décimateur figé quand le temps recule ;
- `/ws` sans vérification d'Origin ni de Host ;
- `set_settings` bloquant ;
- journaux formatés dans `psb-engine` ;
- statut initial de `psb-dev`.

## Points ouverts

- **Mémoire fenêtre ouverte** : environ 272 Mo privés (app et WebView2).
  - C'est un **anti-objectif franchi** : le spec § 2 cite « Empreinte d'un Electron (> 200 Mo RAM) ». La cible du § 9 (moins de 120 Mo) est aussi manquée.
  - Revenir sous 200 Mo est un **critère de sortie de J5**. Détails et pistes dans la note J3.
- Breakdown qui persiste après un retour des basses non confirmé : une hausse d'énergie ultérieure peut donner un faux drop (défaut antérieur au calage).
- Calage des beats : le curseur « Sensibilité » n'agit pas sur les drops, et le détecteur de beats reste muet sur plusieurs morceaux réels. À faire avec le visuel (J4).
- Vérification manuelle en attente : brancher ou débrancher un casque pendant une capture de la sortie système.
- Points mineurs de la première revue, non repris :
  - `media_session_matches` en « contient » ;
  - allocation par bloc sur le thread de capture ;
  - `Running` jamais émis après `Reattached` ;
  - arrêt du serveur avec un client bloqué non testé ;
  - `*.test.ts` hors vérification `tsc`.

## Suite

1. Plan 4 : J4, thème « Pulse » (spec § 8) :
   - spectre circulaire (64 bandes en miroir) **autour** d'un cercle central ;
   - **image choisie par l'utilisateur dans le cercle** (logo ou photo de profil, route `/user/logo`) ;
   - particules et effets de drop ;
   - texte et compte à rebours ;
   - mode repos.
2. J5 (robustesse, mesures, logs fichier), puis J6 (publication).

### Après la V1 (idée de l'auteur, 2026-11-27)

**Personnalisation complète de l'overlay** :
- disposition des jauges : autour du cercle, en bas ou ailleurs ;
- forme et style des barres ;
- taille et position du cercle et de l'image centrale.

Le spec range « plusieurs thèmes visuels, éditeur de thème » dans les non-objectifs de la V1. L'image dans le cercle et les jauges autour du cercle font en revanche déjà partie de J4. À concevoir après la V1, sur la base du thème « Pulse ».

## Commandes utiles

```
npm ci
npm run build -w overlay
npm run build -w app/ui          # requis avant cargo test (l'app embarque l'UI)
cargo test --workspace
npm test -w overlay
npm test -w app/ui
cargo run -p preshowbeat         # application
cargo build -p preshowbeat --release
cargo run -p psb-dev -- --list
cargo run -p psb-dev -- --source Metrolist.exe [--record-trace traces/<nom>.psbtrace]
cargo run -p psb-replay -- <fichiers> [--expect crates/psb-core/tests/reference-tracks.toml] [--sweep]
```
