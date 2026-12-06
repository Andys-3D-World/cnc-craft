/**
 * DEKO-ANHÄNGER (früher Weihnachtsschmuck) – Fenster (Generatoren): Thema (Weihnachten, Ostern, Halloween, Jahreszeiten,
 * Liebe) wählen – es filtert Formen, Verzierungen, Aufsätze und Landschaften –, dann Form wählen, Name (und zweite Zeile) eingeben, Vorschau mit Größe,
 * „Aufs Bett“ legt den Anhänger als Gruppe in die Bettmitte. Die Geometrie entsteht in ornament.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline, translateShape } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont, TracedText } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { bounds, union, type XY } from "../nameConnect";
import { SCENE_KINDS } from "../landscape";
import { type Theme } from "../themes";
import { isTheme } from "./themePicker";
import { selectionArea } from "./shapeBoxGen";
import { packArea, sizedArea } from "../shapeBox";
import { ORNAMENT_SHAPES, ORNAMENT_DECOS, ORNAMENT_TOPPERS, type OrnamentOptions, type OrnamentResult, type OrnamentText, type OrnamentHanger, type OrnamentInner } from "../ornament";

const KEY = "cnc_craft_ornament";
interface Opts extends OrnamentOptions { text: string; line2: string; font: string; bold: boolean; theme: Theme; custom?: number[][][] }
const DEF: Opts = { theme: "christmas", shape: "ball", size: 80, points: 5, hanger: "hole", holeD: 4, inner: "engrave", textSize: 100, border: false, deco: "none",
  vertical: false, layers: 1, scene: "trees", seed: 1, topper: "none", text: "Andreas", line2: "", font: "Pacifico", bold: false };
const HANGERS: OrnamentHanger[] = ["hole", "ring", "none"];
const INNERS: OrnamentInner[] = ["engrave", "cut", "band", "score", "layer"];

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["size", "points", "holeD", "textSize"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) > 0) o[k] = Number(s[k]);
    for (const k of ["text", "line2", "font"] as const) if (typeof s[k] === "string") o[k] = s[k].slice(0, 60);
    for (const k of ["bold", "border", "vertical"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    if (s.layers === 2 || s.layers === 3) o.layers = s.layers;
    if (ORNAMENT_TOPPERS.includes(s.topper)) o.topper = s.topper;
    if (SCENE_KINDS.includes(s.scene)) o.scene = s.scene;
    if (isTheme(s.theme)) o.theme = s.theme;
    if (Number.isFinite(Number(s.seed)) && Number(s.seed) > 0) o.seed = Number(s.seed);
    if (ORNAMENT_SHAPES.includes(s.shape) || s.shape === "custom") o.shape = s.shape;
    if (Array.isArray(s.custom)) o.custom = s.custom;
    if (HANGERS.includes(s.hanger)) o.hanger = s.hanger;
    if (INNERS.includes(s.inner)) o.inner = s.inner;
    if (ORNAMENT_DECOS.includes(s.deco)) o.deco = s.deco;
    return o;
  } catch { return { ...DEF }; }
}

/** Schrift nachzeichnen: geschlossene Konturen als Fläche (Gerade/Ungerade), Einzellinien-Schrift als Linien */
export async function traceName(o: Opts): Promise<OrnamentText> {
  const text = [o.text, o.line2].map(s => s.trim()).filter(Boolean).join("\n");
  if (!text) return { area: [], lines: [] };
  // zwei Schichten: mehr Zeilenabstand, damit der Steg unter der ersten Zeile nicht an der zweiten klebt
  const tr: TracedText = (await traceTextWithFont({ text, font: o.font, heightMm: 10, bold: o.bold, italic: false, align: "center",
    lineSpacing: o.layers !== 1 ? 185 : 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  if (tr.closed?.some(c => !c)) return { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
  if (!rings.length) return { area: [], lines: [] };
  return { area: rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
}

/** Texte für das Fenster in Rust (src-ui/orn.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("orn."), ...keysWithPrefix("deco.theme"), "fbx.take", "fbx.customSet", "fbx.customNone", "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("ornament", 20);
  return out;
}

/** Werte merken, Anhänger aufs Bett, melden – für das Rust-Fenster */
function insertOrnament(o: Omit<Opts, "customArea">, r: OrnamentResult, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  placeOrnament(r, o.text.trim() || t("orn.title"));
  log(t(r.back.length ? "orn.doneTwo" : r.top.length ? "orn.doneLayer" : "orn.done", { w: r.w.toFixed(1), h: r.h.toFixed(1) }));
  done();
}

export function openOrnamentDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/orn.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    // Eigene Form: gewählte Kontur beim Öffnen (beim Bearbeiten ist die Auswahl leer – dann gilt die gespeicherte)
    const fromSel = selectionArea();
    const take = fromSel.length ? packArea(sizedArea(fromSel, 100)) : [];
    // die Schrift liest weiter das Fenster: Namen nachzeichnen und die Schriftauswahl
    const host = {
      trace: (text: string, line2: string, font: string, bold: boolean, layers: number, cb: (json: string) => void) => {
        void traceName({ ...DEF, text, line2, font, bold, layers: layers as 1 | 2 | 3 }).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_ornament_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify({ take }), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: OrnamentResult };
      insertOrnament(o, r, log, done);
    });
  }));
}

