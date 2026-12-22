#!/usr/bin/env bash
# Gebautes Flatpak einrichten und starten (Linux, ohne Bildschirm über xvfb): Startet es, findet es Schriften, Bett und Geräte?
# Zuerst die einzelne Datei, dann wie auf der Webseite: über die Paketquelle, mit Prüfung der Unterschrift.
#   tools/flatpak/check.sh <ordner von build.sh> <ordner für Bilder>
set -euo pipefail
ID=io.github.andys_3d_world.cnc-craft
D=$(realpath "$1"); F=$(echo "$D"/*.flatpak); mkdir -p "$2"; OUT=$(realpath "$2")
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y --noninteractive "$F"
flatpak info --user --show-permissions "$ID"
in_box() { flatpak run --user --command=sh "$ID" -c "$1"; }
echo "--- libraries"; in_box 'ldd /app/bin/cnc-craft-bin' | tee "$OUT/ldd.txt"; ! grep 'not found' "$OUT/ldd.txt"
echo "--- fonts"; in_box 'find /usr/share/fonts -name "*.ttf" | grep -iE "dejavu|noto|inter" | head -20; ls /app/lib/*'
echo "--- devices"; in_box 'ls /dev | tr "\n" " "; ls -d /run/udev /run/udev/data'
echo "--- MCP bridge"
# bis 0.6.6 gab es sie noch nicht
! in_box 'grep -q nat.mcp.title /app/bin/cnc-craft-bin' || in_box 'echo "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}" | cnc-craft --mcp' | tee "$OUT/mcp.txt"
[ ! -f "$OUT/mcp.txt" ] || grep -q '"name":"cnc-craft"' "$OUT/mcp.txt"
echo "--- window"
# HOME gehört zum Rechner: das Bild muss dort ankommen, sonst fehlt der Zugriff auf Dateien
shot() {
  echo "$2" > "$HOME/$1.json"
  timeout 120 xvfb-run -a -s "-screen 0 1440x900x24" flatpak run --user --env=CNC_NATIVE_SHOT="$HOME/$1.png" \
    --env=CNC_NATIVE_SHOT_AFTER=4 --env=CNC_NATIVE_SCENE="$HOME/$1.json" "$ID"
  mv "$HOME/$1.png" "$OUT/"; rm "$HOME/$1.json"
}
shot start '[]'
shot box '[{"open":"boxgen","set":{"type":"chest"},"view3d":true}]'
[ "$(stat -c %s "$OUT/start.png")" -gt 20000 ]
ls "$HOME/.local/share" "$HOME/.var/app/$ID/data"
echo "--- package source"
flatpak uninstall --user -y --noninteractive "$ID"; flatpak remotes --user
python3 -m http.server 8123 --bind 127.0.0.1 --directory "$D" >/dev/null 2>&1 & WEB=$!; trap 'kill $WEB' EXIT; sleep 1
sed 's|^Url=.*|Url=http://127.0.0.1:8123/repo/|' "$D/cnc-craft.flatpakref" > "$OUT/local.flatpakref"
flatpak install --user -y --noninteractive --from "$OUT/local.flatpakref"
flatpak remotes --user --columns=name,url,options; flatpak update --user -y --noninteractive "$ID"
flatpak info --user "$ID"
