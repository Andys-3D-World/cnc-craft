/**
 * BUCHSTABEN-STECKER-GENERATOR – Fenster (Extras): Zeichen eingeben (jedes Zeichen ein Stecker oder alles auf einem),
 * Rahmen, Rand und Halterung wählen, Vorschau aller Stecker, „Aufs Bett“ legt sie in Reihen aufs Bett (jeder eine Gruppe).
 * Die Geometrie entsteht in letterTopper.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { bounds, type XY } from "../nameConnect";
import type { OrnamentText } from "../ornament";
import { TOPPER_SHAPES, TOPPER_EDGES, TOPPER_MOUNTS, type TopperOptions, type TopperResult } from "../letterTopper";

const KEY = "cnc_craft_lettertopper";
interface Opts extends TopperOptions { text: string; single: boolean; font: string; bold: boolean }
const DEF: Opts = { shape: "oval", edge: "scallop", w: 48, h: 60, ring: 4, mount: "stick", stickW: 5, stickL: 60, holeD: 4, thicken: 0,
  text: "ABC", single: false, font: "Pacifico", bold: false };
const GAP = 5; // Abstand der Stecker auf dem Bett (mm)

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["w", "h", "ring", "stickW", "stickL", "holeD", "thicken"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["text", "font"] as const) if (typeof s[k] === "string") o[k] = s[k].slice(0, 80);
    for (const k of ["single", "bold"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    if (TOPPER_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (TOPPER_EDGES.includes(s.edge)) o.edge = s.edge;
    if (TOPPER_MOUNTS.includes(s.mount)) o.mount = s.mount;
    return o;
  } catch { return { ...DEF }; }
}

const traceCache = new Map<string, OrnamentText>();
/** Zeichen nachzeichnen: geschlossene Konturen als Fläche (Gerade/Ungerade), Einzellinien-Schrift als Linien */
async function trace(s: string, o: Opts): Promise<OrnamentText> {
  const key = JSON.stringify([s, o.font, o.bold]);
  const hit = traceCache.get(key);
  if (hit) return hit;
  const tr = (await traceTextWithFont({ text: s, font: o.font, heightMm: 10, bold: o.bold, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  let res: OrnamentText;
  if (tr.closed?.some(c => !c)) res = { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  else {
    const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
    res = { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
  }
  traceCache.set(key, res);
  if (traceCache.size > 200) traceCache.delete(traceCache.keys().next().value!);
  return res;
}

/** Texte für das Fenster in Rust (src-ui/lt.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("lt."), "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("letterTopper", 20);
  return out;
}

/** Werte merken, Stecker aufs Bett, melden – für beide Fenster */
function insertToppers(o: Opts, list: TopperResult[], chars: string[], log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  placeToppers(list, chars);
  log(t("lt.done", { n: list.length }));
  done();
}

export function openLetterTopperDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/lt.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    // die Schrift liest weiter das Fenster: Zeichen nachzeichnen (mit Zwischenspeicher) und die Schriftauswahl
    const host = {
      trace: (s: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void trace(s, { ...DEF, font, bold }).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_letter_topper_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), host, (json: string) => {
      const { o, list, chars } = JSON.parse(json) as { o: Opts; list: TopperResult[]; chars: string[] };
      insertToppers(o, list, chars, log, done);
    });
  }));
}

/** Stecker in Reihen aufs Bett (links unten, 10 mm Rand), jeder eine Gruppe; Schnitt stärkste, Linien schwächste Linien-Ebene */
function placeToppers(list: TopperResult[], chars: string[]) {
  const st = app();
  const bed = bedSizeMm();
  const layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const mark = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const made: any[] = [];
  let x = 10, y = 10, rowH = 0;
  list.forEach((r, i) => {
    const b = bounds(r.cut), w = b.x1 - b.x0, h = b.y1 - b.y0;
    if (x > 10 && x + w > bed.w - 10) { x = 10; y += rowH + GAP; rowH = 0; }
    const dx = x - b.x0, dy = y - b.y0;
    const px = (m: MultiPolygon): MultiPolygon => m.map(p => p.map(rg => rg.map(([qx, qy]) => [(qx + dx) * MM_TO_PIXEL, (qy + dy) * MM_TO_PIXEL] as [number, number])));
    const groupId = "topper-" + newId(), source = chars[i].slice(0, 40);
    made.push(...toShapes(px(r.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    for (const l of r.lines) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
    x += w + GAP; rowH = Math.max(rowH, h);
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
