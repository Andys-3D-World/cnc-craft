/**
 * PRALINEN-HALTER – Fenster (Generatoren): Thema und Form wie beim Deko-Anhänger, Größe, Materialstärke, Füllung (rund oder Riegel),
 * Tiefe, Spiel, Anzahl Öffnungen, Haltesteg, Aufhänger, Text. Vorschau: alle Schichten nebeneinander.
 * „Aufs Bett“ legt die Teile in einer Reihe ab (jedes eine Gruppe). Geometrie und Prüfungen: candyHolder.ts.
 */
import { icon } from "../ui/icons";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, createPolyline, newId } from "../shapeTransform";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { bounds, type XY } from "../nameConnect";
import type { OrnamentText } from "../ornament";
import { candySettings, type CandyResult, type CandySettings } from "../candyHolder";

const KEY = "cnc_craft_candy_holder";

function load(): CandySettings {
  try {
    const raw = loadSettings(KEY);
    const o = candySettings(raw ? JSON.parse(raw) : {});
    if (!raw) o.text = t("ch.textDefault");
    return o;
  } catch { return candySettings({}); }
}

/** Schrift nachzeichnen: geschlossene Konturen als Fläche, Einzellinien-Schrift als Linien */
async function traceText(o: CandySettings): Promise<OrnamentText> {
  const text = [o.text, o.line2].map(s => s.trim()).filter(Boolean).join("\n");
  if (!text) return { area: [], lines: [] };
  const tr = (await traceTextWithFont({ text, font: o.font, heightMm: 10, bold: o.bold, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  if (tr.closed?.some(c => !c)) return { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
  return { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
}

/** Texte für das Fenster in Rust (src-ui/ch.rs), schon übersetzt (auch die Meldungen aus candyholder.rs) */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("ch."), ...keysWithPrefix("deco.theme"), ...keysWithPrefix("orn.shape."), ...keysWithPrefix("orn.topper."),
    ...keysWithPrefix("orn.deco."), ...keysWithPrefix("orn.hang."), ...keysWithPrefix("orn.inner."), "orn.shape", "orn.points", "orn.topper", "orn.deco",
    "orn.size", "orn.hanger", "orn.holeD", "orn.line2", "orn.line2Ph", "orn.textSize", "box.t", "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("candyHolder", 20);
  return out;
}

/** Werte merken, Teile aufs Bett, melden – für beide Fenster */
function insertCandy(o: CandySettings, r: CandyResult, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  const over = place(r);
  log(r.flex ? t("ch.flex.done", { n: r.parts.length, l: r.flex.length.toFixed(0) }) : t("ch.done", { n: r.parts.length, mm: r.total.toFixed(1).replace(/\.0$/, "") }));
  if (over) log(t("sb.bigger"));
  done();
}

export function openCandyHolderDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/ch.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const init = load();
    // die Schrift liest weiter das Fenster: Text nachzeichnen und die Schriftauswahl
    const host = {
      trace: (text: string, line2: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void traceText({ ...init, text, line2, font, bold }).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_candy_holder_dialog(JSON.stringify(rustTexts()), JSON.stringify(init), JSON.stringify({ router: getMachineMode() === "mill" }), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: CandySettings; r: CandyResult };
      insertCandy(o, r, log, done);
    });
  }));
}

/** Teile in einer Reihe (bei Bedarf umbrechen), je eine Gruppe mit Namen; Schnitt stärkste Linien-Ebene, Gravur Füll-Ebene, Linien schwächste Ebene */
function place(r: CandyResult): boolean {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const lineL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power);
  const cutL = lineL[0], markL = lineL[lineL.length - 1], engL = layers.find(l => l.mode === "fill");
  const made: any[] = [];
  let x = 10, y = 10, rowH = 0;
  for (const p of r.parts) {
    const b = bounds(p.cut), w = b.x1 - b.x0, h = b.y1 - b.y0;
    if (x > 10 && x + w > bed.w - 5) { x = 10; y += rowH + 8; rowH = 0; }
    const dx = x - b.x0, dy = y - b.y0, groupId = "candy-" + newId();
    const source = (p.kind === "middle" ? t("ch.part.middle", { i: p.index + 1, n: r.middle }) : p.kind === "sideBar" ? t("ch.part.sideBar", { i: p.index + 1 }) : t("ch.part." + p.kind)).slice(0, 40);
    const px = (m: MultiPolygon): MultiPolygon => m.map(q => q.map(rg => rg.map(([qx, qy]) => [(qx + dx) * MM_TO_PIXEL, (qy + dy) * MM_TO_PIXEL] as [number, number])));
    made.push(...toShapes(px(p.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    made.push(...toShapes(px(p.engrave), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, source, millingMode: "pocket", millingDepth: -0.5 })));
    for (const l of p.lines) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
    // Schnitte der Biegezonen: offene Linien auf der Schnitt-Ebene
    for (const l of p.slits || []) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), false, "on-line",
      { ...(cutL ? { laserLayerId: cutL.id } : {}), groupId, source }));
    x += w + 8; rowH = Math.max(rowH, h);
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return y + rowH > bed.h;
}
