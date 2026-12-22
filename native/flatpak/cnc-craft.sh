#!/bin/sh
# Start im Flatpak: Einstellungen, Werkzeuge und Material liegen am selben Ort wie bei AppImage und .deb.
# Wer umsteigt, findet alles wieder (Flatpak zeigte sonst auf einen eigenen, leeren Ordner).
export XDG_DATA_HOME="${HOST_XDG_DATA_HOME:-$HOME/.local/share}"
exec /app/bin/cnc-craft-bin "$@"
