/**
 * FENSTER „3D-KÖRPER“ (Rechnung in editor/body3d.ts)
 *
 * Geschlossene Formen auswählen → „Auswahl hochziehen“: ein neuer Schritt in der Zeitleiste. Jeder Schritt nimmt die
 * Fläche dazu (Aufbauen) oder weg (Ausschneiden), ab einer Höhe um eine Höhe (negativ = nach unten). Vorschlag:
 * der erste Schritt baut die Platte in Materialdicke auf, jeder weitere schneidet 5 mm von der Oberkante aus.
 * Die Schritte hängen an der ersten Profil-Form (s.feat3d) – sie werden mit dem Projekt gespeichert, sind Teil von
 * Rückgängig und folgen jeder Änderung der Skizze. Live-Vorschau rechts, Speichern als binäres STL (Pfad aus dem Dialog,
 * danach nie verändern). Ablauf: src-ui/bodyh.rs, Fenster: src-ui/body.rs; gerechnet wird über diesen host.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import { app } from "../editor/editorState";
import { selectedShapes } from "../editor/selection";
import { MM_TO_PIXEL, createPolyline, isClosedShape, newId } from "../shapeTransform";
import { Viewer3D } from "../view3d/viewer3d";
import { regionOf, shellBounds, shellMeshes, stlBinary, type Shell } from "../view3d/solid";
import { bodyShells, topOf, volume, zRange, type Feature } from "../editor/body3d";
import { bodyPlan, featsForRust } from "../editor/body3dRust";
import { solidInRust } from "../view3d/solidRust";
import { isMill } from "../machineMode";
import { getTools, CONE_TYPES } from "../toolLibrary";
import { getStock } from "../stock";
import { checkpoint } from "../editor/history";

type Entry = { f: Feature; owner: any };

function host() {
  return {
    t, keysWithPrefix, save, writeFile, app, selectedShapes, MM_TO_PIXEL, createPolyline, isClosedShape, newId, Viewer3D, regionOf, shellBounds, shellMeshes,
    stlBinary, bodyShells, topOf, volume, zRange, bodyPlan, featsForRust, solidInRust, isMill, getTools, CONE_TYPES, getStock, checkpoint,
  };
}

/** Alle Schritte der Zeichnung in ihrer Reihenfolge */
export function allFeatures(): Entry[] {
  return rustUiNow()!.body_all_features(host());
}

/** Der Körper aus allen eingeschalteten Schritten */
export function bodyNow(): Shell[] {
  return rustUiNow()!.body_now(host());
}

/** Fenster öffnen; addSelection: die ausgewählten geschlossenen Formen gleich als neuen Schritt anlegen */
export function openBodyDialog(log: (s: string) => void, addSelection: boolean, redraw: () => void) {
  const ui = rustUiNow();
  if (ui) ui.body_dialog_open(host(), log, addSelection, redraw);
  else void loadRustUi().then(u => u!.body_dialog_open(host(), log, addSelection, redraw));
}
