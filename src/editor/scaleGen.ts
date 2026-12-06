/**
 * LINEAL / WINKELMESSER / ZIFFERBLATT – Fenster (Generatoren). Vorschau mit Strichen und Zahlen; „Aufs Bett“ setzt die
 * Zahlen in Einzellinien-Schrift (schnell zu gravieren) und legt alles als Gruppe in die Bettmitte:
 * Umriss + Löcher auf der stärksten Linien-Ebene (schneiden), Striche + Zahlen auf der schwächsten (gravieren).
 * Geometrie: scales.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { traceSingleLine } from "./singleLine";
import { getLayers } from "../laserLayers";
import { t } from "../i18n/i18n";
import { SCALE_KINDS, NUMERALS, type ScaleOptions, type ScaleResult, type XY } from "../scales";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_scale";
const DEF: ScaleOptions = { kind: "ruler", unit: "mm", length: 150, width: 25, holeD: 6, radius: 60, diameter: 200, numerals: "arabic",
  centerHole: 8, textH: 3 };
const NUMS = ["length", "width", "holeD", "radius", "diameter", "centerHole", "textH"] as const;

function load(): ScaleOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: ScaleOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (SCALE_KINDS.includes(s.kind)) o.kind = s.kind;
    if (NUMERALS.includes(s.numerals)) o.numerals = s.numerals;
    if (s.unit === "mm" || s.unit === "inch") o.unit = s.unit;
    return o;
  } catch { return { ...DEF }; }
}

const f = (v: number, n = 1) => String(Number(v.toFixed(n)));

function bounds(r: ScaleResult) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const [x, y] of r.outline) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  return { x0, y0, x1, y1 };
}

/** Texte für das Fenster in Rust (src-ui/scale.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = ["scale.title", "scale.desc", "scale.kind", "scale.unit", "scale.inch", "scale.length", "scale.width", "scale.holeD", "scale.radius",
    "scale.diameter", "scale.numerals", "scale.centerHole", "scale.textH", "scale.info", "scale.warnNarrow", "scale.warnHole", "scale.warnBig",
    "scale.place", "dlg.cancel", ...SCALE_KINDS.map(k => "scale.kind." + k), ...NUMERALS.map(k => "scale.numerals." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("scale", 20);
  return out;
}

export function openScaleDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/scale.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    ui!.open_scale_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), async (json: string) => {
      const { o, r } = JSON.parse(json) as { o: ScaleOptions; r: ScaleResult };
      saveSettings(KEY, o);
      await placeScale(r, t("scale.kind." + o.kind));
      log(t("scale.done", { what: t("scale.kind." + o.kind), w: f(r.w), h: f(r.h) }));
      done();
    });
  }));
}

async function placeScale(r: ScaleResult, name: string) {
  const st = app();
  const bed = bedSizeMm();
  const b = bounds(r);
  const dx = bed.w / 2 - (b.x0 + b.x1) / 2, dy = bed.h / 2 - (b.y0 + b.y1) / 2;
  const px = (pts: XY[]) => pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL }));
  const lines = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power);
  const cutL = lines[0], markL = lines[lines.length - 1];
  const groupId = "scale-" + newId(), source = name.slice(0, 40);
  const cut = { ...(cutL ? { laserLayerId: cutL.id } : {}), groupId, source };
  const mark = { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source };
  const made: any[] = [];
  for (const tk of r.ticks) made.push(createPolyline(px(tk), false, "on-line", mark));
  // Zahlen: jede Zeichenfolge einmal nachzeichnen, dann je Stelle verschieben und drehen
  const cache = new Map<string, Awaited<ReturnType<typeof traceSingleLine>>>();
  for (const l of r.labels) {
    let tr = cache.get(l.text + "|" + l.h);
    if (!tr) {
      tr = await traceSingleLine({ text: l.text, font: "", heightMm: l.h, bold: false, italic: false, align: "left", lineSpacing: 170, letterSpacing: 0 });
      cache.set(l.text + "|" + l.h, tr);
    }
    const c = Math.cos(l.angle), s = Math.sin(l.angle), cw = tr.width / 2, ch = tr.height / 2;
    tr.loops.forEach((loop, i) => {
      const pts = loop.map(q => { const x = q.x - cw, y = q.y - ch; return [l.x + x * c - y * s, l.y + x * s + y * c] as XY; });
      if (pts.length >= 2) made.push(createPolyline(px(pts), tr!.closed?.[i] ?? false, "on-line", mark));
    });
  }
  for (const h of r.holes) made.push(createPolyline(px(h.slice(0, -1)), true, "inside", cut));
  made.push(createPolyline(px(r.outline.slice(0, -1)), true, "outside", cut));
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
