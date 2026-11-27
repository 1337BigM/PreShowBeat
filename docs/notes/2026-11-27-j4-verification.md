# Vérification J4 — thème « Pulse »

Date : 2026-11-27 · Branche `j4` · Plan : `docs/plans/2026-11-27-j4-theme-pulse.md` · Conception : `docs/specs/2026-11-27-j4-theme-pulse-design.md`

## Vérifications automatiques

Toutes vertes :
- `npm ci` ;
- `npm test` : overlay 26 tests, UI 18 tests ;
- les deux builds Vite ;
- `cargo fmt --all --check` ;
- `cargo clippy --workspace --all-targets -- -D warnings` ;
- `cargo test --workspace` : 208 tests.

Rejeu des traces de l'auteur (`psb-replay … --expect`), **à chaque sensibilité de 0 à 1** (0 ; 0,2 ; 0,3 ; 0,5 ; 0,55 ; 0,6 ; 0,7 ; 0,8 ; 1) :
- les 6 drops attendus sont trouvés, y compris l'optionnel de Starly (0:10), qui l'est désormais ;
- aucun drop inattendu.

## Calage des beats

Constat avant J4 :
- Le seuil réel du détecteur de beats était dominé par un plancher fixe de 22 dB.
- Le terme réglé par « Sensibilité » (`k·MAD`) n'y pesait qu'environ 3 dB.
- Le curseur n'avait donc presque aucun effet.
- Le flux d'un saut isolé ne voyait qu'un morceau de chaque kick : la hauteur d'un kick descend, et sa montée balaye les bandes de basses en 4 à 5 sauts.

Changement :
- flux cumulé sur 4 sauts (environ 43 ms) ;
- plancher réglé par la sensibilité : 40 dB à 0, 27 dB à 0,5, 14 dB à 1.
- À 0,5, le bruit blanc ne déclenche rien : l'excès maximal mesuré sur le bruit est de 26 dB, contre 25 à 41 dB pour les kicks réels.

Plus long silence de beats dans les 20 s qui suivent chaque drop important (`psb-replay --beats`) :

| Trace | Avant (0,5) | Après 0,2 | Après 0,5 | Après 0,8 |
|---|---|---|---|---|
| 3am | 2,1 s | 0,8 s | 0,4 s | 0,4 s |
| Loop | 14,8 s | 2,8 s | **2,3 s** | 2,0 s |
| Starly | 2,6 s | 2,6 s | 1,8 s | 1,8 s |
| Take Me | 2,6 s | 2,2 s | 1,4 s | 1,2 s |

- Le nombre d'onsets augmente avec la sensibilité sur les quatre traces. Exemple de Loop : 17, puis 33, puis 55 dans la fenêtre.
- **Critère partiellement tenu.** Loop garde un silence de 2,3 s à la sensibilité 0,5, pour 2 s visées.
  - Il tombe juste avant son breakdown, où les kicks sont faibles (flux de 19 à 39 dB).
  - Abaisser encore le plancher ferait réagir le détecteur au bruit blanc (test existant).
  - Le silence passe à 2,0 s à la sensibilité 0,8.

## Revue de fin de branche

Faite par un relecteur indépendant. Corrigé, chaque correction avec un test qui échouait avant :
- **Faux drops au-dessus de la sensibilité 0,5.** Sur Loop : 24,3 s de 0,55 à 0,6, et 17,8 s de 0,65 à 1, absents de `main`.
  - Cause : la confirmation d'un drop exige un beat, et les beats suivaient désormais le curseur.
  - Correctif : la confirmation utilise un beat de référence au réglage fixe de 0,5. Le curseur ne règle plus que les beats affichés.
- **Titre perdu** si le texte de fin était tapé dans les 300 ms : un envoi différé par champ, envoi à la perte du focus.
- **« Lancer » partait sur l'ancienne durée** si on cliquait juste après l'avoir tapée : la durée est enregistrée avant le lancement.
- **Titre long hors de l'écran** : le titre et le décompte sont resserrés à 90 % de la largeur.

Remarques mineures reportées :
- logo PNG transparent dessiné sans disque derrière ;
- révision de l'image remise à 0 au retrait ;
- `maxlength` HTML compté en UTF-16 ;
- message de durée invalide affiché pendant la frappe ;
- lecture disque synchrone de `/user/logo` ;
- débordement possible dans `psb-replay --beats` ;
- `resetCache()` inutilisé.

