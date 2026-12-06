/**
 * FALTSCHACHTEL – Fenster (Generatoren): Bauart, Maße, Karton, Klappen, Verschluss, Fenster/Loch, Faltlinien.
 * Vorschau: rot = schneiden, blau gestrichelt = falten. Geometrie: foldBox.ts.
 *
 * Faltlinien liegen auf einer eigenen Ebene mit wenig Leistung, die vor der Schnitt-Ebene steht. Beim Fräsen werden sie nur
 * flach angeritzt; Plasma schneidet immer durch, dort geht der Generator nicht (plasmaCam lässt auch später Faltlinien weg).
 */
import { icon } from "../ui/icons";
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, createPolyline, newId } from "../shapeTransform";
import { addLayer, ensureLayerBefore, getLayer, getLayers, type LaserLayer } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { FOLD_OUTPUTS, FOLD_STYLES, type FoldBoxOptions, type FoldBoxResult, type XY } from "../foldBox";

const KEY = "cnc_craft_fold_box";
const FOLD_LAYER = "FOLD-SCORE", PERF_LAYER = "FOLD-PERF";
const FOLD_POWER = 15, FOLD_SPEED = 1500;
const DEF: FoldBoxOptions = { style: "tuck", width: 80, depth: 40, height: 120, outside: false, thickness: 0.5, flap: 20, clearance: 0.3,
  lock: true, windowW: 0, windowH: 0, hangD: 0, foldOut: "score" };
const NUMS = ["width", "depth", "height", "thickness", "flap", "clearance", "windowW", "windowH", "hangD"] as const;

function load(): FoldBoxOptions {
  try {
    const o: FoldBoxOptions = { ...DEF, ...matchDefaults(DEF, JSON.parse(loadSettings(KEY) || "{}")) };
    for (const k of NUMS) if (o[k] < 0) o[k] = DEF[k];
    if (!FOLD_STYLES.includes(o.style)) o.style = DEF.style;
    if (!FOLD_OUTPUTS.includes(o.foldOut)) o.foldOut = DEF.foldOut;
    return o;
  } catch { return { ...DEF }; }
}

const f = (v: number, n = 1) => String(Number(v.toFixed(n)));
const isFoldLayer = (l: LaserLayer) => l.id === FOLD_LAYER || l.id === PERF_LAYER || l.name === t("fold.layerScore") || l.name === t("fold.layerPerf");
/** Die normale Schnitt-Ebene: die stärkste Linien-Ebene, die keine Falz-Ebene ist */
const findCutLayer = () => getLayers().filter(l => l.mode === "line" && !isFoldLayer(l)).sort((a, b) => b.power - a.power)[0] as LaserLayer | undefined;

