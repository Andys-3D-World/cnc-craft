/**
 * FACHTEILER – Fenster (Generatoren): Kistenmaße, Fächer, Material, Spiel, Laser/Fräse.
 * Vorschau zeigt den Einsatz von oben und alle Teile so, wie sie aufs Bett kommen. Geometrie: divider.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon } from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { fromBox, DIVIDER_OUTERS, type DividerOptions, type DividerResult } from "../divider";
import { layoutParts } from "../shelf";
import { RELIEFS } from "../joints";

const KEY = "cnc_craft_divider";
const BOX_KEY = "cnc_craft_box";
const DEF: DividerOptions = { width: 200, depth: 150, height: 50, outside: false, wall: 3, thickness: 3, cols: 4, rows: 3, colSizes: "", rowSizes: "",
  clearance: 0.2, gap: 0.5, kerf: 0.1, tool: 0, relief: "dogbone", dividerHeight: 0, outer: "none" };
const NUMS = ["width", "depth", "height", "wall", "thickness", "cols", "rows", "clearance", "gap", "kerf", "dividerHeight"] as const;

function load(): DividerOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: DividerOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (typeof s.outside === "boolean") o.outside = s.outside;
    if (typeof s.colSizes === "string") o.colSizes = s.colSizes.slice(0, 200);
    if (typeof s.rowSizes === "string") o.rowSizes = s.rowSizes.slice(0, 200);
    if (RELIEFS.includes(s.relief)) o.relief = s.relief;
    if (DIVIDER_OUTERS.includes(s.outer)) o.outer = s.outer;
    return o;
  } catch { return { ...DEF }; }
}

/** Letzte Box aus dem Box-Generator (wird dort beim Erstellen gespeichert) */
function lastBox() {
  try { const s = JSON.parse(localStorage.getItem(BOX_KEY) || "null"); return s ? fromBox(s) : null; } catch { return null; }
}

/** Abstand der Teile auf dem Bett: der Fräser muss zwischen ihnen durchpassen */
const gapFor = (o: DividerOptions) => Math.max(6, 2 * o.tool + 1);

/** Texte für das Fenster in Rust (src-ui/dv.rs), schon übersetzt – alle div.*-Texte (auch die Meldungen aus slotparts.rs) */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("div."), "joint.relief", "joint.relief.dogbone", "joint.relief.tbone", "joint.relief.none", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("divider", 20);
  return out;
}

/** Teile einfügen, Werte merken, melden – für beide Fenster */
function insertDivider(r: DividerResult, o: DividerOptions, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  placeParts(r, o);
  log(t("div.done", { n: r.parts.length }));
  done();
}

export function openDividerDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/dv.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const mill = getMachineMode() === "mill";
    const tool = mill ? toolForShape(null) : null;
    const bed = bedSizeMm();
    const ctx = { mill, toolD: tool && tool.diameter > 0 ? tool.diameter : 6, bedW: bed.w, bedH: bed.h, box: lastBox() };
    ui!.open_divider_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify(ctx), (json: string) => {
      const { o, r } = JSON.parse(json) as { o: DividerOptions; r: DividerResult };
      if (r.errors.length) return;
      insertDivider(r, o, log, done);
    });
  }));
}

/** Teile in Reihen (Bettbreite), zusammen mittig – passt es nicht, ab der linken unteren Ecke */
function placeParts(r: DividerResult, o: DividerOptions) {
  const st = app();
  const bed = bedSizeMm();
  const L = layoutParts(r.parts, bed.w, gapFor(o));
  const ox = Math.max(0, (bed.w - L.w) / 2), oy = Math.max(0, (bed.h - L.h) / 2);
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const made: any[] = [];
  r.parts.forEach((p, i) => {
    const [ax, ay] = L.at[i];
    const px: MultiPolygon = p.area.map(poly => poly.map(rg => rg.map(([x, y]) => [(x + ax + ox) * MM_TO_PIXEL, (y + ay + oy) * MM_TO_PIXEL] as [number, number])));
    const groupId = "divider-" + newId(), source = t("div.part." + p.kind).slice(0, 40);
    made.push(...toShapes(px, cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
