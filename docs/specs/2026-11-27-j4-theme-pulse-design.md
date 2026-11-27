# J4 — Thème « Pulse » : conception

Date : 2026-11-27 · Statut : validé · Complète le spec principal (`docs/specs/2026-11-27-preshowbeat-design.md`, § 7, § 8, § 14).

## 1. Intention

Remplacer l'overlay minimal de J2 (barres en bas, cercle vide, flash) par le rendu final de la scène d'intro dans OBS :
- les jauges réagissent déjà à chaque coup de basse ; il manque la **disposition en cercle autour d'une image centrale** ;
- en plus du visuel : texte, compte à rebours, mode repos ;
- **calage des beats**, prévu pour J4 dans les notes de J2b et J3.

Selon l'auteur, tout le reste fonctionne correctement : J4 ne touche ni à la capture, ni à la détection de drop.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs**
- **Disposition « Cercle »** (par défaut) : 128 barres (64 bandes en miroir) autour d'un cercle qui contient l'image choisie.
- **Disposition « Barres en bas »** : la disposition actuelle, conservée.
  - Les deux sont des personnalisations au sens de l'auteur.
  - Choix dans l'UI : liste « Disposition ».
- **Cercle** : grossit avec `bass` (continu) ; « coup » bref sur chaque `beat`.
- **Halo** : modulé par `energy`.
- **Particules** : vitesse liée à `energy`.
- **Drop** : flash, onde de choc, léger tremblement, salve de particules. Dosage : `intensity` du drop × curseur « Intensité des effets ».
- **Texte** : titre modifiable (« Starting Soon »).
- **Compte à rebours** : optionnel, lancé depuis l'UI ; à zéro, texte de fin modifiable (« On y va ! »).
- **Mode repos** : app fermée ou capture arrêtée → animation ambiante lente, texte toujours affiché ; réglage « transparent » possible.
- **Image centrale** : choisie dans l'UI, servie par `/user/logo`.
- **Calage des beats** : le curseur « Sensibilité » a un effet visible, et le cercle donne un coup sur les kicks des morceaux de référence.

**Non-objectifs (J4)**
- Forme et style des barres, taille et position du cercle et de l'image, autres dispositions : après la V1, sur la base du découpage décrit au § 5.2.
- WebGL, polices web téléchargées, plusieurs thèmes.
- Modification du détecteur de drop. Le faux drop après un breakdown persistant reste un point ouvert (J5).
- Réduction de la mémoire de WebView2 (aperçu dessiné dans l'UI plutôt qu'en iframe, aperçu détruit quand la fenêtre est cachée, options mémoire de WebView2) : J5, décision de l'auteur. J4 se limite à l'aperçu à demi-résolution (§ 5.2).

**Anti-objectifs**
- Hausse notable de la mémoire. On est déjà à environ 272 Mo, au-delà des 200 Mo de l'anti-objectif du spec § 2, qui reste un critère de sortie de J5.
- Aperçu de l'app différent du rendu OBS.
- Visuel saccadé : allocations dans la boucle d'animation, effets coûteux (`shadowBlur`, `filter`) recalculés à chaque image.
- Compte à rebours désynchronisé entre l'aperçu et OBS.

## 3. Contraintes

- Stack inchangée : TypeScript sans framework, Canvas 2D, Vite, Rust. **Aucune nouvelle dépendance.**
- Protocole v1 : seulement des ajouts (nouveaux champs, nouveau type de message). Un client ignore les types et champs inconnus, ce qui est déjà le cas de l'overlay et de l'UI.
- Réglages : la tolérance actuelle est gardée (champs manquants ou inconnus, validation, correctif partiel).
- Le cœur (`psb-core`) reste pur. Fichier image, horloge du compte à rebours et routes vivent dans `psb-server`, `psb-control` et l'app.
- Aucun chemin du profil Windows dans les fichiers, les logs ou les sorties.

## 4. Approches envisagées

| Approche | Pour | Contre | Décision |
|---|---|---|---|
| **A. Tout en Canvas 2D**, rendu découpé en couches | Un seul système de rendu. Tremblement, flash et mise à l'échelle appliqués une fois. Aperçu identique à OBS. Mémoire la plus faible : un seul tampon de dessin, pas de calques de composition supplémentaires. | Texte et découpe ronde de l'image dessinés à la main | **Retenue**. L'auteur a délégué le choix, avec une seule condition : le moins de RAM possible. |
| B. Canvas (spectre, particules) + HTML/CSS (texte, image) | Typographie et découpe CSS faciles | Deux systèmes à synchroniser (tremblement, flash, échelle). Calques de composition en plus. Risque d'écart entre l'aperçu et OBS. | Écartée |
| C. WebGL | Effets riches | Non-objectif V1 du spec | Écartée |

