/**
 * FORMBOX – Fenster (Generatoren): Form wählen (Grundform, Saison, Buchstabe/Ziffer, eigene Form aus der Auswahl), Größe, Höhe, Wandart.
 * Vorschau 2D (alle Teile) und 3D (fertige Kiste). „Aufs Bett“ wie beim Box-Generator. Geometrie und Prüfungen: shapeBox.ts.
 */
import { icon } from "../ui/icons";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { loadSettings, saveSettings, matchDefaults, editContext } from "./genRun";
import { bedSizeMm } from "./editorState";
import { selectedShapes } from "./selection";
import { MM_TO_PIXEL, shapeToPaths } from "../shapeTransform";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { getMachineMode } from "../machineMode";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { Box3DView } from "./box3d";
import { panelsToBed } from "./boxGen";
import { sizedArea, packArea, SHAPE_KINDS, WALL_KINDS, type ShapeBoxResult, type ShapeKind, type WallKind } from "../shapeBox";
import type { XY } from "../joints";

const KEY = "cnc_craft_shape_box";
const VIEW_KEY = "cnc_craft_box_view";
const DEF = { kind: "heart", w: 120, d: 100, keep: true, h: 60, t: 3, kerf: 0.1, finger: 10, rim: 3, bend: 9, tool: 0, wall: "flex", lid: true, points: 5,
  text: "A", font: "Open Sans", bold: true, custom: [] as number[][][] };
type Opts = typeof DEF;

function load(): Opts {
  let raw: any = {};
  try { raw = JSON.parse(loadSettings(KEY) || "{}"); } catch { /* egal */ }
  const o: Opts = { ...DEF, ...(getMachineMode() === "mill" ? { wall: "segments" } : {}), ...matchDefaults(DEF, raw) };
  if (!SHAPE_KINDS.includes(o.kind as ShapeKind)) o.kind = DEF.kind;
  if (!WALL_KINDS.includes(o.wall as WallKind)) o.wall = DEF.wall;
  for (const k of ["w", "d", "h", "t", "finger", "rim", "bend"] as const) if (!(o[k] > 0)) o[k] = DEF[k];
  for (const k of ["kerf", "tool"] as const) if (!(o[k] >= 0)) o[k] = DEF[k];
  o.text = o.text.slice(0, 2);
  return o;
}

/** Geschlossene Konturen der Auswahl als Fläche (gerade/ungerade) */
export function selectionArea(): MultiPolygon {
  const rings: Polygon[] = [];
  for (const s of selectedShapes()) for (const p of shapeToPaths(s)) {
    if (!p.closed || p.pts.length < 3) continue;
    const r = p.pts.map(q => [q.x / MM_TO_PIXEL, q.y / MM_TO_PIXEL] as XY);
    rings.push([[...r, r[0]]]);
  }
  if (!rings.length) return [];
  try { return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)); } catch { return []; }
}

/** Buchstabe/Ziffer als Fläche (Einzellinien-Schrift hat keine) – für das Rust-Fenster */
async function letterArea(text: string, font: string, bold: boolean): Promise<MultiPolygon> {
  const tr = (await traceTextWithFont({ text, font, heightMm: 100, bold, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  if (tr.closed?.some(c => !c)) return [];  // Einzellinien-Schrift hat keine Fläche
  const rings: Polygon[] = tr.loops.filter(l => l.length >= 3).map(l => { const r = l.map(p => [p.x, p.y] as XY); return [[...r, r[0]]]; });
  if (!rings.length) return [];
  return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1));
}

/** Texte für das Rust-Fenster */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("fbx."), ...keysWithPrefix("orn.shape."), ...keysWithPrefix("box.p."), ...keysWithPrefix("box.view."),
    "box.t", "box.tool", "box.kerf", "box.create", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("shapeBox", 20);
  return out;
}

/** Werte merken, Platten aufs Bett, melden – für das Rust-Fenster */
function insertShapeBox(b: Opts, r: ShapeBoxResult, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, b);
  panelsToBed(r.panels, t("fbx.title"));
  log(t("box.done", { n: r.panels.length }));
  done();
}

export function openShapeBoxDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const fromSel = selectionArea();
    let view = "2d";
    try { if (localStorage.getItem(VIEW_KEY) === "3d") view = "3d"; } catch { /* egal */ }
    const bed = bedSizeMm();
    // die Schrift und die 3D-Ansicht bleiben beim Fenster
    const host = {
      trace: (text: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void letterArea(text, font, bold).then(r => cb(JSON.stringify(r)), () => cb("[]"));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
      mk3d: (canvas: HTMLCanvasElement) => {
        const v = new Box3DView(canvas);
        return (json: string, th: number, explode: number) => v.setPanels(JSON.parse(json), th, explode);
      },
      saveView: (mode: string) => { try { localStorage.setItem(VIEW_KEY, mode); } catch { /* egal */ } },
    };
    const ctx = { bedW: bed.w, bedH: bed.h, take: fromSel.length ? packArea(sizedArea(fromSel, 100)) : [] };
    ui!.open_shape_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify(ctx), view, host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: ShapeBoxResult };
      insertShapeBox(o, r, log, done);
    });
  }));
}
