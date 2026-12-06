/**
 * FAMILIEN-DEKO – Fenster (Generatoren): Familienname, Namen (einer je Zeile), Art, Motiv, Größe, Schrift.
 * Vorschau wie fertig aufgehängt. „Aufs Bett“ legt die Teile so ab (jedes eine Gruppe). Geometrie: familyDeco.ts.
 */
import { icon } from "../ui/icons";
import type { MultiPolygon } from "polygon-clipping";
import { loadSettings, saveSettings, matchDefaults, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, createPolyline, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { createFontPicker } from "./fontPicker";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { bounds, union } from "../nameConnect";
import { traceName } from "./ornamentGen";
import { FAMILY_BARS, FAMILY_INNERS, FAMILY_LAYOUTS, FAMILY_MOTIFS, type FamilyResult } from "../familyDeco";

const KEY = "cnc_craft_family";
const DEF = { layout: "branch", motif: "ball", bar: "branch", size: 50, holeD: 4, inner: "engrave", family: "", names: "", font: "Pacifico", bold: false };
type Opts = typeof DEF;

function load(): Opts {
  let raw: any = {};
  try { raw = JSON.parse(loadSettings(KEY) || "{}"); } catch { /* egal */ }
  const o: Opts = { ...DEF, family: t("fam.defaultFamily"), names: "Anna\nBen\nClara\nDavid", ...matchDefaults(DEF, raw) };
  if (!(FAMILY_LAYOUTS as string[]).includes(o.layout)) o.layout = DEF.layout;
  if (!(FAMILY_MOTIFS as string[]).includes(o.motif)) o.motif = DEF.motif;
  if (!(FAMILY_BARS as string[]).includes(o.bar)) o.bar = DEF.bar;
  if (!(FAMILY_INNERS as string[]).includes(o.inner)) o.inner = DEF.inner;
  if (!(o.size > 0)) o.size = DEF.size;
  if (!(o.holeD > 0)) o.holeD = DEF.holeD;
  o.family = o.family.slice(0, 40);
  o.names = o.names.slice(0, 600);
  return o;
}

/** Teile aufs Bett, so wie in der Vorschau: Schnitt stärkste Linien-Ebene, Gravur Füll-Ebene, Linien schwächste Linien-Ebene */
function placeParts(r: FamilyResult, source: string) {
  const st = app(), bed = bedSizeMm(), b = bounds(union(r.parts.map(p => p.cut)));
  const dx = bed.w / 2 - (b.x0 + b.x1) / 2, dy = bed.h / 2 - (b.y0 + b.y1) / 2;
  const px = (m: MultiPolygon): MultiPolygon => m.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL] as [number, number])));
  const layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const mark = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const made: any[] = [];
  for (const p of r.parts) {
    const groupId = "family-" + newId();
    made.push(...toShapes(px(p.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    made.push(...toShapes(px(p.engrave), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, millingMode: "pocket", millingDepth: -0.5, source })));
    for (const l of p.lines) made.push(createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL })),
      l.closed, "on-line", { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}

/** Texte für das Fenster in Rust (src-ui/fam.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("fam."), ...keysWithPrefix("orn.shape."), ...keysWithPrefix("orn.inner."), ...keysWithPrefix("fbx.shape."),
    "orn.holeD", "orn.inner", "orn.place", "fbx.note.fit", "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("family", 20);
  return out;
}

/** Werte merken, Teile aufs Bett, melden – für beide Fenster */
function insertFamily(b: Opts, r: FamilyResult, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, b);
  placeParts(r, (b.family.trim() || t("fam.title")).slice(0, 40));
  log(t("fam.done", { n: r.parts.length }));
  done();
}

export function openFamilyDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/fam.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const bed = bedSizeMm();
    // die Schrift liest weiter das Fenster: Namen nachzeichnen und die Schriftauswahl
    const host = {
      trace: (text: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void traceName({ text, line2: "", font, bold, layers: 1 } as any).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
      },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    ui!.open_family_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify({ bedW: bed.w, bedH: bed.h }), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: FamilyResult };
      insertFamily(o, r, log, done);
    });
  }));
}
