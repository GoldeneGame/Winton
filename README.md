# Winton

Un launcher de jeux pour Windows, et les jeux qu'il installe.
Le launcher et chaque jeu se mettent à jour en un clic : quand une nouvelle version est publiée ici,
un bouton **Mise à jour** apparaît dans le launcher.

## Installer

1. Télécharge `winton-complet-windows.zip` dans la dernière [Release de Winton](https://github.com/GoldeneGame/Winton/releases) :
   Winton et tous les jeux, déjà installés.
2. Dézippe-le dans un dossier à toi (ex. `Documents\Winton`), puis lance `Winton.exe`.
3. Les jeux sont prêts à jouer ; leurs mises à jour suivantes arrivent par le bouton **Mise à jour**.

`winton-windows.zip` ne contient que Winton (c'est l'archive de ses mises à jour) : avec elle, Winton installe les jeux tout seul au premier lancement.

Windows peut afficher « Windows a protégé votre ordinateur » : **Informations complémentaires**, puis **Exécuter quand même**
(les exe ne sont pas signés par un certificat payant ; les mises à jour, elles, sont signées, voir plus bas).

À côté de `Winton.exe` :

```
Winton.exe
WintonData\         ta bibliothèque, tes jaquettes (jamais touché par les mises à jour)
WintonData\jeux\    les jeux (remplacés à chaque mise à jour ; preinstalles.json : versions livrées avec Winton)
```

Les sauvegardes des jeux sont rangées ailleurs (La Taverne : `%APPDATA%\LaTaverne`), donc une mise à jour ne les efface jamais.

## Organisation du dépôt

```
jeux.json                 jeux que Winton installe et tient à jour (relu en ligne, branche main)
catalogue.json            ancienne liste, lue seulement par le tout premier Launcher.exe 1.0
launcher/                 le launcher (Rust + egui)
jeux/la-taverne/          La Taverne (Node.js, compilée en un seul .exe)
scripts/release.ps1       publier une nouvelle version
.github/workflows/        construction, signature et publication automatiques
```

## Publier une mise à jour

1. Fais tes modifications et commite-les.
2. Écris les nouveautés dans le `CHANGELOG.md` du composant, sous un titre `## X.Y.Z`.
3. Lance :
   ```powershell
   .\scripts\release.ps1 la-taverne 1.1.0     # ou : .\scripts\release.ps1 launcher 1.1.0
   ```
   Le script met le numéro de version, crée le commit et le tag `la-taverne-v1.1.0`, puis demande
   avant d'envoyer sur GitHub.
4. La GitHub Action **Release** construit l'exe, le zippe, le signe et crée la Release.
   Les launchers vérifient au démarrage puis toutes les 15 minutes, et proposent alors la mise à jour
   (ou tout de suite avec « Vérifier les mises à jour »).

### Ajouter un nouveau jeu

Le jeu vit dans son propre dépôt GitHub, dont chaque release contient l'exe (ex. `GoldeneGame/Loup-Garou`, release `v1.0.0-8`
qui contient `LoupGarou.exe`). Pour qu'il apparaisse dans Winton chez tout le monde :

1. Ajoute-le dans `jeux.json` :
   ```json
   { "repo": "GoldeneGame/MonJeu", "asset": "MonJeu.exe", "name": "Nom affiché",
     "joinable": true, "host": ["hôte", "l'hôte", "à l'hôte"], "window_join_from": 1 }
   ```
   (`joinable`, `host` et `window_join_from` sont facultatifs : jeu en ligne hébergé par un joueur,
   qui l'héberge, et à partir de quelle release l'exe sait faire `--rejoindre <lien>`.)
2. Pousse `jeux.json` sur la branche **main** de Winton.

Pas besoin de nouvelle version de Winton : chaque launcher (depuis Winton 1.2.5) relit `jeux.json` au démarrage puis toutes
les 15 minutes, ajoute le jeu à la section **À installer**, puis propose ses mises à jour dès qu'une
nouvelle release est publiée dans son dépôt.

Le jeu doit ranger ses sauvegardes **en dehors** de son dossier (ex. `%APPDATA%\<Jeu>`),
car ce dossier est entièrement remplacé à chaque mise à jour.

## Sécurité des mises à jour

Même principe que [Ronnie](https://github.com/Jellfedora/ronnie) :

- Chaque Release contient `<composant>-windows.zip`, son empreinte `.sha256` et sa signature `.sig` (Ed25519).
- La signature est faite par la GitHub Action avec une clé privée stockée dans le secret `WINTON_UPDATE_KEY`.
  La clé publique correspondante est intégrée au launcher (`launcher/src/updater.rs`).
- Le launcher refuse d'installer une archive dont l'empreinte ou la signature ne correspond pas.
  Même quelqu'un qui pourrait publier une Release sans la clé privée ne pourrait pas faire installer quoi que ce soit.

La clé privée n'est **jamais** dans le dépôt. Si elle est perdue, il faut en générer une nouvelle,
mettre la nouvelle clé publique dans `updater.rs` et republier le launcher (que chacun devra re-télécharger une fois).

## Développement

- Launcher : `launcher\build.ps1` (Rust, toolchain `stable-x86_64-pc-windows-gnu` + MinGW, ou MSVC).
  `WINTON_NO_UPDATE=1` désactive la vérification des mises à jour.
- La Taverne : `cd jeux\la-taverne`, `npm install`, `npm start` (ou `npm run build` pour l'exe).