## Mémoire (fenêtre ouverte, aperçu affiché, sans musique)

Mesure faite sur `preshowbeat.exe` et tous ses processus enfants (WebView2), en mémoire privée, avec les builds release de J3 (`main`) et de J4 compilés et mesurés de la même façon, l'un après l'autre :

| Version | Mémoire privée totale |
|---|---|
| J3 (`main`) | 303 Mo |
| J4 | 331 à 362 Mo, stable sur une minute (aucune fuite) |

- La valeur de 272 Mo notée en J3 venait d'autres conditions de mesure : à méthode égale, J3 pèse 303 Mo.
- **Critère de sortie de J4 non tenu.** J4 ajoute environ 35 Mo, surtout dans les processus GPU (environ 140 Mo) et de rendu (environ 95 Mo) de WebView2. L'aperçu à demi-résolution n'a pas compensé.
- L'auteur a renvoyé l'optimisation mémoire à J5. Pistes, avec le critère J5 (moins de 200 Mo) :
  - dessiner l'aperçu dans la page de l'UI au lieu d'une iframe ;
  - détruire l'aperçu quand la fenêtre est cachée ;
  - options mémoire de WebView2 ;
  - mesurer ce que coûtent le halo, le texte et les dégradés.

## Vérification visuelle

Faite par le développeur, dans un navigateur sur `http://127.0.0.1:47800/overlay` : mode repos (houle lente, disque en dégradé, titre), sans erreur dans la console.

**Démonstration de l'auteur à faire** (`cargo run -p preshowbeat`, avec OBS et de la musique) :
- les deux dispositions (Cercle, Barres en bas) ;
- une photo comme image centrale ; « Retirer » ;
- un drop : flash, onde de choc, tremblement, salve de particules ;
- le cercle donne un coup sur les kicks, et le curseur « Sensibilité » se voit ;
- le compte à rebours, de « Lancer » au texte de fin, dans l'aperçu et dans OBS en même temps ;
- OBS rechargé en plein décompte ;
- le mode repos à l'arrêt de la capture, puis le mode « Transparent » ;
- le titre et le texte de fin modifiés en direct.

## Retour de la démonstration de l'auteur

Tout fonctionne, sauf deux points, corrigés :

- **Onde de choc en retard sur le drop** (Starly cité, « facilement 0,5 s »). Mesure sur les traces : l'effet partait 0,34 à 0,41 s après le retour des basses, dont 0,29 s de confirmation.
  - Correctif : un retour franc (basses à plus de 2,5 fois le seuil) est confirmé en 0,1 s.
  - Au début de la confirmation, les vrais drops francs sont entre 4,4 et 1 162 fois le seuil ; les faux retours ne dépassent pas 1,33.
  - Retard après correctif : 3am 0,20 s, Loop 0,16 s, Ascend 0,17 s, Flying Temple 0,14 s.
  - Aucun drop manqué ni faux drop de plus, aux sensibilités 0, 0,5 et 1 et aux seuils de drop 0,2, 0,4 et 0,6.
  - **Limite restante** : Starly (42 s) et le 2ᵉ drop de Take Me (1:09) reviennent au ras du seuil (environ 1 fois le seuil).
    - Ils gardent la confirmation de 0,3 s, et leur premier coup ne franchit pas le seuil : l'effet tombe environ 0,4 s après le coup suivant.
    - Raccourcir la confirmation à 0,25 s, ou même baisser le seuil de drop à 0, ne les avance pas assez et fait naître de faux drops sur les montées en kicks seuls (Lost Utopia à 47,1 s, Flying Temple à 12,1 s).
- **Barres du cercle trop « fixes »** : longueur maximale relevée de 25 % (0,14 × h → 0,175 × h). Le titre et le décompte descendent légèrement (0,84 → 0,86 et 0,92 → 0,935 de la hauteur), pour que les barres à fond ne touchent pas le titre.

## Écarts au plan

Toutes les décisions prises pendant l'exécution sont consignées, avec leur coût, dans le résumé de fin de branche. Les principales :
- démonstration de l'auteur regroupée en une seule séance, en fin de branche ;
- tests synthétiques de beats revus : un fond de bruit de bande imite mal la musique réelle ;
- `main` (correctif des tests de `psb-control`, 83d1117) fusionné dans `j4` après la tâche 5, sur demande de l'auteur.
