/**
 * LÜFTUNGSGITTER / LOCHMUSTER – Fenster (Generatoren): Form, Muster, Lochgröße, Steg, Rand, Platte und
 * Befestigungslöcher. „Aufs Bett“ legt Löcher und Umriss als eine Gruppe in die Bettmitte (stärkste Linien-Ebene).
 * Geometrie: vent.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { VENT_SHAPES, VENT_PATTERNS, type VentOptions, type VentResult, type XY } from "../vent";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_vent";
const DEF: VentOptions = { shape: "rect", width: 120, height: 80, radius: 6, margin: 6, pattern: "hex", size: 6, web: 1.5, slotLength: 20,
  plate: true, mountD: 4, mountInset: 6 };
const NUMS = ["width", "height", "radius", "margin", "size", "web", "slotLength", "mountD", "mountInset"] as const;

function load(): VentOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: VentOptions = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (VENT_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (VENT_PATTERNS.includes(s.pattern)) o.pattern = s.pattern;
    if (typeof s.plate === "boolean") o.plate = s.plate;
    return o;
  } catch { return { ...DEF }; }
}

/** Texte für das Fenster in Rust (src-ui/vent.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = ["vent.title", "vent.desc", "vent.shape", "vent.width", "vent.height", "vent.radius", "vent.margin", "vent.pattern", "vent.size",
    "vent.web", "vent.slotLength", "vent.plate", "vent.mountD", "vent.mountInset", "vent.info", "vent.warnTool", "vent.warnMount", "vent.warnNone",
    "vent.warnWeb", "vent.place", "dlg.cancel", ...VENT_SHAPES.map(k => "vent.shape." + k), ...VENT_PATTERNS.map(k => "vent.pattern." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("vent", 20);
  return out;
}

export function openVentDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/vent.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const tool = getMachineMode() === "mill" ? toolForShape(null) : null;
    ui!.open_vent_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), tool ? tool.diameter : NaN, (json: string) => {
      const got = JSON.parse(json) as { o: VentOptions; r: VentResult };
      saveSettings(KEY, got.o);
      placeVent(got.r);
      log(t("vent.done", { n: got.r.holes.length }));
      done();
    });
  }));
}

/** Löcher (innen) und Umriss (außen) als eine Gruppe in die Bettmitte – erst die Löcher, dann der Umriss */
function placeVent(r: VentResult) {
  const st = app();
  const bed = bedSizeMm();
  const px = (pts: XY[]) => pts.slice(0, -1).map(([x, y]) => ({ x: (x + bed.w / 2) * MM_TO_PIXEL, y: (y + bed.h / 2) * MM_TO_PIXEL }));
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const extra = { ...(cutL ? { laserLayerId: cutL.id } : {}), groupId: "vent-" + newId(), source: t("vent.title").slice(0, 40) };
  const made: any[] = [...r.holes, ...r.mounts].map(h => createPolyline(px(h), true, "inside", extra));
  if (r.outline) made.push(createPolyline(px(r.outline), true, "outside", extra));
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
