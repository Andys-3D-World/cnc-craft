/**
 * 3D-STECKANHÄNGER – Fenster (Generatoren): Form, Größe, Materialstärke (Schlitz), Verzierung, Zierlinie.
 * Vorschau beider Teile; „Aufs Bett“ legt sie nebeneinander (jedes eine Gruppe). Geometrie: slotOrnament.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon } from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t } from "../i18n/i18n";
import { bounds, type ScoreLine } from "../nameConnect";
import { ORNAMENT_DECOS, type OrnamentHanger } from "../ornament";
import { type Theme } from "../themes";
import { isTheme } from "./themePicker";
import { SLOT_SHAPES, type SlotOrnamentOptions, type SlotResult } from "../slotOrnament";
import { loadRustUi } from "../rustUi";
import { THEMES } from "../themes";

const KEY = "cnc_craft_slotornament";
type Opts = SlotOrnamentOptions & { theme: Theme };
const DEF: Opts = { theme: "christmas", shape: "snowflake", size: 90, points: 6, t: 3, clear: 0.1, hanger: "hole", holeD: 3, deco: "stars", border: true };
const HANGERS: OrnamentHanger[] = ["hole", "ring"];

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    if (isTheme(s.theme)) o.theme = s.theme;
    for (const k of ["size", "points", "t", "clear", "holeD"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (typeof s.border === "boolean") o.border = s.border;
    if (SLOT_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (HANGERS.includes(s.hanger)) o.hanger = s.hanger;
    if (ORNAMENT_DECOS.includes(s.deco)) o.deco = s.deco;
    return o;
  } catch { return { ...DEF }; }
}

/** Texte für das Fenster in Rust (src-ui/slot.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = ["so.title", "so.desc", "deco.theme", "orn.shape", "orn.points", "so.size", "box.t", "so.clear", "orn.hanger", "orn.holeD", "orn.deco",
    "orn.border", "so.info", "so.hint", "so.create", "dlg.cancel", ...THEMES.map(k => "deco.theme." + k), ...SLOT_SHAPES.map(k => "orn.shape." + k),
    ...HANGERS.map(k => "orn.hang." + k), ...ORNAMENT_DECOS.map(k => "orn.deco." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("slotOrnament", 20);
  return out;
}

export function openSlotOrnamentDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/slot.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    ui!.open_slot_ornament_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: SlotResult };
      saveSettings(KEY, o);
      place(r);
      log(t("so.done"));
      done();
    });
  }));
}

/** Beide Teile nebeneinander in die Bettmitte; Schnitt stärkste, Zierlinie schwächste Linien-Ebene */
function place(r: SlotResult) {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const markL = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const source = t("so.title"), made: any[] = [];
  const ba = bounds(r.a.cut), bb = bounds(r.b.cut), gap = 6;
  const total = ba.x1 - ba.x0 + gap + (bb.x1 - bb.x0), x0 = bed.w / 2 - total / 2;
  const put = (pc: { cut: MultiPolygon; lines: ScoreLine[] }, dx: number, dy: number) => {
    const groupId = "slotorn-" + newId();
    made.push(...toShapes(pc.cut.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL] as [number, number]))),
      cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    for (const l of pc.lines) made.push(createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  };
  put(r.a, x0 - ba.x0, bed.h / 2 - (ba.y0 + ba.y1) / 2);
  put(r.b, x0 + (ba.x1 - ba.x0) + gap - bb.x0, bed.h / 2 - (ba.y0 + ba.y1) / 2);
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
