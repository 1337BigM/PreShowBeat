# Vérification J5 — robustesse et sobriété

Date : 2026-11-28 · Branche `j5` · Plan : `docs/plans/2026-11-28-j5-robustesse.md` · Conception : `docs/specs/2026-11-28-j5-robustesse-design.md`

## Mesures

Toutes faites avec `tools/measure.ps1`, sur l'exécutable release, sans musique sauf mention contraire.
- « Privée » : mémoire privée engagée, totale (app et processus WebView2).
- « Gestionnaire » : plage de travail privée, la colonne « Mémoire » du Gestionnaire des tâches.
- CPU : moyenne sur 20 s, en % d'un cœur.

| Étape | Privée | Gestionnaire | CPU ouverte | CPU réduite | App Rust | Fermeture |
|---|---|---|---|---|---|---|
| Départ (J4) | 340 Mo | 181 Mo | 19,5 % | 46,9 % | 2,5–3,0 % | 0,3 s, 0 résiduel |
| Options WebView2 (tâche 2, aperçu encore en iframe) | 132 Mo | 93 Mo | 27,2 % | — | 1,7 % | 0,3 s, 0 résiduel |
| Aperçu dessiné dans l'UI (tâche 5) | 98 Mo | 68 Mo | 23,0 % | 24,6 % | 1,9–2,8 % | 0,1 s, 0 résiduel |
| UI sans écritures inutiles, boucle à 30 i/s (tâche 6) | 93 Mo | 64 Mo | 7,8 % | — | 1,1 % | 0,1 s, 0 résiduel |
| Pause fenêtre réduite (tâche 7) | 89–96 Mo | 60–64 Mo | 7,3–13,2 % | 1,8 % | 0,8–2,1 % | 0,2 s, 0 résiduel |

Remarques sur le départ :
- Le CPU fenêtre ouverte varie beaucoup d'une mesure à l'autre (19,5 % ici, 43 à 63 % lors des essais) ; fenêtre réduite, il **monte** (rien ne se met en pause).
- Répartition : GPU 141 Mo, page de l'UI 96 Mo, processus principal de WebView2 36 Mo, iframe de l'aperçu 33 Mo, réseau 13 Mo, app Rust 10 Mo, stockage 7 Mo, plantages 3,5 Mo.

## Options de WebView2 (tâche 2)

- Réglées dans `tauri.conf.json` (`additionalBrowserArgs`) : sans GPU, GPU et réseau fusionnés dans le processus principal, JavaScript `--lite-mode`, tas limité. Les valeurs par défaut de Tauri (`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`) sont reprises.
- 6 processus au lieu de 8 : plus de processus GPU ni réseau séparés.
- 5 lancements de suite : app vivante, UI et aperçu chargés (2 processus de rendu), overlay servi. Capture de la fenêtre : UI complète, aperçu animé.
- Repli : si une option pose problème sur une autre machine, la retirer de cette chaîne. `--in-process-gpu` et `NetworkServiceInProcess2` coûtent environ 14 Mo à elles deux.

## Point de revue après la tâche 7

- Mémoire privée : 89 à 96 Mo (cible ≤ 110 Mo) ; Gestionnaire des tâches : 60 à 64 Mo (objectif < 80 Mo).
- CPU fenêtre réduite : 1,8 % (cible ≤ 3 %). La réduction est bien signalée par l'app (`WindowEvent::Resized`) : pas besoin de sonder l'état.
- CPU fenêtre ouverte, **sans musique** : 7,3 à 13,2 % sur quatre mesures (cible ≤ 10 % avec musique). La mesure avec musique demande l'auteur (lecteur en marche) : faite à la démonstration de la tâche 9.

## Journal (tâche 8)