## 5. Conception

### 5.1 Réglages (`psb-core`, `VisualSettings` et `VisualPatch`)

| Champ | Type | Défaut | Validation |
|---|---|---|---|
| `layout` | `"circle"` \| `"bottom"` | `"circle"` | valeur inconnue → défaut |
| `title_text` | chaîne | `"Starting Soon"` | 60 caractères au plus, caractères de contrôle retirés |
| `end_text` | chaîne | `"On y va !"` | 40 caractères au plus, idem |
| `countdown_secs` | entier | 120 | borné entre 10 et 3600 |
| `idle_mode` | `"ambient"` \| `"transparent"` | `"ambient"` | valeur inconnue → défaut |
| `logo_rev` | entier | 0 | 0 = pas d'image ; posé par l'app, **pas** par un correctif de l'UI |

`logo_rev` change à chaque nouvelle image. L'overlay recharge alors `/user/logo?v=<rev>` sans souci de cache.

### 5.2 Overlay (`overlay/src`)

- `state.ts` reste pur et testé :
  - état ajouté : `bass`, `energy`, `kick` (déclin du beat), `shock` (onde de drop), `shake`, compte à rebours, phase du mode repos ;
  - le `intensity` des drops est enfin utilisé.
- `layout.ts` (nouveau, pur) : calcule la géométrie (centre, rayon, angle et longueur de chaque barre, position du texte) pour une disposition et une taille de canevas. Une future disposition revient à ajouter une fonction ici.
- `particles.ts` (nouveau) : réserve fixe (environ 150 particules dans des `Float32Array`), aucune allocation par image.
- Rendu en couches (`render.ts`), dans cet ordre :
  1. tremblement : `translate` sur l'ensemble ;
  2. halo ;
  3. barres ;
  4. cercle et image ;
  5. particules ;
  6. onde de choc ;
  7. texte et compte à rebours ;
  8. flash.
  - Le halo est un sprite de dégradé radial précalculé à chaque changement de couleur, pas un `shadowBlur`.
- Image : chargée une fois par révision (`createImageBitmap`), dessinée découpée en rond. Sans image : disque en dégradé aux couleurs du thème.
- Texte : police système (`"Segoe UI", system-ui, sans-serif`), gras, couleur primaire.
- Mode repos : connexion perdue ou `status.capture` différent de `running` → spectre ambiant lent (sinusoïdes), cercle respirant, texte affiché. Avec `idle_mode = "transparent"` : canevas vide. Les derniers réglages et la dernière image restent en mémoire.
- **Aperçu à demi-résolution** : avec `?preview=1`, le tampon fait 960×540 et le dessin passe par `ctx.scale(0.5, 0.5)`. Même code, quatre fois moins de pixels dans la WebView de l'app. OBS reste en 1920×1080.

### 5.3 Compte à rebours

- État d'exécution, non persisté : il vit dans le serveur (`psb-server`), sous forme d'une petite machine à états pure à laquelle on passe l'instant courant (testable sans horloge réelle) :
  - `Idle` ;
  - `Running { total_ms, started_at }` ;
  - `Finished`.
- Nouveau message `{"type":"countdown","state":"idle"|"running"|"finished","remaining_ms":…,"total_ms":…}` :
  - envoyé à chaque changement ;
  - repris dans `hello` (champ `countdown`) pour un client qui arrive en cours de route.
- Le client calcule la fin d'après son horloge locale à la réception (`performance.now() + remaining_ms`), puis l'affiche en `mm:ss`. Pas d'horloge partagée nécessaire.
- Commandes de l'app : `start_countdown` (durée = `countdown_secs`, relance si déjà en cours) et `reset_countdown` (retour à `Idle`).
- À zéro, l'overlay affiche `end_text` à la place du compte, jusqu'à la remise à zéro.
- Fermer l'app arrête le compte à rebours.
- Le compte à rebours ne dépend pas de la capture : il tourne et s'affiche aussi en mode repos animé. Un overlay déconnecté continue le décompte local et affiche le texte de fin à zéro.