/**
 * Anhänger als Gruppe in die Bettmitte: Schnitt (stärkste Linien-Ebene / außen+innen), Gravur (Füll-Ebene / Tasche),
 * Linien (schwächste Linien-Ebene, an der Fräse flach). „Eigenes Teil“: der Name als zweite Gruppe 8 mm darüber.
 * Zwei Schichten: die Grundplatte als eigene Gruppe rechts neben dem Rahmen.
 */
/** Form waagerecht verschieben (mm) */
const moveShape = (s: any, mm: number) => translateShape(s, mm * MM_TO_PIXEL, 0);

function placeOrnament(r: OrnamentResult, name: string) {
  const st = app();
  const bed = bedSizeMm();
  const b = bounds(union([r.cut, r.top]));
  const lift = r.top.length ? (b.y1 - b.y0 + 8) / 2 : 0;
  const dx = bed.w / 2 - (b.x0 + b.x1) / 2, dy = bed.h / 2 - (b.y0 + b.y1) / 2 - lift;
  const px = (m: MultiPolygon, up = 0): MultiPolygon => m.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy + up) * MM_TO_PIXEL] as [number, number])));
  const layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const mark = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const source = name.slice(0, 40);
  const groupId = "ornament-" + newId(), topId = "ornament-" + newId();
  const cut = toShapes(px(r.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source }));
  const eng = toShapes(px(r.engrave), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, millingMode: "pocket", millingDepth: -0.5, source }));
  const top = toShapes(px(r.top, 2 * lift), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId: topId, source }));
  const lines = r.lines.map(l => createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL })),
    l.closed, "on-line", { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  const made = [...cut, ...eng, ...top, ...lines];
  if (r.back.length) {
    // Grundplatte rechts daneben (8 mm Abstand); das Ganze bleibt mittig
    const bb = bounds(r.back), sx = bb.x1 - bb.x0 + 8, backId = "ornament-" + newId();
    for (const s of made) moveShape(s, -sx / 2);
    const bx = (m: MultiPolygon): MultiPolygon => m.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx + sx / 2) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL] as [number, number])));
    made.push(...toShapes(bx(r.back), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId: backId, source })));
    made.push(...toShapes(bx(r.backEngrave), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId: backId, millingMode: "pocket", millingDepth: -0.5, source })));
    for (const l of r.backLines) made.push(createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx + sx / 2) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL })),
      l.closed, "on-line", { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3, isScore: true, groupId: backId, source }));
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
