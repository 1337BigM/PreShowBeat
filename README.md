# PreShowBeat

Visuels audio-réactifs pour l'écran d'intro de ton stream (« Starting Soon »).
PreShowBeat écoute la musique que tu joues en direct et anime un overlay pour OBS : spectre qui pulse sur les basses, coups sur les beats, effets sur les drops. Aucune pré-analyse, n'importe quel morceau.

Gratuit, open source, 100 % local : rien ne sort de ton ordinateur.

![Overlay en cercle](docs/images/overlay-cercle.png)
![Overlay en barres en bas](docs/images/overlay-bas.png)

## Configuration requise

- **Windows 11** : capture du son d'une application précise (ton lecteur de musique).
- **Windows 10** : capture de tout le son du système (un avertissement s'affiche dans l'app).
- OBS Studio, ou un autre logiciel de stream qui accepte une source navigateur.

## Installation

1. Télécharge `PreShowBeat_x.y.z_x64-setup.exe` depuis la [dernière release](https://github.com/1337BigM/PreShowBeat/releases/latest).
2. (Facultatif) Vérifie le fichier avec la somme SHA-256 publiée à côté :
   ```powershell
   (Get-FileHash .\PreShowBeat_1.0.0_x64-setup.exe).Hash.ToLower()
   ```
   Le résultat doit être identique au contenu du fichier `.sha256`.
3. Lance l'installeur. Aucun droit administrateur n'est demandé.

### « Windows a protégé votre ordinateur »

L'installeur n'est pas signé (un certificat de signature est payant), donc Windows SmartScreen l'affiche comme « application non reconnue ». Clique sur **Informations complémentaires**, puis sur **Exécuter quand même**.

![Avertissement SmartScreen](docs/images/smartscreen.png)

### Désinstallation

Paramètres Windows → Applications → PreShowBeat → Désinstaller. Une case permet de supprimer aussi tes réglages.

## Utilisation

![Fenêtre de PreShowBeat](docs/images/app.png)

1. Lance ta musique, puis choisis son application dans **Source audio**.
2. Règle la sensibilité, le seuil de drop, le lissage, la disposition (cercle ou barres en bas), les couleurs, le titre et l'image centrale. L'aperçu se met à jour en direct.
3. Clique sur **Copier l'URL** pour l'ajouter à OBS.
4. Avant de passer en live, lance le **compte à rebours** : le texte de fin s'affiche à la fin.

Tes réglages sont conservés d'un lancement à l'autre.

## Ajouter l'overlay dans OBS

1. Dans ta scène d'intro : **+** → **Navigateur**.
2. URL : celle copiée depuis l'app (par défaut `http://127.0.0.1:47800/overlay`).
3. Largeur **1920**, hauteur **1080**, FPS **60**.
4. Coche « Arrêter la source quand elle n'est pas visible ».
5. Décoche « Actualiser le navigateur quand la scène devient active ».

Lance PreShowBeat **avant** d'afficher la scène d'intro.

**Cadence :** seul l'aperçu dans l'app tourne à 25 images par seconde, pour économiser le processeur. L'overlay dans OBS (ou un autre logiciel de stream) suit la cadence de la source navigateur, jusqu'à 60 images par seconde.

## Synchronisation image et son

Le visuel arrive environ 40 à 70 ms après le son. Pour un rendu parfaitement calé, retarde légèrement la piste musique dans OBS : **Propriétés audio avancées** → **Décalage de synchronisation** (par exemple 50 ms), à régler une fois.

## Dépannage

- **Page blanche ou interface qui plante** sur une machine : lance PreShowBeat avec le mode WebView2 standard (il utilise plus de mémoire) :
  ```powershell
  $env:PRESHOWBEAT_WEBVIEW = "standard"; & "$env:LOCALAPPDATA\PreShowBeat\preshowbeat.exe"
  ```
- **Port occupé** : l'app essaie les 9 ports suivants et affiche l'URL effective. Recopie-la dans OBS.
- **Autre problème** : le lien **Journaux**, en bas de l'app, ouvre le dossier des journaux. Joins-les à ton signalement.

## Musique et droits d'auteur

Twitch et Kick suppriment les VOD (et peuvent sanctionner la chaîne) en cas de musique protégée. Utilise de la musique libre de droits ou garantie « sans DMCA » pour ton écran d'intro.

## Licence

[MIT](LICENSE)
