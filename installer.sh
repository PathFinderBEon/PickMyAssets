#!/bin/sh
# Compile et installe assets137 pour l'utilisateur courant.
set -e
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/assets137 "$HOME/.local/bin/assets137"
icones="$HOME/.local/share/icons/hicolor"
for t in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "icones/$t.png" "$icones/${t}x${t}/apps/io.github.PathFinderBEon.assets137.png"
done
gtk-update-icon-cache -f -t "$icones" >/dev/null 2>&1 || true
mkdir -p "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/io.github.PathFinderBEon.assets137.desktop" <<FIN
[Desktop Entry]
Type=Application
Name=assets137
Comment=Navigateur d'assets 3D, textures et PAA (lecture seule)
Exec=$HOME/.local/bin/assets137
Icon=io.github.PathFinderBEon.assets137
Categories=Graphics;3DGraphics;
FIN
kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
echo "Installé : $HOME/.local/bin/assets137"
