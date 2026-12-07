/**
 * MATERIAL-TESTRASTER (Laser, wie der "Material Test" in LightBurn)
 *
 * Ein Raster aus kleinen Feldern: von links nach rechts steigt die Leistung, von oben nach unten
 * die Geschwindigkeit (oder der Linienabstand beim Füllen). Jedes Feld bekommt seine Werte über
 * shape.laserOverride (siehe laserLayers.effectiveLayer) – so entstehen keine Dutzend neuen Ebenen.
 * Beschriftet wird mit der Einzellinien-Schrift (singleLine.ts) auf einer eigenen, schwachen Ebene.
 * Einfügen und Ebenen macht src-ui/mtinsert.rs (WebAssembly); testShapes bleibt hier (Node-Test).
 */
import { loadSettings, saveSettings } from "./genRun";
import { app } from "./editorState";
import { createPolyline, newId, type Pt } from "../shapeTransform";
import { getLayers, addLayer, updateLayer, LaserLayer } from "../laserLayers";
import { isLaser } from "../machineMode";
import { t } from "../i18n/i18n";
import type { MaterialTestOptions } from "../materialGrid";
import { rustOnly } from "../wasm/rustNow";
import { loadRustUi, rustUiNow } from "../rustUi";

export type { MaterialTestOptions, RowVar } from "../materialGrid";

function host() {
  return { getLayers, updateLayer, addLayer, testShapes, t, newId, createPolyline, app };
}

/** Ebene mit diesem Namen holen oder anlegen und auf die Werte setzen (src-ui/mtinsert.rs) */
export function ensureLayer(name: string, data: Partial<LaserLayer>): LaserLayer { return rustUiNow()!.mt_ensure_layer(host(), name, data); }

type TestShapes = { cells: { pts: Pt[]; power: number; speed: number; interval: number }[]; labels: { pts: Pt[]; closed: boolean }[] };

/** Felder (mit ihren Werten) und Beschriftungs-Linien in Welt-Pixeln – nur Rust (testcard.rs, als WebAssembly); sonst Fehler */
export function testShapes(o: MaterialTestOptions): TestShapes {
  return rustOnly<TestShapes>("material_test_check", { o: JSON.parse(JSON.stringify(o)) }, "materialTest", (x: unknown) => x,
    (x: any) => Array.isArray(x?.cells) && Array.isArray(x.labels) && x.cells.every((c: any) => Array.isArray(c.pts) && [c.power, c.speed, c.interval].every(Number.isFinite)));
}

/** Raster einfügen (Ebenen, Felder mit ihren Werten, Beschriftung) – src-ui/mtinsert.rs; gibt die Zahl der Felder zurück */
export function insertTest(o: MaterialTestOptions): Promise<number> {
  return rustUiNow()?.mt_insert_test(host(), o) ?? Promise.reject(new Error("materialTest: Rust (WebAssembly) is not available"));
}

/** Fenster öffnen – ein Rust-Teil (src-ui/mtestw.rs); hier nur die Werkzeuge des Fensters */
export function openMaterialTestDialog(log: (s: string) => void, done: () => void) {
  void loadRustUi().then(ui => ui!.material_test_open({ t, log, done, isLaser, loadSettings, saveSettings, insertTest }));
}
