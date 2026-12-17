#!/bin/sh
# Compile et installe PickMyAssets pour l'utilisateur courant.
# Builds and installs PickMyAssets for the current user.
set -e
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/pickmyassets "$HOME/.local/bin/pickmyassets"
icones="$HOME/.local/share/icons/hicolor"
for t in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "icones/$t.png" "$icones/${t}x${t}/apps/io.github.PathFinderBEon.PickMyAssets.png"
done
gtk-update-icon-cache -f -t "$icones" >/dev/null 2>&1 || true
mkdir -p "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/io.github.PathFinderBEon.PickMyAssets.desktop" <<FIN
[Desktop Entry]
Type=Application
Name=PickMyAssets
Comment=Read-only browser for 3D assets, textures and PAA files
Comment[fr]=Navigateur d'assets 3D, textures et PAA (lecture seule)
Exec=$HOME/.local/bin/pickmyassets
Icon=io.github.PathFinderBEon.PickMyAssets
Categories=Graphics;3DGraphics;
FIN
kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
echo "Installé / Installed: $HOME/.local/bin/pickmyassets"
