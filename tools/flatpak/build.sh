#!/usr/bin/env bash
# CNC Craft als Flatpak bauen (Linux, braucht flatpak + flatpak-builder): aus dem fertigen .deb.
#   tools/flatpak/build.sh <datei.deb> <version> <ziel-ordner> [GPG-Kennung]
# Ergebnis: repo/ (Paketquelle für den Webserver) und CNC.Craft_<version>_x86_64.flatpak (eine Datei).
# Beide kennen die Adresse der Paketquelle, Updates kommen danach von selbst.
set -euo pipefail
DEB=$(realpath "$1"); VERSION=$2; mkdir -p "$3"; OUT=$(realpath "$3"); KEY=${4:-}
ID=io.github.andys_3d_world.cnc-craft
URL=https://andys-3d-world.github.io/cnc-craft/flatpak
ROOT=$(cd "$(dirname "$0")/../.." && pwd); F=$ROOT/native/flatpak; W=$F/work
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "bad version: $VERSION"; exit 1; }
rm -rf "$W"; mkdir -p "$W/pkg"
dpkg-deb -x "$DEB" "$W/pkg"
cp "$F/cnc-craft.sh" "$F/$ID.desktop" "$ROOT/LICENSE" "$W/"
cp "$ROOT/native/linux/cnc-craft-mime.xml" "$W/mime.xml"
cp "$ROOT/src-tauri/icons/icon.png" "$W/icon-512.png"
cp "$ROOT/src-tauri/icons/128x128.png" "$W/icon-128.png"
cp "$ROOT/src-tauri/icons/app-icon.svg" "$W/icon.svg"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$(date -u +%F)/" "$F/metainfo.xml.in" > "$W/metainfo.xml"
SIGN=(); [ -z "$KEY" ] || SIGN=(--gpg-sign="$KEY")
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --force-clean --disable-rofiles-fuse --install-deps-from=flathub --state-dir="$OUT/state" \
  --default-branch=stable --repo="$OUT/repo" "${SIGN[@]}" "$OUT/build" "$F/$ID.yml"
flatpak build-update-repo --title="CNC Craft" --default-branch=stable --prune "${SIGN[@]}" "$OUT/repo"
PUB=(); LINE=
if [ -n "$KEY" ]; then
  gpg --export "$KEY" > "$OUT/key.gpg"; PUB=(--gpg-keys="$OUT/key.gpg"); LINE="GPGKey=$(base64 -w0 "$OUT/key.gpg")"
fi
flatpak build-bundle --repo-url="$URL/repo/" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "${PUB[@]}" "${SIGN[@]}" "$OUT/repo" "$OUT/CNC.Craft_${VERSION}_x86_64.flatpak" "$ID" stable
# kleine Datei für „mit einem Klick installieren“
cat > "$OUT/cnc-craft.flatpakref" <<REF
[Flatpak Ref]
Name=$ID
Branch=stable
Title=CNC Craft
Url=$URL/repo/
SuggestRemoteName=cnc-craft
Homepage=https://andys-3d-world.github.io/cnc-craft/
Icon=https://andys-3d-world.github.io/cnc-craft/assets/favicon.png
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
$LINE
REF
ls -la "$OUT"
