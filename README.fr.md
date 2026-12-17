# PickMyAssets

> *Pick my assets. Regarde, glisse, mais ne touche pas : c'est en lecture seule.*

**Un navigateur d'assets 3D en lecture seule pour Linux** (Rust + GTK4). Il affiche les vignettes de tes modèles, fichiers `.blend`, textures et `.paa` de DayZ, et permet de les glisser directement dans Blender.

Il ne déplace, ne renomme, ne copie et ne modifie jamais tes fichiers : tes dossiers restent rangés comme tu l'as voulu.

[English version](README.md)

## Pourquoi ce projet

J'utilise Linux tous les jours, 7 jours sur 7, et comme beaucoup d'entre nous je tombe toujours sur le même problème : l'outil pratique existe, mais seulement sous Windows. Les utilisateurs de Linux sont souvent oubliés.

PickMyAssets est là pour combler un de ces manques, et il est **totalement gratuit** : pas de version payante, pas de compte, pas d'abonnement, pas de pub. Le code est ouvert, pour qu'il puisse le rester.

Pour être clair : je ne suis pas programmeur et je ne fais pas semblant de l'être. J'avais besoin de cet outil, j'ai décidé comment il devait fonctionner et je le teste sur ma propre bibliothèque ; le code a été écrit par Claude, une IA. Le but n'est pas de montrer du code, c'est de partager quelque chose d'utile.

![PickMyAssets](captures/pickmyassets.fr.png)

## Ce qu'il fait

- **Modèles** : fbx, obj, glb/gltf, stl, ply, usd, abc, rendus par Blender en arrière-plan, seulement quand ils apparaissent à l'écran.
- **Fichiers .blend** : il prend l'aperçu intégré, ou en calcule un s'il n'y en a pas. Les fichiers sont classés en *meshes* et *matériaux* d'après leur contenu réel.
- **Textures** : png, jpg, tga, bmp, webp, tiff, exr, hdr, gif.
- **DayZ** : textures `.paa` (DXT1 et DXT5, y compris les `_nohq` / `_smdi` aux canaux permutés). Les `.p3d` sont listés sans vignette.
- Recherche par nom de fichier ou de dossier, filtre par type, tri par date, nom, taille ou dossier.
- Glisser-déposer d'un ou plusieurs fichiers vers Blender ou une autre application.

L'interface est en français si ton système l'est, en anglais sinon. Pour forcer une langue : `LANGUAGE=fr pickmyassets`.

## Téléchargement (AppImage)

Le plus simple : un seul fichier, rien à installer ni à compiler.

1. Télécharge `PickMyAssets-…-x86_64.AppImage` dans la [dernière version](https://github.com/PathFinderBEon/PickMyAssets/releases/latest).
2. Rends-le exécutable : clic droit > Propriétés > Permissions, ou `chmod +x PickMyAssets-*.AppImage`.
3. Double-clique dessus, puis clique sur **Dossiers** pour ajouter un dossier.

Il faut un PC 64 bits (x86_64) et une distribution récente : Ubuntu 24.04 ou plus, Debian 13, Fedora, Arch... Ubuntu 22.04 et Debian 12 sont trop anciennes. Blender n'est pas inclus : installe-le comme d'habitude pour avoir les vignettes des modèles.

Si rien ne démarre à cause de FUSE, lance-le avec `--appimage-extract-and-run`.

## Installation depuis les sources

Il faut Rust (avec `cargo`), un compilateur C, GTK 4.12 ou plus récent, et Blender pour les vignettes des modèles. Sans Blender, les textures et les `.blend` avec aperçu intégré fonctionnent quand même.

| Distribution | Paquets |
|---|---|
| Arch, CachyOS | `rust gtk4 base-devel blender` |
| Fedora | `cargo gcc gtk4-devel blender` |
| Debian, Ubuntu | `cargo build-essential libgtk-4-dev blender` |

Développé et testé sous CachyOS (KDE Plasma, Wayland) avec Blender 5.2. L'AppImage est aussi lancée automatiquement sur Ubuntu 24.04, Debian 13, Fedora et Arch, mais seulement avec des images et sans Blender : les retours de vrais bureaux sont les bienvenus dans les [issues](https://github.com/PathFinderBEon/PickMyAssets/issues).

```sh
git clone https://github.com/PathFinderBEon/PickMyAssets.git
cd PickMyAssets
sh installer.sh
```

Le script compile le programme et l'installe pour l'utilisateur courant seulement, dans `~/.local`. Clique ensuite sur **Dossiers** pour ajouter un dossier.

## Bon à savoir

- Blender est cherché dans `$PICKMYASSETS_BLENDER`, puis `~/Documents/blender-*`, puis le `PATH`.
- Les liens symboliques, les fichiers cachés et les autres disques montés dans un dossier sont ignorés.
- Les vignettes sont dans `~/.cache/pickmyassets` (effaçable sans risque), la liste des dossiers dans `~/.config/pickmyassets/dossiers.txt`.
- `pickmyassets --check DOSSIER` fabrique toutes les vignettes sans fenêtre ; `pickmyassets --classify DOSSIER` liste les `.blend` d'après leur contenu.

## Crédits

Idée, choix et tests : PathFinderBEon. Code écrit par Claude (Anthropic).

## Licence

[GPL-3.0-or-later](LICENSE). Projet sans lien avec Bohemia Interactive ni la Blender Foundation.
