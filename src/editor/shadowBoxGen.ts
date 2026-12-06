/**
 * SCHATTENBOX / LICHTBOGEN – Fenster (Generatoren): Umriss, Größe, Anzahl Schichten, Landschaft (🎲 neu würfeln),
 * Sterne/Mond, Schleife, Standfuß mit Schlitzen, Text (vorn stehend oder hinten graviert, mit Schriftwahl).
 * Vorschau zeigt alle Schichten übereinander wie fertig gebaut.
 * „Aufs Bett“ legt alle Teile nebeneinander (jedes eine Gruppe). Geometrie: shadowBox.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import type { OrnamentText } from "../ornament";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { bounds, type ScoreLine, type XY } from "../nameConnect";
import { SCENE_KINDS } from "../landscape";
import { isTheme } from "./themePicker";
import { BOX_SHAPES, type Sky, type ShadowBoxOptions, type ShadowBoxResult } from "../shadowBox";

const KEY = "cnc_craft_shadowbox";
type TextPos = "none" | "front" | "back";
interface Opts extends ShadowBoxOptions { text: string; line2: string; font: string; bold: boolean }
const DEF: Opts = { text: "", line2: "", font: "Pacifico", bold: false, textPos: "front", theme: "christmas", shape: "bell", h: 220, layers: 3, frame: 9, scene: "village", seed: 1, sky: "engrave", bow: true, stand: true, t: 3, gap: 6, cable: true };
const SKIES: Sky[] = ["engrave", "cut", "none"];
const SCENES = SCENE_KINDS.filter(k => k !== "none");

const POSITIONS: TextPos[] = ["front", "back"];

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["text", "line2", "font"] as const) if (typeof s[k] === "string") o[k] = s[k].slice(0, 60);
    if (typeof s.bold === "boolean") o.bold = s.bold;
    if (POSITIONS.includes(s.textPos)) o.textPos = s.textPos;
    for (const k of ["h", "layers", "frame", "seed", "t", "gap"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["bow", "stand", "cable"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    if (BOX_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (SCENES.includes(s.scene)) o.scene = s.scene;
    if (isTheme(s.theme)) o.theme = s.theme;
    if (SKIES.includes(s.sky)) o.sky = s.sky;
    return o;
  } catch { return { ...DEF }; }
}

/** Text nachzeichnen: geschlossene Konturen als Fläche (Gerade/Ungerade), Einzellinien-Schrift als Linien */
async function traceText(o: Opts): Promise<OrnamentText> {
  const text = [o.text, o.line2].map(s => s.trim()).filter(Boolean).join("\n");
  if (!text) return { area: [], lines: [] };
  // mehr Zeilenabstand, damit der Steg unter der ersten Zeile nicht an der zweiten klebt
  const tr = (await traceTextWithFont({ text, font: o.font, heightMm: 10, bold: o.bold, italic: false, align: "center", lineSpacing: 185, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  if (tr.closed?.some(c => !c)) return { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
  return { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
}

/** Texte für das Fenster in Rust (src-ui/sb.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("sb."), ...keysWithPrefix("deco.theme"), ...keysWithPrefix("orn.scene."), "orn.dice", "orn.line2", "orn.dropped", "box.t",
    "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("shadowBox", 20);
  return out;
}

/** Teile aufs Bett und melden (die Werte sind schon gespeichert) */
function insertShadowBox(r: ShadowBoxResult, log: (s: string) => void, done: () => void) {
  const { n, over } = place(r);
  log(t("sb.done", { n }));
  if (over) log(t("sb.bigger"));
  done();
}

export function openShadowBoxDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/sb.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    // die Schrift liest weiter das Fenster: Text nachzeichnen und die Schriftauswahl
    const host = {
      trace: (text: string, line2: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void traceText({ ...DEF, text, line2, font, bold }).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_shadow_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: ShadowBoxResult };
      saveSettings(KEY, o);
      insertShadowBox(r, log, done);
    });
  }));
}

/** Teile in einer Reihe (bei Bedarf umbrechen), links unten mit 10 mm Rand; Schnitt stärkste Linien-Ebene, Sterne Füll-Ebene */
function place(r: ShadowBoxResult): { n: number; over: boolean } {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const markL = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const source = t("sb.title");
  const parts: { cut: MultiPolygon; eng: MultiPolygon; lines: ScoreLine[] }[] = [...r.layers.map(l => ({ cut: l, eng: [] as MultiPolygon, lines: [] as ScoreLine[] })),
    { cut: r.back, eng: r.backEngrave, lines: r.backLines }];
  if (r.foot.length) parts.push({ cut: r.foot, eng: [], lines: [] });
  const made: any[] = [];
  let x = 10, y = 10, rowH = 0;
  for (const p of parts) {
    const b = bounds(p.cut), w = b.x1 - b.x0, h = b.y1 - b.y0;
    if (x > 10 && x + w > bed.w - 5) { x = 10; y += rowH + 8; rowH = 0; }
    const dx = x - b.x0, dy = y - b.y0, groupId = "sbox-" + newId();
    const px = (m: MultiPolygon): MultiPolygon => m.map(q => q.map(rg => rg.map(([qx, qy]) => [(qx + dx) * MM_TO_PIXEL, (qy + dy) * MM_TO_PIXEL] as [number, number])));
    made.push(...toShapes(px(p.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    made.push(...toShapes(px(p.eng), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, source, millingMode: "pocket", millingDepth: -0.5 })));
    for (const l of p.lines) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
    x += w + 8; rowH = Math.max(rowH, h);
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return { n: parts.length, over: y + rowH > bed.h };
}
