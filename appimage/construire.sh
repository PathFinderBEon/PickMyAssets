#!/bin/bash
# Fabrique PickMyAssets-<version>-x86_64.AppImage. Prévu pour Ubuntu 24.04 (voir .github/workflows/appimage.yml) :
# construite sur un système plus récent, l'AppImage ne marcherait pas sur les distributions plus anciennes.
set -euo pipefail
cd "$(dirname "$0")/.."
ID=io.github.PathFinderBEon.PickMyAssets
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
T=target/appimage; D=$T/AppDir
rm -rf "$T"; mkdir -p "$T"

telecharger() { # url sha256 fichier
    curl -fsSL --retry 3 -o "$3" "$1"
    echo "$2  $3" | sha256sum -c -
    chmod +x "$3"
}
telecharger https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage \
    c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d "$T/linuxdeploy"
telecharger https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$T/appimagetool"
telecharger https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$T/runtime"
export APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1

cargo build --release --locked

# Programme, menu, icônes, licence
install -Dm755 target/release/pickmyassets "$D/usr/bin/pickmyassets"
for t in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "icones/$t.png" "$D/usr/share/icons/hicolor/${t}x${t}/apps/$ID.png"
done
mkdir -p "$D/usr/share/applications"
cat > "$D/usr/share/applications/$ID.desktop" <<FIN
[Desktop Entry]
Type=Application
Name=PickMyAssets
Comment=Read-only browser for 3D assets, textures and PAA files
Comment[fr]=Navigateur d'assets 3D, textures et PAA (lecture seule)
Exec=pickmyassets
Icon=$ID
Categories=Graphics;3DGraphics;
FIN
install -Dm644 LICENSE "$D/usr/share/doc/pickmyassets/LICENSE"

# Lecteur SVG de gdk-pixbuf (icônes de GTK)
LIB=/usr/lib/x86_64-linux-gnu
CHARGEURS=$(pkg-config --variable=gdk_pixbuf_moduledir gdk-pixbuf-2.0)
mkdir -p "$D/usr/lib/gdk-pixbuf-2.0/loaders" "$D/usr/lib/gio/modules"
cp "$CHARGEURS"/libpixbufloader*svg.so "$D/usr/lib/gdk-pixbuf-2.0/loaders/"
"$LIB/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders" "$CHARGEURS"/libpixbufloader*svg.so \
    | sed "s|$CHARGEURS|@ICI@/usr/lib/gdk-pixbuf-2.0/loaders|" > "$D/usr/lib/gdk-pixbuf-2.0/loaders.cache.in"

# Bibliothèques (GTK 4 et le reste)
"$T/linuxdeploy" --appdir "$D" --executable "$D/usr/bin/pickmyassets" \
    --desktop-file "$D/usr/share/applications/$ID.desktop" --icon-file icones/256.png --icon-filename "$ID" \
    --deploy-deps-only "$D/usr/lib/gdk-pixbuf-2.0/loaders" --custom-apprun appimage/AppRun
patchelf --set-rpath '$ORIGIN/../..' "$D"/usr/lib/gdk-pixbuf-2.0/loaders/*.so

# Réglages de GTK (boîte « choisir un dossier ») et icônes symboliques
mkdir -p "$D/usr/share/glib-2.0/schemas"
cp /usr/share/glib-2.0/schemas/org.gtk.gtk4.*.gschema.xml "$D/usr/share/glib-2.0/schemas/"
glib-compile-schemas "$D/usr/share/glib-2.0/schemas"
mkdir -p "$D/usr/share/icons/Adwaita"
cp -r /usr/share/icons/Adwaita/symbolic /usr/share/icons/Adwaita/index.theme "$D/usr/share/icons/Adwaita/"
# Licences des bibliothèques embarquées
for l in "$D"/usr/lib/*.so*; do
    p=$(dpkg -S "$(basename "$l")" 2>/dev/null | head -1 | cut -d: -f1) || true
    [ -n "$p" ] && [ -e "/usr/share/doc/$p/copyright" ] && install -Dm644 "/usr/share/doc/$p/copyright" "$D/usr/share/doc/$p/copyright"
done

ARCH=x86_64 "$T/appimagetool" --no-appstream --runtime-file "$T/runtime" "$D" "$T/PickMyAssets-$VERSION-x86_64.AppImage"
ls -lh "$T"/*.AppImage; ls "$D/usr/lib"
