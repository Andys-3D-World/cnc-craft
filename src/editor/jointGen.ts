/**
 * HOLZVERBINDUNGEN – Fenster (Generatoren): Fingerzinken (Ecke) oder Schwalbenschwanz (Platten Stoß an Stoß).
 * Fräser-Ø kommt vom aktiven Werkzeug (Fräse) bzw. 0 (Laser). Vorschau zeigt beide Teile ineinander, „Aufs Bett“ legt
 * sie mit 10 mm Abstand nebeneinander (je eine Gruppe). Geometrie: joints.ts.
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
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { JOINT_KINDS, RELIEFS, type JointOptions, type JointResult } from "../joints";

const KEY = "cnc_craft_joint";
const DEF: JointOptions = { kind: "finger", width: 100, thickness: 12, count: 5, lengthA: 80, lengthB: 80, tool: 6, clearance: 0.1,
  relief: "dogbone", angle: 10, depth: 15 };
const NUMS = ["width", "thickness", "count", "lengthA", "lengthB", "clearance", "angle", "depth"] as const;

function load(): JointOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: JointOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (JOINT_KINDS.includes(s.kind)) o.kind = s.kind;
    if (RELIEFS.includes(s.relief)) o.relief = s.relief;
    return o;
  } catch { return { ...DEF }; }
}

const bbox = (m: MultiPolygon) => {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const poly of m) for (const [x, y] of poly[0]) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  return { x0, y0, x1, y1 };
};

/** Texte für das Fenster in Rust (src-ui/joint.rs), schon übersetzt – mit den Warnungen aus joints.rs */
function rustTexts(): Record<string, string> {
  const keys = ["joint.title", "joint.desc", "joint.kind", "joint.width", "joint.thickness", "joint.count", "joint.lengthA", "joint.lengthB",
    "joint.tool", "joint.clearance", "joint.relief", "joint.angle", "joint.depth", "joint.infoFinger", "joint.infoDove", "joint.howFinger",
    "joint.howDove", "joint.warnNarrow", "joint.warnNoRelief", "joint.warnTool", "joint.place", "dlg.cancel",
    ...JOINT_KINDS.map(k => "joint.kind." + k), ...RELIEFS.map(k => "joint.relief." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("joint", 20);
  return out;
}

export function openJointDialog(log: (s: string) => void, done: () => void) {
  const init = load();
  const mill = getMachineMode() === "mill";
  const tool = mill ? toolForShape(null) : null;
  init.tool = tool && tool.diameter > 0 ? tool.diameter : 0;
  // das Fenster selbst läuft in Rust (src-ui/joint.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    ui!.open_joint_dialog(JSON.stringify(rustTexts()), JSON.stringify(init), (json: string) => {
      const { o, r } = JSON.parse(json) as { o: JointOptions; r: JointResult };
      saveSettings(KEY, o);
      placeJoint(r, t("joint.kind." + o.kind));
      log(t("joint.done", { what: t("joint.kind." + o.kind) }));
      done();
    });
  }));
}

/** Teil A links, Teil B rechts mit 10 mm Abstand, zusammen in der Bettmitte */
function placeJoint(r: JointResult, name: string) {
  const st = app();
  const bed = bedSizeMm();
  const ba = bbox(r.a), bb = bbox(r.b), gap = 10;
  const shiftB = ba.x1 + gap - bb.x0;
  const total = ba.x1 - ba.x0 + gap + bb.x1 - bb.x0;
  const dx = bed.w / 2 - total / 2 - ba.x0, dy = bed.h / 2 - (Math.min(ba.y0, bb.y0) + Math.max(ba.y1, bb.y1)) / 2;
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const made: any[] = [];
  for (const [m, sx, tag] of [[r.a, 0, "A"], [r.b, shiftB, "B"]] as const) {
    const px: MultiPolygon = m.map(poly => poly.map(rg => rg.map(([x, y]) => [(x + sx + dx) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL] as [number, number])));
    const groupId = "joint-" + newId(), source = `${name} ${tag}`.slice(0, 40);
    made.push(...toShapes(px, cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
