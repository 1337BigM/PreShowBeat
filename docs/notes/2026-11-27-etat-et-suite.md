# État du projet et suite — J5 codé et revu, fusion à décider

Date : 2026-11-28 · Document de reprise : à lire en premier.

## Documents de référence

- Conception : `docs/specs/2026-11-27-preshowbeat-design.md`
- Plan 1 (J0 + J1, terminé) : `docs/plans/2026-11-27-j0-j1-capture-et-coeur-analyse.md`
- Plan 2 (J2 + J2b, terminé) : `docs/plans/2026-11-27-j2-j2b-prototype-et-calage.md`
- Plan 3 (J3, terminé, fusionné dans `main`) : `docs/plans/2026-11-27-j3-application-tauri.md`
- Conception J4 : `docs/specs/2026-11-27-j4-theme-pulse-design.md`
- Plan 4 (J4, terminé, fusionné dans `main`) : `docs/plans/2026-11-27-j4-theme-pulse.md`
- Conception J5 : `docs/specs/2026-11-28-j5-robustesse-design.md`
- Plan 5 (J5, codé sur la branche `j5`) : `docs/plans/2026-11-28-j5-robustesse.md`
- Notes :
  - `docs/notes/2026-11-27-j0-capture.md` ;
  - `docs/notes/2026-11-27-j2-verification.md` ;
  - `docs/notes/2026-11-27-j2b-calage.md` ;
  - `docs/notes/2026-11-27-j3-verification.md` ;
  - `docs/notes/2026-11-27-j4-verification.md` (retour de démonstration inclus) ;
  - `docs/notes/2026-11-28-j5-verification.md` (mesures mémoire et CPU, liste de contrôle).

## Branches et dépôt

- `main` : J0 à J4. Poussée sur le dépôt privé `origin` (GitHub). La branche `j4` y est fusionnée et supprimée.
- `j5` : plan 5 complet (tâches 1 à 11), créée depuis `main`. Non poussée. Démonstration de l'auteur faite, revue de fin de branche faite et corrigée. Reste la fusion dans `main` sur accord.
- `backup/avant-nettoyage` : sauvegarde locale de l'historique avant le nettoyage du 2026-11-27. Ne pas pousser.
- Règles :
  - messages de commit courts en français, sans ligne d'attribution ;
  - ne pas créer ni modifier README ni LICENSE ;
  - aucun `git push` sans accord ;
  - aucun chemin du profil Windows dans les fichiers, logs ou sorties ;
  - toute nouvelle dépendance est justifiée et validée par l'auteur.

## Fait dans le plan 5 (J5)

