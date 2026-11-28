# J5 — Robustesse et sobriété : conception

Date : 2026-11-28 · Statut : validé · Complète le spec principal (`docs/specs/2026-11-27-preshowbeat-design.md`, § 2, § 9, § 10, § 14).

## 1. Intention

L'auteur trouve que l'app consomme trop de RAM pour une app majoritairement en Rust : 272 Mo notés en J3, 342 Mo mesurés à l'identique sur J4. J5 doit la rendre **sobre** sans rien retirer de visible, en particulier **l'aperçu en direct intégré à l'UI**, que l'auteur veut garder dans tous les cas. Le jalon J5 du spec (« Robustesse ») couvre aussi un journal écrit dans un fichier, les mesures CPU et RAM, et une vérification manuelle de la ré-attache, du repli Windows 10 et des ports de secours.

### 1.1 Constat (essais jetables du 2026-11-28, fenêtre ouverte, sans musique)

Mesures sur `preshowbeat.exe` et tous ses processus WebView2. « Privée » = mémoire privée engagée ; « Gestionnaire » = plage de travail privée, la colonne « Mémoire » du Gestionnaire des tâches.

| Variante | Privée | Gestionnaire | CPU (% d'un cœur) |
|---|---|---|---|
| App actuelle | 337–342 Mo | 175 Mo | 43–63 % |
| Sans GPU, `--lite-mode` (aperçu en iframe) | 155 Mo | 106 Mo | 67 % |
| Idem, sans l'aperçu | 112 Mo | 73 Mo | 29 % |
| + GPU et réseau fusionnés dans le processus principal, tas JS limité, sans aperçu | **97 Mo** | **66 Mo** | non mesuré |

Répartition de l'app actuelle (privée) : GPU 146–155 Mo, page de l'UI 96 Mo, processus principal de WebView2 36 Mo, iframe de l'aperçu 30–39 Mo, réseau 13 Mo, **programme Rust 10 Mo**, stockage 7 Mo, gestion des plantages 3,5 Mo.

Causes trouvées :
- **Le GPU de WebView2** (environ 150 Mo) : coupé, le dessin passe sur le processeur.
- **La compilation JavaScript à la volée** : `--lite-mode` fait passer la page de l'UI de 96 à 31 Mo.
- **L'iframe de l'aperçu** : un processus de rendu de plus (environ 35 Mo) et des surfaces GPU.
- **L'UI redessine ses indicateurs 60 fois par seconde**, même quand rien ne change (textes, largeurs, classes) : 29 % d'un cœur à elle seule, sans aperçu.
- **Fenêtre réduite, rien ne se met en pause** : la page n'est jamais prévenue (`visibilitychange` ne part pas), l'UI et l'aperçu continuent.
- Une fermeture a mis plus de 15 s sur un des essais (une seule fois sur une douzaine).

Plancher constaté avec WebView2 : environ 97 Mo privés sans aperçu (processus principal 41–44 Mo, rendu 32–36 Mo, Rust 10 Mo, stockage 7 Mo, plantages 3 Mo). Descendre sous 80 Mo privés demanderait une UI native sans WebView.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs**
- **Aperçu en direct dessiné dans la page de l'UI**, sans iframe, avec le même code de rendu que l'overlay d'OBS : même image, à la taille d'affichage réelle.
- **WebView2 sobre** : sans GPU, JavaScript sans compilation à la volée, processus GPU et réseau fusionnés, tas JavaScript limité.
- **UI qui ne travaille que quand quelque chose change** : la page n'est modifiée que si une valeur affichée change.
- **Vraie pause fenêtre réduite** : UI et aperçu arrêtés, capture, serveur et OBS continuent.
- **Journal dans un fichier**, avec rotation, pour diagnostiquer un problème sans console.
- **Mesures reproductibles** : un script de mesure versionné (mémoire et CPU par processus) et des résultats notés.
- **Fermeture propre et rapide** : aucun processus résiduel, fenêtre fermée en moins de 3 s.
- **Liste de contrôle manuelle** : ré-attache, repli Windows 10, ports occupés, casque branché ou débranché, fermeture.
- **Mineurs de robustesse reportés** (§ 5.7).

**Non-objectifs (J5)**
- UI native sans WebView (écartée, § 4).
- Changement du rendu « Pulse », de la détection de beats ou de drop.
- Faux drop après un breakdown persistant : jamais observé sur les morceaux de l'auteur ; reste un point ouvert. *(Choix du rédacteur.)*
- Mineurs de confort de l'UI (logo transparent sans disque, `maxlength` en UTF-16, message de durée invalide pendant la frappe) : J6. *(Choix du rédacteur.)*
- Mémoire et CPU de la Source Navigateur d'OBS : processus d'OBS, hors de l'app. Relevés pour information seulement.
- Icône dans la barre des tâches, démarrage avec Windows.

**Anti-objectifs**
- Aperçu différent du rendu OBS, saccadé ou figé pendant l'usage normal.
- Visuels d'OBS ralentis par quoi que ce soit dans l'app (rien ne dépend de la WebView, spec § 5).
- Option de WebView2 qui rend l'app instable ou empêche son démarrage, sur une machine sans GPU dédié ou ancienne.
- Journal qui grossit sans limite, qui contient un chemin du profil Windows ou qui révèle ce que l'utilisateur écoute.

## 3. Contraintes

- Stack inchangée : Rust, Tauri 2, TypeScript sans framework, Canvas 2D, Vite.
- **Une seule nouvelle dépendance, validée par l'auteur le 2026-11-28** : `tracing-subscriber` (déjà présent dans le dépôt pour `psb-dev`) ajouté à l'app, pour écrire le journal. La rotation est écrite à la main (pas de `tracing-appender`).
- Protocole v1 inchangé ; route `GET /overlay?preview=1` conservée (spec § 7.1), même si l'UI ne l'utilise plus.
- Le cœur (`psb-core`) reste pur ; aucun changement prévu.
- Aucun chemin du profil Windows dans les fichiers, les logs ou les sorties, y compris le script de mesure.

## 4. Approches envisagées

| Approche | Pour | Contre | Décision |
|---|---|---|---|
| **A. Alléger WebView2** : aperçu dans la page, options de WebView2, UI sans travail inutile, pause réduite | Garde l'UI de J3 et l'aperçu en direct. Environ 105 Mo privés et 70–75 Mo au Gestionnaire attendus. Aucune nouvelle dépendance pour la mémoire. | 97 Mo est le plancher de WebView2. Dessin sans GPU. Deux options de fusion de processus moins éprouvées. | **Retenue par l'auteur**, condition : aperçu en direct intégré à l'UI, dans tous les cas. |
| B. A + aperçu à la demande (arrêté par défaut) | Environ 112 Mo garantis aperçu caché | L'aperçu n'est plus permanent | Écartée par l'auteur |
| C. UI native sans WebView | 30–50 Mo | Réécriture de toute l'UI de J3, nouvelles dépendances, aperçu à redessiner nativement | Écartée : disproportionnée |

## 5. Conception

### 5.1 Aperçu dans la page de l'UI (`app/ui`, `overlay/src`)

- L'iframe disparaît. Un `<canvas>` prend sa place dans le cadre 16:9 actuel, avec le fond damier de l'aperçu (CSS).
- L'UI réutilise les modules de l'overlay (`render.ts`, `state.ts`, `layout.ts`, `particles.ts`, `logo.ts`), comme elle réutilise déjà `connection.ts` et `protocol.ts`. **Un seul code de rendu** pour OBS et l'aperçu.
- Le canevas a la taille d'affichage réelle du cadre, multipliée par `devicePixelRatio` (environ 430×242 px à 100 %, au lieu de 960×540). Le dessin reste en coordonnées 1920×1080, avec une mise à l'échelle. Les caches de dégradés sont invalidés au changement de taille (`resetCache`, aujourd'hui inutilisé).
- **25 images par seconde** pour l'aperçu seulement (30 au départ ; 25 choisi par l'auteur le 2026-11-28 après mesure avec musique : 13 à 14,5 % de CPU à 30, 9,2 % à 20). Cadence moyenne : sur un écran à 60 Hz, des écarts alternés de 2 et 3 images d'écran. L'overlay d'OBS n'est pas touché : il dessine à la cadence de la Source Navigateur (celle de la vidéo d'OBS, 60 images par seconde si OBS est réglé ainsi), et le serveur envoie toujours 60 trames par seconde. Les animations utilisent le temps écoulé : la vitesse ne change pas.
- La connexion WebSocket de l'UI (rôle `preview`) nourrit à la fois les indicateurs de l'UI et l'état de l'aperçu. Une seule connexion.
- **Image centrale** : l'UI est servie depuis `tauri://`. `LogoImage` reçoit l'adresse du serveur, et `/user/logo` envoie `Access-Control-Allow-Origin` pour les seules origines de la WebView de l'app, déjà configurées pour `/ws`. La CSP de l'UI autorise `img-src`/`connect-src` vers `http://127.0.0.1:*`, et `frame-src` est retiré.
- La route `/overlay?preview=1` reste servie (OBS et compatibilité), sans changement.

### 5.2 Options de WebView2 (`app/src-tauri/tauri.conf.json`)

Dans `app.windows[0].additionalBrowserArgs` :
- `--disable-gpu` ;
- `--in-process-gpu` ;
- `--enable-features=NetworkServiceInProcess2` ;
- `--js-flags="--lite-mode --max-semi-space-size=1"` (le plafond du tas, `--max-old-space-size=16`, a été retiré après la revue : jamais validé par la mesure, et une saturation donnerait une page blanche) ;
- **les valeurs par défaut de Tauri, que ce champ remplace** : `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`.

Repli : si une option rend l'app instable (démarrage, plantage d'un processus de WebView2, page blanche), elle est retirée et son coût est noté. `--in-process-gpu` et `NetworkServiceInProcess2` sont les plus exposées (environ 14 Mo à elles deux). **Repli sans recompiler** (ajouté après la revue) : la fenêtre est créée par le code, et `PRESHOWBEAT_WEBVIEW=standard` la lance avec les seules valeurs par défaut de Tauri.

### 5.3 UI sans travail inutile (`app/ui`)

- Chaque élément affiché (texte, largeur, classe, attribut) n'est écrit dans la page **que si sa valeur change**. Un petit utilitaire, testé, garde la dernière valeur écrite.
- Les jauges (niveau, basses, beat, drop) sont arrondies à une précision visible : une variation invisible n'écrit rien.
- Une seule boucle d'animation, à 25 images par seconde, sert l'aperçu et les indicateurs. L'aperçu étant toujours animé (y compris en mode repos), elle ne s'arrête qu'avec la pause du § 5.4.

### 5.4 Pause fenêtre réduite (`app/src-tauri`, `app/ui`)

- Côté Rust : à chaque redimensionnement de la fenêtre, l'app regarde si elle est réduite et émet un événement Tauri vers l'UI quand cet état change.
- Côté UI : cet événement et `visibilitychange` appellent la même pause : boucle d'animation et WebSocket arrêtés, aperçu figé sur sa dernière image. Au retour, l'UI reprend l'état à jour (`hello`).
- Capture, serveur et overlay d'OBS ne sont jamais concernés.

### 5.5 Journal (`app/src-tauri`)

- Fichier `preshowbeat.log` dans le dossier de journaux de l'app (`app_log_dir` de Tauri, sous le profil local de l'utilisateur).
- **Rotation au démarrage** : le journal précédent devient `preshowbeat.1.log`, et ainsi de suite, trois fichiers gardés au plus. Taille plafonnée à 2 Mo par lancement : au-delà, les nouvelles lignes sont ignorées et une ligne le signale.
- Niveau `info` par défaut ; `debug` si la variable d'environnement `PRESHOWBEAT_LOG=debug` est définie (diagnostic, pas d'usage normal).
- Contenu : démarrage (version, version de Windows, capture par application prise en charge ou non, port effectif), source choisie et changements d'état de la capture, avertissements du moteur (`EngineWarning`), erreurs du serveur et des commandes, persistance (fichier mis de côté, échec d'écriture), drops détectés (instant et intensité), arrêt et sa durée.
- **Jamais** : chemin du profil Windows (le dossier est nommé de façon relative), titre ou artiste du morceau, texte saisi par l'utilisateur, contenu d'image. *(Choix du rédacteur : le spec autorisait le titre et l'artiste dans les logs ; un journal peut être joint à un rapport de bug.)*
- Les crates écrivent déjà avec `tracing` (`psb-audio`, `psb-server`) ; l'app installe l'abonné. Le cœur reste sans journal.
- Un bouton discret « Ouvrir le dossier des journaux » dans l'UI ouvre l'Explorateur sur ce dossier (commande Tauri, `explorer.exe`, sans dépendance).

### 5.6 Mesures et fermeture

- **Script versionné** `tools/measure.ps1` (PowerShell, sans dépendance) : lance l'exécutable, attend, puis relève par processus la mémoire privée, la plage de travail privée et le CPU sur une fenêtre de temps, fenêtre ouverte puis réduite, et vérifie qu'aucun processus ne reste après la fermeture. Il n'affiche que le nom et le type des processus, jamais leur ligne de commande.
- **Fermeture** : la cause de la fermeture lente observée une fois est cherchée avant tout correctif. Piste : à la sortie, `shutdown` attend l'arrêt du serveur sans limite de temps, alors qu'un client WebSocket (OBS) peut rester connecté ; autres candidats : arrêt du moteur de capture, de la WebView. Un arrêt borné garantit que la fenêtre fermée termine le processus en moins de 3 s ; la durée d'arrêt est écrite dans le journal.

### 5.7 Mineurs de robustesse repris

- `Running` jamais émis après `Reattached` : l'état de la capture redevient « Capture active » après une ré-attache.
- Réglages écrits sans `sync_all` : le fichier temporaire est vidé sur le disque avant d'être renommé (réglages et image).
- `label_for` ré-énumère toutes les sources à chaque démarrage de capture : le libellé vient de la liste déjà connue.
- `/user/logo` lu sur le disque de façon bloquante dans le serveur asynchrone : lecture hors du fil asynchrone, ou image gardée en mémoire.
- Révision de l'image remise à 0 au retrait : elle ne redescend jamais, un client lent ne garde pas l'ancienne image.
- Débordement possible dans `psb-replay --beats`.

### 5.8 Liste de contrôle manuelle (`docs/notes/…-j5-verification.md`)

- Ré-attache : fermer puis relancer l'application capturée pendant la capture ; l'état passe à « Source perdue », puis redevient « Capture active » sans action.
- Repli Windows 10 : la logique est testée (build 20348) ; sur Windows 11, vérifier l'avertissement en forçant la détection (option de développement, sans effet en usage normal). *(Moyen exact laissé au builder.)*
- Ports occupés : occuper 47800, puis 47800 à 47809 ; l'URL affichée et copiée suit le port effectif, puis l'UI affiche l'erreur de démarrage du serveur (déjà en place depuis J3).
- Casque branché ou débranché pendant une capture de la sortie système.
- Fermeture : fenêtre fermée en plein décompte, avec OBS connecté ; aucun processus `preshowbeat` ni `msedgewebview2` de l'app ne reste.
- Démonstration de l'auteur : aperçu fluide et identique à OBS (les deux dispositions, un drop, l'image, le compte à rebours), fenêtre réduite puis rouverte.

