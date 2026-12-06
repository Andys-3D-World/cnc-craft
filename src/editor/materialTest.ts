/**
 * MATERIAL-TESTRASTER (Laser, wie der "Material Test" in LightBurn)
 *
 * Ein Raster aus kleinen Feldern: von links nach rechts steigt die Leistung, von oben nach unten
 * die Geschwindigkeit (oder der Linienabstand beim Füllen). Jedes Feld bekommt seine Werte über
 * shape.laserOverride (siehe laserLayers.effectiveLayer) – so entstehen keine Dutzend neuen Ebenen.
 * Beschriftet wird mit der Einzellinien-Schrift (singleLine.ts) auf einer eigenen, schwachen Ebene.
 */
import { loadSettings, saveSettings } from "./genRun";
import { app } from "./editorState";
import { createPolyline, newId, type Pt } from "../shapeTransform";
import { getLayers, addLayer, updateLayer, LaserLayer, LaserMode } from "../laserLayers";
import { isLaser } from "../machineMode";
import { t } from "../i18n/i18n";
import type { MaterialTestOptions } from "../materialGrid";
import { rustOnly } from "../wasm/rustNow";
import { loadRustUi } from "../rustUi";

export type { MaterialTestOptions, RowVar } from "../materialGrid";

/** Ebene mit diesem Namen holen oder anlegen und auf die Werte setzen */
export function ensureLayer(name: string, data: Partial<LaserLayer>): LaserLayer {
  const ex = getLayers().find(l => l.name === name);
  if (ex) { updateLayer(ex.id, data); return getLayers().find(l => l.id === ex.id)!; }
  return addLayer({ name, ...data });
}

type TestShapes = { cells: { pts: Pt[]; power: number; speed: number; interval: number }[]; labels: { pts: Pt[]; closed: boolean }[] };

/** Felder (mit ihren Werten) und Beschriftungs-Linien in Welt-Pixeln – nur Rust (testcard.rs, als WebAssembly); sonst Fehler */
export function testShapes(o: MaterialTestOptions): TestShapes {
  return rustOnly<TestShapes>("material_test_check", { o: JSON.parse(JSON.stringify(o)) }, "materialTest", (x: unknown) => x,
    (x: any) => Array.isArray(x?.cells) && Array.isArray(x.labels) && x.cells.every((c: any) => Array.isArray(c.pts) && [c.power, c.speed, c.interval].every(Number.isFinite)));
}

export async function insertTest(o: MaterialTestOptions): Promise<number> {
  // das Raster samt Beschriftung rechnet nur Rust (testcard.rs, material_test_check)
  const T = testShapes(o);
  const mode: LaserMode = o.mode;
  const testLayer = ensureLayer(t("mt.layer." + mode), { mode, passes: o.passes, interval: o.interval, speed: o.speed, power: o.pMax });
  const gid = "mtest-" + newId();
  const src = t("mt.title");
  const made: any[] = [];
  for (const c of T.cells) {
    made.push(createPolyline(c.pts, true, "on-line", {
      groupId: gid, source: src, laserLayerId: testLayer.id,
      laserOverride: { power: c.power, speed: c.speed, interval: c.interval }
    }));
  }
  if (o.labels) {
    const labLayer = ensureLayer(t("mt.labelLayer"), { mode: "line", power: o.labelPower, speed: o.labelSpeed, passes: 1 });
    for (const lb of T.labels) made.push(createPolyline(lb.pts, lb.closed, "on-line", { groupId: gid, source: src, laserLayerId: labLayer.id }));
  }
  const st = app();
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return T.cells.length;
}

/** Fenster öffnen – ein Rust-Teil (src-ui/mtestw.rs); hier nur die Werkzeuge des Fensters */
export function openMaterialTestDialog(log: (s: string) => void, done: () => void) {
  void loadRustUi().then(ui => ui!.material_test_open({ t, log, done, isLaser, loadSettings, saveSettings, insertTest }));
}
