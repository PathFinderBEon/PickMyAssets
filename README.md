# PickMyAssets

> *Pick my assets. Look, drag, but don't touch: it's read-only.*

**A read-only 3D asset browser for Linux** (Rust + GTK4). It shows thumbnails of your models, `.blend` files, textures and DayZ `.paa` files, and lets you drag them straight into Blender.

It never moves, renames, copies or modifies your files: your folders stay exactly as you organised them.

[Version française](README.fr.md)

## Why this project

I use Linux every day, seven days a week, and like many of us I keep running into the same thing: a handy tool exists, but only on Windows. Linux users are often forgotten.

PickMyAssets is here to fill one of those gaps, and it is **completely free**: no paid version, no account, no subscription, no ads. The code is open, so it can stay that way.

To be clear, I am not a programmer and I don't pretend to be one. I needed this tool, I decided how it should work and I test it on my own library; the code was written by Claude, an AI. The point is not to show off code, it is to share something useful.

![PickMyAssets](captures/pickmyassets.png)

## Features

- **Models**: fbx, obj, glb/gltf, stl, ply, usd, abc, rendered by Blender in the background, only when they appear on screen.
- **.blend files**: uses the embedded preview, or renders one if there is none. Files are sorted into *meshes* and *materials* from their actual content.
- **Textures**: png, jpg, tga, bmp, webp, tiff, exr, hdr, gif.
- **DayZ**: `.paa` textures (DXT1 and DXT5, including swizzled `_nohq` / `_smdi`). `.p3d` files are listed without a thumbnail.
- Search by file or folder name, filter by type, sort by date, name, size or folder.
- Drag and drop one or several files into Blender or any other application.

The interface is in English, or in French if your system is. To force one: `LANGUAGE=en pickmyassets`.

## Install

You need Rust (with `cargo`), a C compiler, GTK 4.12 or newer, and Blender for model thumbnails. Without Blender, textures and `.blend` files with an embedded preview still work.

| Distribution | Packages |
|---|---|
| Arch, CachyOS | `rust gtk4 base-devel blender` |
| Fedora | `cargo gcc gtk4-devel blender` |
| Debian, Ubuntu | `cargo build-essential libgtk-4-dev blender` |

Developed and tested on CachyOS (KDE Plasma, Wayland) with Blender 5.2. Other distributions have not been tested yet.

```sh
git clone https://github.com/PathFinderBEon/PickMyAssets.git
cd PickMyAssets
sh installer.sh
```

This builds the program and installs it for the current user only, in `~/.local`. Then click **Folders** to add a folder.

## Good to know

- Blender is looked up in `$PICKMYASSETS_BLENDER`, then `~/Documents/blender-*`, then your `PATH`.
- Symbolic links, hidden files and other disks mounted inside a folder are skipped.
- Thumbnails are stored in `~/.cache/pickmyassets` (safe to delete), the folder list in `~/.config/pickmyassets/dossiers.txt`.
- `pickmyassets --check FOLDER` builds every thumbnail without a window; `pickmyassets --classify FOLDER` lists `.blend` files by content.

## Credits

Idea, choices and testing: PathFinderBEon. Code written by Claude (Anthropic).

## License

[GPL-3.0-or-later](LICENSE). Not affiliated with Bohemia Interactive or the Blender Foundation.
