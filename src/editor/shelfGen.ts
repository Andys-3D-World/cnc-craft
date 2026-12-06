/**
 * STECKREGAL – Fenster (Generatoren): Maße, Anzahl Böden, Materialdicke, Spiel, Fräser + Dogbones, Füße.
 * Vorschau zeigt das Regal von vorne und alle Teile so, wie sie aufs Bett kommen (Reihen in Bettbreite).
 * Geometrie: shelf.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon } from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { layoutParts, type ShelfOptions, type ShelfResult } from "../shelf";
import { RELIEFS } from "../joints";

const KEY = "cnc_craft_shelf";
const DEF: ShelfOptions = { width: 600, height: 800, depth: 250, shelves: 4, thickness: 18, bottom: 80, top: 30, overhang: 20,
  clearance: 0.3, tool: 6, relief: "dogbone", feet: true };
const NUMS = ["width", "height", "depth", "shelves", "thickness", "bottom", "top", "overhang", "clearance"] as const;

function load(): ShelfOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: ShelfOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (RELIEFS.includes(s.relief)) o.relief = s.relief;
    if (typeof s.feet === "boolean") o.feet = s.feet;
    return o;
  } catch { return { ...DEF }; }
}

/** Warnungen, die slotparts.rs für das Regal melden kann (Schlüssel der Übersetzung) */
const SHELF_WARNINGS = ["shelf.warnFeet", "shelf.warnSpacing", "shelf.warnEdge", "shelf.warnOverhang", "shelf.warnTool", "shelf.warnNoRelief"];

/** Texte für das Fenster in Rust (src-ui/shelf.rs), schon übersetzt – die Warnungen von slotparts.rs dazu */
function rustTexts(): Record<string, string> {
  const keys = ["shelf.title", "shelf.desc", "shelf.width", "shelf.height", "shelf.depth", "shelf.shelves", "shelf.thickness", "shelf.bottom",
    "shelf.top", "shelf.overhang", "shelf.clearance", "joint.tool", "joint.relief", "joint.relief.dogbone", "joint.relief.none", "shelf.feet",
    "shelf.info", "shelf.how", "shelf.warnBed", "shelf.place", "dlg.cancel", ...SHELF_WARNINGS];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("shelf", 20);
  return out;
}

export function openShelfDialog(log: (s: string) => void, done: () => void) {
  const init = load();
  const tool = getMachineMode() === "mill" ? toolForShape(null) : null;
  init.tool = tool && tool.diameter > 0 ? tool.diameter : 0;
  // das Fenster selbst läuft in Rust (src-ui/shelf.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const bed = bedSizeMm();
    ui!.open_shelf_dialog(JSON.stringify(rustTexts()), JSON.stringify(init), bed.w, bed.h, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: ShelfOptions; r: ShelfResult };
      saveSettings(KEY, o);
      placeShelf(r);
      log(t("shelf.done", { n: r.parts.length }));
      done();
    });
  }));
}

/** Teile in Reihen (Bettbreite), zusammen mittig – passt es nicht, ab der linken unteren Ecke */
function placeShelf(r: ShelfResult) {
  const st = app();
  const bed = bedSizeMm();
  const L = layoutParts(r.parts, bed.w);
  const ox = Math.max(0, (bed.w - L.w) / 2), oy = Math.max(0, (bed.h - L.h) / 2);
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const made: any[] = [];
  r.parts.forEach((p, i) => {
    const [ax, ay] = L.at[i];
    const px: MultiPolygon = p.area.map(poly => poly.map(rg => rg.map(([x, y]) => [(x + ax + ox) * MM_TO_PIXEL, (y + ay + oy) * MM_TO_PIXEL] as [number, number])));
    const groupId = "shelf-" + newId(), source = t(p.kind === "side" ? "shelf.side" : "shelf.board").slice(0, 40);
    made.push(...toShapes(px, cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
