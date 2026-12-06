/**
 * WORTPLÄTTCHEN-ANHÄNGER – Fenster (Generatoren): Namen eingeben, Familienname und Jahr für den Fuß, Form und Größe,
 * Plättchen einzeln (zum Aufkleben, mit Hilfslinien) oder direkt graviert. „Aufs Bett“ legt Grundplatte, Rahmen und
 * Plättchen nebeneinander. Die Geometrie entsteht in wordTiles.ts.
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
import { type OrnamentText } from "../ornament";
import { tileOutline, type WordTileOptions, type WordTileResult, type TileLayout } from "../wordTiles";

const KEY = "cnc_craft_wordtiles";
type Pts = "de" | "en" | "none";
interface Opts extends WordTileOptions { words: string; line1: string; line2: string; tileFont: string; footFont: string; points: Pts; separate: boolean; seed?: number }
const DEF: Opts = { shape: "round", d: 90, frame: 4, footer: 30, holeD: 4, words: "<3 Don\n<3 Riley\nElesha", line1: "The Carrs", line2: "2026",
  tileFont: "Open Sans", footFont: "Great Vibes", points: "en", separate: true };

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["d", "frame", "footer", "holeD"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) > 0) o[k] = Number(s[k]);
    for (const k of ["words", "line1", "line2", "tileFont", "footFont"] as const) if (typeof s[k] === "string") o[k] = s[k].slice(0, 300);
    if (s.shape === "round" || s.shape === "rect") o.shape = s.shape;
    if (s.points === "de" || s.points === "en" || s.points === "none") o.points = s.points;
    if (typeof s.separate === "boolean") o.separate = s.separate;
    if (Number.isFinite(Number(s.seed)) && Number(s.seed) >= 0) o.seed = Number(s.seed);
    return o;
  } catch { return { ...DEF }; }
}

const cache = new Map<string, OrnamentText>();
/** Text nachzeichnen (zwischengespeichert): Fläche (Gerade/Ungerade) bzw. Linien bei Einzellinien-Schrift */
async function trace(s: string, font: string, bold: boolean): Promise<OrnamentText> {
  const k = JSON.stringify([s, font, bold]);
  const hit = cache.get(k);
  if (hit) return hit;
  const tr = (await traceTextWithFont({ text: s, font, heightMm: 10, bold, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  let res: OrnamentText;
  if (tr.closed?.some(c => !c)) res = { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  else {
    const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
    res = { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
  }
  cache.set(k, res);
  if (cache.size > 300) cache.delete(cache.keys().next().value!);
  return res;
}

/** Alles, was graviert/geschnitten wird – je Teil */
interface Built {
  r: WordTileResult; lay: TileLayout;
  tileMarks: OrnamentText[];   // je Plättchen: Buchstabe + Zahl (Fläche/Linien), in Plattenlage
  foot: OrnamentText;          // Familienname + Jahr
}

/** Texte für das Fenster in Rust (src-ui/wt.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("wt."), "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("wordTiles", 20);
  return out;
}

/** Werte merken, Teile aufs Bett, melden – für das Rust-Fenster */
function insertWordTiles(o: Opts, bt: Pick<Built, "r" | "tileMarks" | "foot">, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  const n = place(bt as Built, o);
  log(t(o.separate ? "wt.done" : "wt.doneEng", { n }));
  done();
}

export function openWordTilesDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/wt.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    // die Schrift liest weiter das Fenster: Texte nachzeichnen (mit Zwischenspeicher) und die Schriftauswahl
    const host = {
      trace: (s: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void trace(s, font, bold).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_word_tiles_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), host, (json: string) => {
      const { o, r, tileMarks, foot } = JSON.parse(json) as { o: Opts } & Pick<Built, "r" | "tileMarks" | "foot">;
      insertWordTiles(o, { r, tileMarks, foot }, log, done);
    });
  }));
}

/**
 * Aufs Bett (links unten, 10 mm Rand): Grundplatte, daneben Rahmen, daneben die Plättchen im Raster.
 * Schnitt: stärkste Linien-Ebene; Gravur (Buchstaben, Fuß-Text): Füll-Ebene; Hilfslinien: schwächste Linien-Ebene.
 */
function place(bt: Built, o: Opts): number {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const markL = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const made: any[] = [], source = t("wt.title");
  const px = (m: MultiPolygon, dx: number, dy: number): MultiPolygon => m.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL] as [number, number])));
  const pl = (pts: XY[], dx: number, dy: number) => pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL }));
  const cut = (m: MultiPolygon, dx: number, dy: number, groupId: string) =>
    made.push(...toShapes(px(m, dx, dy), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  const eng = (tx: OrnamentText, dx: number, dy: number, groupId: string) => {
    made.push(...toShapes(px(tx.area, dx, dy), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, source, millingMode: "pocket", millingDepth: -0.5 })));
    for (const l of tx.lines) made.push(createPolyline(pl(l.pts, dx, dy), l.closed, "on-line", { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  };
  const mark = (pts: XY[], dx: number, dy: number, groupId: string) =>
    made.push(createPolyline(pl(pts, dx, dy), true, "on-line", { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.2, isScore: true, groupId, source }));
  const bb = bounds(bt.r.back), W = bb.x1 - bb.x0, H = bb.y1 - bb.y0;
  // Grundplatte
  const bx = 10 - bb.x0, by = 10 - bb.y0, gBack = "wtiles-" + newId();
  cut(bt.r.back, bx, by, gBack);
  bt.r.tiles.forEach((tl, i) => {
    mark(tileOutline(tl), bx, by, gBack); // Hilfslinie bzw. Plättchen-Rand
    if (!o.separate) eng(bt.tileMarks[i], bx, by, gBack);
  });
  // Rahmen daneben (bzw. darüber, wenn das Bett zu schmal ist)
  const side = 10 + 2 * W + 10 <= bed.w;
  const fx = (side ? 20 + W : 10) - bb.x0, fy = (side ? 10 : 20 + H) - bb.y0, gFront = "wtiles-" + newId();
  cut(bt.r.front, fx, fy, gFront);
  eng(bt.foot, fx, fy, gFront);
  // Plättchen einzeln: im Raster neben/über den Platten, jedes eine Gruppe
  if (o.separate && bt.r.tiles.length) {
    const s = bt.r.tiles[0].s, gap = Math.max(2, s * 0.25);
    let x = side ? 30 + 2 * W : 20 + W, y = 10;
    const x0 = x;
    bt.r.tiles.forEach((tl, i) => {
      if (x + s > bed.w - 5 && x > x0) { x = x0; y += s + gap; }
      const dx = x + s / 2 - tl.cx, dy = y + s / 2 - tl.cy, g = "wtile-" + newId();
      made.push(createPolyline(pl(tileOutline(tl), dx, dy), true, "outside", { ...(cutL ? { laserLayerId: cutL.id } : {}), groupId: g, source }));
      eng(bt.tileMarks[i], dx, dy, g);
      x += s + gap;
    });
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return bt.r.tiles.length;
}
