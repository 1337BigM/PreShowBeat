# J2 — Vérification du prototype bout en bout

Date : 2026-11-27 · Branche : `j2-prototype`

## Vérifié par l'auteur dans OBS

Commande : `cargo run -p psb-dev -- --source Metrolist.exe`. Source navigateur OBS en 1920×1080, 60 FPS.

- Les barres réagissent à la musique jouée dans Metrolist.
- Le cercle central « bumpe » sur les gros drops.

Points du plan non rapportés explicitement, à confirmer à l'occasion :
- aucune réaction au micro ni à un son joué dans une autre application ;
- ré-attache automatique après fermeture puis relance de Metrolist ;
- reconnexion de l'overlay après un rechargement de la source OBS.

## Vérifié sur la machine pendant le développement

- `psb-dev --list` : sorties (Sonar, casque, écrans), puis applications ayant une session audio.
- Overlay servi par le binaire (`/overlay` → 200, assets → 200), rendu Canvas connecté au WebSocket.
- Silence sur la sortie : barres vides (corrigé pendant J2, voir les tests `silence_from_start_shows_nothing`).

## Défauts trouvés et corrigés pendant l'essai en direct

1. Overlay embarqué introuvable (503) : chemin `rust-embed` non interpolé.
2. `audiodg.exe` (moteur audio de Windows) listé comme source.
3. Silence affiché à pleine échelle (référence de l'AGC jamais établie).