- Mémoire privée totale fenêtre ouverte : **340 Mo → 89 à 98 Mo**, aperçu compris (60 à 66 Mo dans le Gestionnaire des tâches). 8 processus → 5.
- Options de WebView2 (`tauri.conf.json`) : sans GPU, GPU et réseau dans le processus principal, JavaScript `--lite-mode`, tas limité.
- Aperçu dessiné dans la page de l'UI (plus d'iframe), avec la même scène que l'overlay d'OBS (`overlay/src/scene.ts`), à la taille du cadre et à 25 i/s (choix de l'auteur).
- UI : seules les valeurs qui changent sont écrites dans la page ; pause réelle fenêtre réduite (signalée par l'app) : 1,8 à 2,6 % de CPU.
- Journal `preshowbeat.log` (rotation, 3 fichiers de 2 Mo au plus, sans chemin ni titre), lien « Journaux » dans l'UI.
- Arrêt chronométré dans le journal et borné à 2,5 s (garde-fou armé dès la demande de fermeture, réglages écrits en premier) ; fermeture mesurée de 0,0 à 0,3 s.
- Repli WebView2 sans recompiler : `PRESHOWBEAT_WEBVIEW=standard` (valeurs par défaut de Tauri).
- `/user/logo` lisible par l'UI (CORS limité aux origines de l'app), lu hors du fil asynchrone.
- Mineurs : révision d'image monotone (`logo_seq`), écritures `sync_all`, libellé de source sans ré-énumération, `psb-replay --beats` sans débordement.
- Outil `tools/measure.ps1` : mémoire et CPU par processus, fermeture, processus résiduels.
- Tests : voir la note de vérification J5 (après la revue).

## Fait dans le plan 4 (J4)

- Réglages visuels : disposition (`circle` ou `bottom`), titre, texte de fin, durée du compte à rebours, mode repos, révision de l'image. Tolérants et validés.
- Compte à rebours tenu par le serveur : message `countdown`, champ `countdown` dans `hello`. Chaque client calcule la fin sur sa propre horloge.
- Image centrale : réduite à 512×512 dans l'UI, recopiée par l'app (`logo.png` dans le dossier de configuration), servie par `/user/logo`.
- Overlay « Pulse » en Canvas 2D : deux dispositions, cercle qui suit les basses, coup sur les beats, halo, particules, onde de choc, tremblement, texte, mode repos. Aperçu à demi-résolution.
- UI : disposition, titre, image, mode repos, compte à rebours (durée, lancer, remise à zéro, état), texte de fin.
- Calage des beats : flux cumulé sur 4 sauts, plancher réglé par la sensibilité. Drops de référence inchangés.
- Revue de fin de branche faite : faux drops au-delà de la sensibilité 0,5, saisies de l'UI et titre long corrigés. Mineurs reportés, listés dans la note J4.
- Démonstration de l'auteur dans OBS faite. Deux retours corrigés : drops francs confirmés en 0,1 s (effet 2 fois plus tôt), barres du cercle 25 % plus amples.
- Tests : 210 tests Rust, 29 de l'overlay et 18 de l'UI.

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

- **CPU** (J5) : environ 9 à 10 % d'un cœur fenêtre ouverte sans musique, aperçu à 25 i/s ; avec musique, non remesuré à 25 i/s (9,2 % à 20 i/s, 13 à 14,5 % à 30 i/s). Le programme Rust seul est à la limite de sa cible de 2 % (0,8 à 2,7 % selon les mesures).
- Breakdown qui persiste après un retour des basses non confirmé : une hausse d'énergie ultérieure peut donner un faux drop (défaut antérieur au calage).
- Drops au ras du seuil (Starly 0:42, Take Me 1:09) : l'onde de choc part environ 0,4 s après le coup qui confirme le drop. Pas de réglage sûr trouvé (note J4).
- Beats : calés en J4. Reste un silence de 2,3 s dans Loop à la sensibilité 0,5, juste avant son breakdown (kicks faibles). Voir la note J4.
- Vérifications manuelles en attente : brancher ou débrancher un casque pendant une capture de la sortie système ; repli Windows 10 vu seulement par les tests (pas de moyen de le forcer sous Windows 11).
- Points mineurs de la première revue, non repris :
  - `media_session_matches` en « contient » ;
  - allocation par bloc sur le thread de capture ;
  - arrêt du serveur avec un client bloqué non testé ;
  - `*.test.ts` hors vérification `tsc`.

## Suite

1. Fin de J5 : fusion de `j5` dans `main` sur accord. Push uniquement sur accord. Mineurs de la revue J5 reportés : voir la note de vérification J5.
2. J6 (publication). Le README et la licence restent à l'auteur : lui proposer le texte. À y faire figurer (demande de l'auteur, 2026-11-28) :
   - seul l'aperçu de l'app tourne à 25 images par seconde ; l'overlay dans OBS (ou un autre logiciel de stream) peut tourner à 60 images par seconde, selon la cadence de la source navigateur ;
   - en cas de page blanche ou de plantage de l'interface sur une machine : lancer avec `PRESHOWBEAT_WEBVIEW=standard` (plus de mémoire, comportement par défaut de WebView2).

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