/** Texte für das Fenster in Rust (src-ui/fold.rs), schon übersetzt – mit den Meldungen aus foldbox.rs */
function rustTexts(): Record<string, string> {
  const keys = ["fold.title", "fold.desc", "fold.modePlasma", "fold.modeMill", "fold.style", "fold.sizeMode", "fold.inside", "fold.outside", "fold.width",
    "fold.depth", "fold.height", "fold.thickness", "fold.flap", "fold.clearance", "fold.lockTip", "fold.lock", "fold.windowW", "fold.windowH", "fold.hang",
    "fold.foldOut", "fold.legendCut", "fold.legendFold", "fold.info", "fold.infoPerf", "fold.infoLayer", "fold.warnBed", "fold.warnPower", "fold.warnPerf",
    "fold.place", "dlg.cancel", ...FOLD_STYLES.map(k => "fold.style." + k), ...FOLD_STYLES.map(k => "fold.how." + k), ...FOLD_OUTPUTS.map(k => "fold.foldOut." + k),
    "fold.err.flapShort", "fold.err.geometry", "fold.err.hang", "fold.err.narrow", "fold.err.small", "fold.err.thickForSize", "fold.err.thickness",
    "fold.err.tooThick", "fold.err.window", "fold.warn.dustLong", "fold.warn.flapShort", "fold.warn.thick", "fold.warn.tuckLong", "fold.warn.windowHalf"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("foldBox", 20);
  return out;
}

/** Laser-Ebenen, die das Fenster zeigt (Name, Leistung, Tempo) – wie in showResult unten */
function rustLayers() {
  const cut = findCutLayer();
  const info = (perf: boolean) => {
    const existing = getLayer(perf ? PERF_LAYER : FOLD_LAYER) || getLayers().find(l => l.name === t(perf ? "fold.layerPerf" : "fold.layerScore"));
    return { name: existing ? existing.name : t(perf ? "fold.layerPerf" : "fold.layerScore"),
      power: existing ? existing.power : perf ? (cut?.power ?? 100) : FOLD_POWER, speed: existing ? existing.speed : perf ? (cut?.speed ?? 300) : FOLD_SPEED };
  };
  return { score: info(false), perf: info(true), cutPower: cut ? cut.power : null };
}

export function openFoldBoxDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/fold.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const bed = bedSizeMm();
    ui!.open_fold_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), getMachineMode(), bed.w, bed.h, JSON.stringify(rustLayers()), (json: string) => {
      const { o, r } = JSON.parse(json) as { o: FoldBoxOptions; r: FoldBoxResult };
      saveSettings(KEY, o);
      place(r, o);
      log(t("fold.done", { w: f(r.w, 0), h: f(r.h, 0) }));
      done();
    });
  }));
}

function place(r: FoldBoxResult, o: FoldBoxOptions) {
  const st = app();
  const bed = bedSizeMm();
  const ox = Math.max(0, (bed.w - r.w) / 2), oy = Math.max(0, (bed.h - r.h) / 2);
  const laser = getMachineMode() === "laser";
  const perf = laser && o.foldOut === "perforate";
  const toW = (pts: XY[]) => pts.map(([x, y]) => ({ x: (x + ox) * MM_TO_PIXEL, y: (y + oy) * MM_TO_PIXEL }));

  let cutId: string | undefined, foldId: string | undefined;
  if (laser) {
    const cut = findCutLayer() || addLayer({ name: t("laser.defCut"), mode: "line", power: 100, speed: 300, passes: 1, air: true });
    cutId = cut.id;
    foldId = (perf
      ? ensureLayerBefore(PERF_LAYER, { name: t("fold.layerPerf"), power: cut.power, speed: cut.speed, passes: cut.passes, air: cut.air }, cut.id)
      : ensureLayerBefore(FOLD_LAYER, { name: t("fold.layerScore"), power: FOLD_POWER, speed: FOLD_SPEED, passes: 1, air: false }, cut.id)).id;
  }
  // Tiefen für die Fräse: Kontur ganz durch, Falz nur flach. Bleiben auch sicher, wenn später die Maschinenart wechselt.
  const groupId = "foldbox-" + newId(), source = t("fold.title").slice(0, 40);
  const common = { groupId, source };
  const cutExtra = { ...common, ...(cutId ? { laserLayerId: cutId } : {}), millingDepth: -o.thickness };
  const foldExtra = { ...common, ...(foldId ? { laserLayerId: foldId } : {}), millingDepth: -Math.min(0.3, o.thickness * 0.4), foldLine: true };
  const made: any[] = [];
  // Perforation ist kein Anritzen: andere Rolle, damit „Mit Generator bearbeiten“ beim Umschalten nie die alte Ebene übernimmt
  for (const [a, b] of perf ? r.dashes : r.folds) made.push(createPolyline(toW([a, b]), false, "on-line", perf ? foldExtra : { ...foldExtra, isScore: true }));
  for (const h of r.holes) made.push(createPolyline(toW(h), true, "inside", cutExtra));
  made.push(createPolyline(toW(r.outline), true, "outside", cutExtra));
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
