# Vérification J3 (application Tauri)

Date : 2026-11-27 · Tâche 9 du plan 3.

## Démo de l'auteur

Lancement par `cargo run -p preshowbeat`, avec Metrolist et OBS :
- choix de la source et réaction de l'aperçu ;
- copie de l'URL dans OBS ;
- couleurs et intensité modifiées en direct ;
- changement de source, source perdue puis retrouvée ;
- relance de l'app.

Verdict de l'auteur : démo validée, rendu jugé très bon.

## Contrôles sur l'exécutable final

Build : `cargo build -p preshowbeat --release` (environ 11,9 Mo).

| Contrôle | Résultat |
|---|---|
| Sous-système PE | 2 (application fenêtrée) : aucune console ne s'ouvre |
| Processus au lancement | `preshowbeat.exe` + 7 processus `msedgewebview2.exe` |
| Fermeture normale de la fenêtre | aucun processus restant (app et WebView2) |
| Second lancement | absorbé par l'instance existante, un seul processus |
| Overlay | servi sur `http://127.0.0.1:47800/overlay` ; port libéré à la fermeture |
| `/ws` depuis une origine étrangère (`https://evil.com`) | refusé (403) |
| `/ws` depuis la WebView de l'app (`http://tauri.localhost`) | accepté (101) |
| Requête avec un Host étranger | refusée (403) |

Le test « page web tierce » a été fait avec des requêtes HTTP portant les en-têtes `Origin` et `Host` d'une page tierce, pas depuis un vrai onglet de navigateur. Le refus a lieu avant toute mise à niveau du WebSocket.

## Mémoire, fenêtre ouverte (mesure indicative)

Capture active, aperçu affiché :
- **mémoire privée totale** : environ 272 Mo ;
- **mémoire de travail totale** : environ 470 Mo, valeur gonflée par les pages partagées entre les processus WebView2 ;
- **`preshowbeat.exe` seul** : environ 39 Mo de mémoire de travail.

**La cible du spec (§ 9 : moins de 120 Mo fenêtre ouverte) n'est pas atteinte.** L'essentiel vient de WebView2 : l'UI, l'iframe d'aperçu et les processus GPU et réseau. Les mesures précises et les pistes sont prévues en J5 :
- options de WebView2 économes en mémoire ;
- aperçu en pause hors de l'écran, voire plus petit ;
- mesure fenêtre réduite.

## En attente

- Brancher ou débrancher un casque pendant une capture de la sortie système, avec l'app ou `psb-dev --source system`. Pas faisable pour l'instant.
