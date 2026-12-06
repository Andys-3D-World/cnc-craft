/**
 * ETIKETT, SCHLÜSSELANHÄNGER, FOTORAHMEN: ein gemeinsames Fenster, die Felder kommen je Teil aus einer Liste.
 * Geometrie: nur Rust (smallparts.rs). Text wird wie bei den anderen Generatoren nachgezeichnet und graviert.
 */
import polygonClipping from "polygon-clipping";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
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
import { rowLayout, type SmallResult } from "../smallParts";

type Kind = "label" | "keychain" | "frame";

const cache = new Map<string, OrnamentText>();
async function traceFor(s: string, font: string): Promise<OrnamentText> {
  if (!s.trim()) return { area: [], lines: [] };
  const k = font + "|" + s;
  const hit = cache.get(k);
  if (hit) return hit;
  const tr = (await traceTextWithFont({ text: s, font, heightMm: 10, bold: false, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  let res: OrnamentText;
  if (tr.closed?.some(c => !c)) res = { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  else {
    const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
    res = { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
  }
  cache.set(k, res);
  return res;
}

/** Texte für das Fenster in Rust (src-ui/sp.rs), schon übersetzt – alle part.*-Texte (auch die Hinweise aus smallparts.rs) */
function rustTexts(kind: Kind): Record<string, string> {
  const keys = [...keysWithPrefix("part."), "text.font", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon(kind, 20);
  return out;
}

/** Teile einfügen, Werte merken, melden – für das Rust-Fenster */
function insertPart(kind: Kind, saved: Record<string, any>, r: SmallResult, eng: OrnamentText[], log: (s: string) => void, done: () => void) {
  saveSettings("cnc_craft_part_" + kind, saved);
  place(r, eng, t("part." + kind + ".title"));
  log(t("part.done", { n: r.parts.length }));
  done();
}

function openPart(kind: Kind, log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/sp.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    let saved: Record<string, any> = {};
    try { saved = JSON.parse(loadSettings("cnc_craft_part_" + kind) || "{}") || {}; } catch { /* egal */ }
    // die Schrift liest weiter das Fenster: Text nachzeichnen und die Schriftauswahl
    const host = {
      trace: (s: string, font: string, cb: (json: string) => void) => { void traceFor(s, font).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] }))); },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_part_dialog(JSON.stringify(rustTexts(kind)), kind, JSON.stringify(saved), host, (json: string) => {
      const { v, text, font, r, eng } = JSON.parse(json) as { v: Record<string, any>; text: string; font: string; r: SmallResult; eng: OrnamentText[] };
      insertPart(kind, { ...v, ...(kind !== "frame" ? { text, font } : {}) }, r, eng, log, done);
    });
  }));
}

function place(r: SmallResult, eng: OrnamentText[], source: string) {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const lineL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power);
  const cutL = lineL[0], markL = lineL[lineL.length - 1], engL = layers.find(l => l.mode === "fill");
  const made: any[] = [];
  // Teile nebeneinander; passt die Reihe nicht aufs Bett (z. B. Bilderrahmen), in mehrere Reihen umbrechen
  const spots = rowLayout(r.parts.map(p => bounds(p.cut)), bed.w, bed.h);
  r.parts.forEach((p, i) => {
    const b = bounds(p.cut), dx = spots[i].x - b.x0, dy = spots[i].y - b.y0, groupId = "part-" + newId();
    const px = (m: MultiPolygon): MultiPolygon => m.map(q => q.map(rg => rg.map(([qx, qy]) => [(qx + dx) * MM_TO_PIXEL, (qy + dy) * MM_TO_PIXEL] as [number, number])));
    made.push(...toShapes(px(p.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    const e = eng[i];
    if (e?.area.length) made.push(...toShapes(px(e.area), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, source, millingMode: "pocket", millingDepth: -0.5 })));
    for (const l of e?.lines || []) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}

export const openLabelDialog = (log: (s: string) => void, done: () => void) => openPart("label", log, done);
export const openKeychainDialog = (log: (s: string) => void, done: () => void) => openPart("keychain", log, done);
export const openFrameDialog = (log: (s: string) => void, done: () => void) => openPart("frame", log, done);
