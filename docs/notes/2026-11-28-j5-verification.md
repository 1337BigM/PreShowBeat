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

Remarques sur le départ :
- Le CPU fenêtre ouverte varie beaucoup d'une mesure à l'autre (19,5 % ici, 43 à 63 % lors des essais) ; fenêtre réduite, il **monte** (rien ne se met en pause).
- Répartition : GPU 141 Mo, page de l'UI 96 Mo, processus principal de WebView2 36 Mo, iframe de l'aperçu 33 Mo, réseau 13 Mo, app Rust 10 Mo, stockage 7 Mo, plantages 3,5 Mo.

## Options de WebView2 (tâche 2)

- Réglées dans `tauri.conf.json` (`additionalBrowserArgs`) : sans GPU, GPU et réseau fusionnés dans le processus principal, JavaScript `--lite-mode`, tas limité. Les valeurs par défaut de Tauri (`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`) sont reprises.
- 6 processus au lieu de 8 : plus de processus GPU ni réseau séparés.
- 5 lancements de suite : app vivante, UI et aperçu chargés (2 processus de rendu), overlay servi. Capture de la fenêtre : UI complète, aperçu animé.
- Repli : si une option pose problème sur une autre machine, la retirer de cette chaîne. `--in-process-gpu` et `NetworkServiceInProcess2` coûtent environ 14 Mo à elles deux.