### 5.4 Image centrale

- UI : champ fichier HTML (PNG, JPEG ou WebP), puis boutons « Choisir » et « Retirer ».
- Décodage et **réduction à 512×512 côté UI** (recadrage carré centré, export PNG). La photo d'origine n'est jamais gardée en mémoire : un JPEG de 4000×4000 décodé pèse 64 Mo.
- Commande `set_logo` (octets bruts, corps binaire d'`invoke` de Tauri 2) :
  - l'app vérifie la signature PNG et la taille (2 Mo au plus) ;
  - elle écrit `logo.png` de façon atomique dans le dossier de configuration ;
  - elle incrémente `logo_rev`, ce qui diffuse les réglages.
- `clear_logo` : supprime le fichier et remet `logo_rev` à 0.
- Au démarrage : `logo_rev > 0` sans fichier → remis à 0.
- Serveur : `GET /user/logo` via une source injectée (`ServerConfig.logo`, sur le modèle de `AssetSource`) :
  - garde Host, comme les autres routes ;
  - `Content-Type: image/png` ;
  - `Cache-Control: no-store` ;
  - 404 sans image.
- Écart assumé avec le spec § 7.1 (« lu depuis son chemin ») : l'image est **recopiée**. Elle reste disponible si l'original est déplacé, et son poids est borné.

### 5.5 UI de contrôle (`app/ui`)

Section « Visuel », complétée :
- Disposition `[Cercle ▼]` ;
- Couleurs `[■] [■]` (existant) ;
- Intensité (existant) ;
- Titre `[Starting Soon]` ;
- Image `[Choisir] [Retirer]` ;
- Repos `[Animé ▼]`.

Section « Compte à rebours » : durée `[02:00]`, `[▶ Lancer]`, `[■ Remise à zéro]`, état affiché ; texte de fin `[On y va !]`.

Les champs texte envoient leur correctif après une courte pause de frappe (environ 300 ms), comme les curseurs.

### 5.6 Calage des beats

- Constat (J2b) :
  - « Sensibilité » ne règle que le seuil du détecteur de beats (`3 − 2 × s`) ;
  - ce détecteur se tait plusieurs secondes sur Loop, Take Me et 3am ;
  - le curseur semble donc sans effet.
- `psb-replay` gagne un rapport de beats par trace et par valeur de sensibilité : nombre de beats, plus long silence de beats pendant les passages forts.
- Ajustement du détecteur dans `psb-core` sur les traces de l'auteur. Les drops ne bougent pas : `reference-tracks.toml` doit rester vert.
- Critères :
  - à la sensibilité par défaut, aucun silence de beats de plus de 2 s dans les 20 s qui suivent chaque drop « important » des morceaux de référence ;
  - le nombre de beats augmente avec la sensibilité (0,2 → 0,5 → 0,8) ;
  - vérification visuelle par l'auteur : le cercle donne un coup sur les kicks.

### 5.7 Mises à jour du spec principal

- § 7.1 : `/user/logo` sert une copie réduite.
- § 7.2 : message `countdown`, champ `countdown` dans `hello`.
- § 8 : deux dispositions.
- § 14 : J4 inclut le calage des beats.

## 6. Critères de sortie de J4

- Tests : nouveaux tests Rust (réglages, compte à rebours, `/user/logo`, rapport de beats) et TS (`layout`, `state`, compte à rebours), plus les tests existants.
- Démo de l'auteur dans OBS : les deux dispositions, une image, un drop, le compte à rebours de bout en bout (aperçu et OBS synchrones), le mode repos à l'arrêt de la capture.
- Mémoire privée totale, fenêtre ouverte, mesurée comme en J3 : **pas au-dessus des 272 Mo de J3**. La demi-résolution de l'aperçu doit compenser les ajouts.
- CPU de la Source Navigateur OBS : relevé et noté (pas de cible chiffrée en J4 ; cibles de J5).

## 7. Laissé au builder

- Constantes visuelles : rayons, déclins, nombre et durée de vie des particules, amplitude du tremblement, palette dérivée des deux couleurs.
- Mise en page exacte du texte et du compte à rebours dans chaque disposition.
- Détail de l'ajustement du détecteur de beats (seuil adaptatif, bande de détection, période réfractaire), dans les limites des critères du § 5.6.
- Découpage des tâches du plan 4.
