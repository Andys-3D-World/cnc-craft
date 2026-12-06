/**
 * FLEX-SCHARNIER – Fenster (Generatoren): Muster, Platte, Scharnier-Zone, Abstand/Schnitt/Steg, Vorschlag aus der
 * Materialdicke. „Aufs Bett“ legt Platte und Schnitte als eine Gruppe in die Bettmitte. Geometrie: nur Rust (generators.rs).
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { HINGE_PATTERNS, type HingeOptions, type HingeResult, type XY } from "../livingHinge";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_hinge";
const DEF: HingeOptions = { pattern: "lines", width: 200, height: 100, panel: true, length: 60, spacing: 1.8, cut: 18, bridge: 3,
  amplitude: 0.9, slotWidth: 0.8, thickness: 3 };
const NUMS = ["width", "height", "length", "spacing", "cut", "bridge", "amplitude", "slotWidth", "thickness"] as const;

function load(): HingeOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: HingeOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) > 0) o[k] = Number(s[k]);
    if (typeof s.panel === "boolean") o.panel = s.panel;
    if (HINGE_PATTERNS.includes(s.pattern)) o.pattern = s.pattern;
    return o;
  } catch { return { ...DEF }; }
}

const f = (v: number, n = 1) => String(Number(v.toFixed(n)));

/** Texte für das Fenster in Rust (src-ui/hinge.rs), schon übersetzt – mit den Warnungen aus generators.rs */
function rustTexts(): Record<string, string> {
  const keys = ["hinge.title", "hinge.desc", "hinge.pattern", "hinge.panel", "hinge.width", "hinge.height", "hinge.length", "hinge.thickness",
    "hinge.suggest", "hinge.spacing", "hinge.cut", "hinge.bridge", "hinge.amplitude", "hinge.slotWidth", "hinge.info", "hinge.bend", "hinge.millNote",
    "hinge.warnTool", "hinge.warnLength", "hinge.warnStrip", "hinge.warnBridge", "hinge.warnStiff", "hinge.warnShort", "hinge.place", "dlg.cancel",
    ...HINGE_PATTERNS.map(k => "hinge.pattern." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("hinge", 20);
  return out;
}

export function openHingeDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/hinge.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const mill = getMachineMode() === "mill", tool = mill ? toolForShape(null) : null;
    ui!.open_hinge_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), mill, tool ? tool.diameter : NaN, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: HingeOptions; r: HingeResult };
      saveSettings(KEY, o);
      placeHinge(r, o);
      log(t("hinge.done", { n: r.lines.length, w: f(o.width), h: f(o.height) }));
      done();
    });
  }));
}

/** Platte + Schnitte als eine Gruppe in die Bettmitte, alles auf der stärksten Linien-Ebene (durchschneiden) */
function placeHinge(r: HingeResult, o: HingeOptions) {
  const st = app();
  const bed = bedSizeMm();
  const dx = bed.w / 2 - o.width / 2, dy = bed.h / 2 - o.height / 2;
  const px = (pts: XY[]) => pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL }));
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const groupId = "hinge-" + newId(), source = t("hinge.title");
  const extra = { ...(cutL ? { laserLayerId: cutL.id } : {}), groupId, source };
  const made: any[] = [];
  // erst die Schnitte, dann der Umriss – das Teil fällt zuletzt heraus
  for (const l of r.lines) made.push(createPolyline(px(l.closed ? l.pts.slice(0, -1) : l.pts), l.closed, l.closed ? "inside" : "on-line", extra));
  if (r.outline) made.push(createPolyline(px(r.outline.slice(0, -1)), true, "outside", extra));
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