- `preshowbeat.log` dans le dossier de journaux de l'app ; après 4 lancements, 3 fichiers (`.log`, `.1.log`, `.2.log`).
- Contenu vérifié : démarrage (version, build Windows, capture par application), port de l'overlay, changements d'état de la capture avec le nom de la source, arrêt. Aucun chemin, aucun titre ni artiste.
- `tracing-subscriber` ajouté sans `env-filter` (qui aurait tiré de nouvelles dépendances) : niveau fixé par `PRESHOWBEAT_LOG=debug`.
- Lien « Journaux » dans la barre d'actions : ouvre l'Explorateur sur le dossier (à vérifier par l'auteur).

## Fermeture (tâche 9)

- Chaque arrêt écrit sa durée dans le journal (contrôleur : commandes, capture, réglages ; serveur).
- Enquête : 28 fermetures, dont 10 avec un overlay connecté comme OBS. Sortie du processus en 0,0 à 0,3 s, arrêt interne de 11 à 262 ms, aucun processus résiduel. La fermeture de plus de 15 s vue une fois pendant les essais du 2026-11-28 (variante sans iframe, options passées par variable d'environnement) **ne s'est pas reproduite** : cause non trouvée.
- Garde-fou ajouté quelle que soit la cause : si l'arrêt dépasse 2,5 s, une ligne est écrite dans le journal et le processus se termine. Après la revue de fin de branche : armé dès la demande de fermeture (avant la destruction de WebView2), et les réglages sont écrits avant l'arrêt de la capture (ce n'était pas le cas avant la revue).
- Faux « 12 processus résiduels » sur une fermeture : Windows avait réutilisé un numéro de processus, et des processus étrangers à l'app avaient été pris pour des enfants. `tools/measure.ps1` exige désormais qu'un enfant soit né après son parent.
- Fermeture en plein décompte : à vérifier par l'auteur pendant la démonstration.

## Mesure avec musique (point de revue)

| Variante | Privée | Gestionnaire | CPU ouverte | CPU réduite | App Rust |
|---|---|---|---|---|---|
| Aperçu à 30 i/s | 93–98 Mo | 62–66 Mo | 13,2–14,5 % | 2,6 % | 1,8–2,3 % |
| Essai : aperçu à 20 i/s | 96 Mo | 65 Mo | 9,2 % | — | 1,2 % |

- **Cible CPU fenêtre ouverte (≤ 10 %) manquée à 30 i/s.** Le coût vient du dessin de l'aperçu : processus de rendu 7 à 9 % (JavaScript et dessin sans GPU), processus principal 3 à 4 % (composition).
- **Décision de l'auteur : aperçu à 25 i/s**, sans nouvel essai (attendu entre 9,2 et 13–14,5 %). Cadence moyenne pour que 25 soit tenu sur un écran à 60 Hz (un simple saut d'images y donnerait 20).

## Vérification finale (tâche 11)

Suite complète : `npm ci`, `npm test` (overlay 34 tests, UI 30 tests), deux builds Vite, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (229 tests). Tout vert.

Mesures finales, aperçu à 25 i/s, sans musique (deux mesures) :

| Privée | Gestionnaire | CPU ouverte | CPU réduite | App Rust | Fermeture |
|---|---|---|---|---|---|
| 89–93 Mo | 59–64 Mo | 9,0–10,2 % | 2,2–2,4 % | 2,0–2,7 % | 0,1 s, 0 résiduel |

Critères de sortie (conception § 6) :
- Mémoire privée ≤ 110 Mo : **tenu** (89 à 98 Mo, avec ou sans musique). Gestionnaire < 80 Mo : **tenu** (59 à 66 Mo).
- CPU ouverte ≤ 10 % avec musique : **non vérifié, probablement manqué, accepté par l'auteur.** À 25 i/s, pas de mesure avec musique (l'auteur a choisi 25 sans nouvel essai). Sans musique, on mesure déjà 8,7 à 10,2 %, et la musique ajoutait 1 à 6 points à 30 i/s : on attend environ 11 à 13 %.
- CPU réduite ≤ 3 % : **tenu** (1,8 à 2,6 %).
- Programme Rust < 2 % : **manqué de peu sur certaines mesures** (0,8 à 2,7 %, sans tendance claire avec ou sans musique).
- Fermeture < 3 s, 0 résiduel : **tenu**.

## Liste de contrôle manuelle (conception § 5.8)

| Point | Résultat |
|---|---|
| Ré-attache (Metrolist fermé puis relancé pendant la capture) | OK, vérifié par l'auteur : « Source perdue », puis « Capture active » sans action |
| Repli Windows 10 | Non vérifié à l'écran : aucun moyen de forcer la détection sous Windows 11 sans ajouter une option de développement. Logique couverte par les tests (`supports_app_capture`, build 20348) |
| Port 47800 occupé | OK : overlay sur 47801, URL affichée et copiée à jour |
| Ports 47800 à 47809 occupés | OK : « aucun port libre entre 47800 et 47809 » dans l'en-tête, app utilisable, erreur dans le journal |
| Casque branché ou débranché (capture de la sortie système) | **Non fait** : demande l'auteur |
| Fermeture en plein décompte, OBS connecté | OK, vérifié par l'auteur |
| Lien « Journaux » | OK, vérifié par l'auteur |
| Démonstration de l'auteur (aperçu identique à OBS, deux dispositions, drop, image, décompte, fenêtre réduite) | OK : « Tout va bien » |

## Revue de fin de branche

Faite par un relecteur indépendant : « prêt à fusionner après corrections », aucun point critique. Corrigé, chaque correction avec un test qui échouait avant (ou vérifié en cassant le code) :
- **Réglages écrits après l'arrêt de la capture** : un arrêt lent, coupé par le garde-fou, perdait le dernier réglage. Ils sont maintenant écrits en premier.
- **Aperçu pas tout à fait net** : le tampon était calculé sur le cadre, bordure comprise, et rééchantillonné. Il suit maintenant la zone de contenu du canevas, en pixels réels de l'écran (1:1), y compris à 125 ou 150 %.
- **Tas JavaScript plafonné à 16 Mo sans validation** : le plafond est retiré (mémoire inchangée : 92-93 Mo). **Repli sans recompiler** : la variable `PRESHOWBEAT_WEBVIEW=standard` relance WebView2 avec les seules valeurs par défaut de Tauri (vérifié : processus GPU et réseau séparés revenus, ligne dans le journal). La variable `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` ne remplace pas les options de l'app (vérifié). La fenêtre est désormais créée par le code, pour choisir les options au lancement.
- **Garde-fou armé trop tard** : il est armé dès la demande de fermeture (fenêtre ou « Quitter »), une seule fois.
- **Pause sans test, démarrage pendant une réduction** : la pause passe par un petit module testé (`pause.ts`) ; rien ne démarre si la fenêtre est réduite avant la fin du démarrage.
- Critère CPU avec musique : formulation corrigée ci-dessus.

Suite après corrections : 234 tests Rust, 34 de l'overlay, 36 de l'UI, fmt, clippy et builds verts.

Mesure après corrections (sans musique) : 92 Mo privés, 64 Mo au Gestionnaire, CPU 9,7 % ouverte et 1,9 % réduite, fermeture 0,1 s, 0 résiduel.

Mineurs reportés :
- `/overlay?preview=1` s'annonce comme un client OBS et n'a plus de damier (route que l'UI n'utilise plus) ;
- `blob:` inutile dans `img-src` de la CSP ;
- `logo_seq` pas normalisé au chargement (un fichier de J4 dont l'image a disparu repart à 1) ;
- arrêt forcé par `std::process::exit` (`ExitProcess`), qui pourrait lui-même bloquer ; `TerminateProcess` demanderait une dépendance ;
- un journal tenu ouvert par une visionneuse empêche la rotation, donc tout le journal du lancement ;
- échecs d'écriture des réglages visibles dans le journal seulement à l'arrêt ;
- casque branché ou débranché : vérification de l'auteur à faire.
