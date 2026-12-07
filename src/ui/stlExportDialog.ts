/**
 * STL FÜR DEN 3D-DRUCK (Extras → STL exportieren)
 *
 * Die Auswahl (ohne Auswahl: alles) wird zu einem Körper; die Formen sind in Gruppen eingeteilt (Laser: je Ebene, Fräse:
 * je Bearbeitungsart, Plasma: eine Gruppe), jede ist Grundkörper, Vertiefung, Erhebung oder bleibt weg. Ablauf:
 * src-ui/stlh.rs, Fenster: src-ui/stl.rs, Körper und STL-Daten: view3d/solid. Hier bleibt die Brücke (Datei-Dialog,
 * Schreiben über Tauri, 3D-Betrachter).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { app } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { selectedShapes } from "../editor/selection";
import { isClosedShape } from "../shapeTransform";
import { layerForShape } from "../laserLayers";
import { isLaser, isPlasma } from "../machineMode";
import { Viewer3D } from "../view3d/viewer3d";
import { buildSolid, shellMeshes, stlBinary, shellBounds } from "../view3d/solid";
import { solidInRust, partsForRust } from "../view3d/solidRust";

function host() {
  return { t, keysWithPrefix, app, selectedShapes, isClosedShape, layerForShape, isLaser, isPlasma, Viewer3D, buildSolid, shellMeshes, stlBinary,
    shellBounds, solidInRust, partsForRust, save, writeFile };
}

export function openStlExport(log: (s: string) => void) {
  void loadRustUi().then(ui => ui?.stl_export_open(host(), log));
}