### 5.9 Mises à jour du spec principal

- § 9 : cibles de ressources remplacées par celles du § 6 ci-dessous, avec la raison (plancher de WebView2) ; aperçu dessiné dans la page de l'UI.
- § 7.1 : `/user/logo` autorise l'origine de la WebView de l'app.
- § 10 : ligne « Fenêtre réduite » complétée (pause signalée par l'app).

## 6. Critères de sortie de J5

Mesurés avec `tools/measure.ps1`, sur l'exécutable release, sans musique puis avec musique :
- **Mémoire privée totale, fenêtre ouverte : 110 Mo au plus** (cible 105 Mo). Information : plage de travail privée (Gestionnaire des tâches) visée sous 80 Mo.
- **CPU total de l'app** : 10 % d'un cœur au plus fenêtre ouverte avec musique, 3 % au plus fenêtre réduite. Programme Rust seul : moins de 2 % d'un cœur (spec § 9).
- Si une cible de mémoire ou de CPU est manquée, la mesure dit ce qui coûte (processus, option, partie du rendu) et l'auteur décide, comme pour la mémoire en J4.
- Fermeture : moins de 3 s, zéro processus résiduel.
- Tests : nouveaux tests TS (écriture seulement sur changement, aperçu à la taille du cadre, pause) et Rust (rotation du journal, filtrage du contenu, `Running` après `Reattached`, CORS de `/user/logo`, révision de l'image), plus les tests existants ; fmt, clippy, builds.
- Liste de contrôle manuelle du § 5.8 passée, démonstration de l'auteur comprise.

## 7. Laissé au builder

- Précision d'arrondi des jauges, détail de l'arrêt de la boucle d'animation.
- Valeurs exactes de `--js-flags` après mesure.
- Moyen de forcer la détection Windows 10 pour la liste de contrôle.
- Format exact des lignes du journal.
- Découpage des tâches du plan 5.
