/**
 * FRÄS-AUFTRAG FÜR RUST (src-tauri/src/millgcode.rs) – der Fräs-G-Code entsteht nur dort
 *
 * Für den G-Code braucht Rust Angaben aus vielen Stellen: Werkzeug-Bibliothek, Material-Profile, Einstellungen,
 * Sprachdatei, Eingabefelder. millJob() sammelt all das für eine Liste von Formen in EIN Objekt, das sich als JSON
 * verschicken lässt. Was Rust nicht kann, wird hier erkannt: dann gibt es keinen Auftrag, sondern den Grund – und
 * cam.ts zeigt statt G-Code eine Meldung (refusalText in gcodeRust.ts).
 */
import { toolForShape, cutDiameter, routerDial, toolSettings, CONE_TYPES, DEFAULT_PLUNGE, type MillingTool } from "./toolLibrary";
import { nowOr } from "./wasm/rustNow";
import { resolveCut, cleanCutData } from "./millProfiles";
import en from "./i18n/lang/en.json";
import { tabSettings } from "./tabs";
import { expandOps } from "./ops";
import { spindleCode } from "./spindleDir";
import { leadOptions } from "./millLead";
import { ascii, t, tMm } from "./i18n/i18n";
import { feedAdapt } from "./feedAdapt";
import { probeSettings } from "./probe";
import { cutDirOf, cutStartOf, hasCutSetting, overridesMillDir } from "./cutSetting";
import { fluteFits, fluteSettings } from "./fluting";
import { troFits, troSettings } from "./trochoid";
import { skinRole, skinSettings } from "./onionSkin";
import { postCtx } from "./post/postContext";
import { getTool, getTools, toolNumber } from "./toolLibrary";
import { toolChangeGcode } from "./toolChange";
import { cloneShape, convertToPolyline, shapeBounds, shapeToPaths } from "./shapeTransform";

/** gleiche Zahl wie JOB_VERSION in millgcode.rs – ändern, wenn sich der Auftrag ändert */
export const MILL_JOB_VERSION = 19;

const TEXTS = ["gc.unitMm", "gc.absolute", "gc.safeZ", "gc.tool", "gc.spindleOn", "gc.spinUp", "gc.feed", "gc.shape", "gc.tab", "gc.ramp",
  "gc.cutData", "gc.circleTooSmall", "gc.toolTooBig", "gc.spindleOff", "gc.park", "gc.end", "gc.toolList", "gc.toolListItem", "gc.toolChange", "gc.helix", "gc.finish", "gc.face", "gc.drill", "gc.peck", "gc.chamfer", "gc.thread", "gc.vcarve", "gc.vplug", "gc.skin", "gc.skinCutAll", "gc.skinCut", "gc.flute", "gc.trochoid", "gc.rest", "gc.restNone", "gc.toolLoad"];
/** diese Texte nimmt cam.ts in der Sprache der Oberfläche (t), nicht in der des G-Codes */
const TEXTS_UI = ["gc.threadIn", "gc.threadOut", "gc.threadLeft", "gc.threadRight"];

export type MillJob = Record<string, unknown>;

/** Schlüssel aller Hinweise, die cam.ts beim Fräsen melden kann (Rust bekommt die Texte dazu in der Sprache der Oberfläche) */
const WARN_KEYS = Object.keys(en).filter(k => k.startsWith("gcw.") || k.startsWith("cut.") || k === "img.onlyLaser");
/** Werkzeugarten, die nicht für Konturen mit Fräser-Versatz und Taschen taugen (Hinweis gcw.toolType in cam.ts) */
const NO_CONTOUR = ["vbit", "drill", "spotdrill", "reamer", "countersink", "threadmill", "taper"];
/** Werkzeuge eines Auftrags in der Reihenfolge von job.tools – Rust nennt Werkzeuge nur mit ihrer Nummer darin */
export const jobTools = new WeakMap<object, MillingTool[]>();

/**
 * Was cam.ts außer den Formen noch weiß, wenn es den Fräs-G-Code erzeugt:
 *   images      so viele Bilder lagen neben den Formen (cam.ts lässt sie weg und sagt es: img.onlyLaser)
 *   stockUnder  zweiseitig fräsen: Material unter der Oberseite an der Stelle einer Form mit Zwiebelhaut, je Form-Kennung
 */
export interface MillExtra { images?: number; stockUnder?: Map<string, number> | null }

/** Der Auftrag für diese Formen – oder { no: Grund }, wenn Rust das nicht kann */
export function millJob(shapes: any[], fallbackDepth: number, pocketStrategy: string, extra: MillExtra = {}): MillJob | { no: string } {
  // Drehachse, Sperrzonen, Bogen-Glättung und der Kopf für zweiseitiges Fräsen laufen in cam.ts erst NACH dem G-Code,
  // den Rust erzeugt (generateGcode) – sie ändern hier nichts
  // Bilder gibt es nur beim Laser: weglassen und zählen (cam.ts hat das meist schon getan, dann steht die Zahl in extra)
  const images = (extra.images ?? 0) + shapes.filter(s => s.type === "image").length;
  shapes = shapes.filter(s => s.type !== "image");
  const tools: MillingTool[] = [];
  const out: unknown[] = [];
  if (shapes.some(s => s.restOf || s.opOf)) return { no: "shapes that are already copies" };
  // weitere Bearbeitungen (ops.ts): jede ist für den G-Code eine eigene Form (Kopie mit opOf = Original)
  const all = expandOps(shapes);
  // Restmaterial-Werkzeug gewählt, das nicht passt (restIgnored in cam.ts – dort über die Formen wie gezeichnet)
  const restFits = (s: any) => { const m = s.millingMode || "outside", r = getTool(s.restToolId), own = toolForShape(s); return !!((m === "pocket" || m === "inside") && r && own && r.id !== own.id && r.diameter < own.diameter); };
  const restIgnored = shapes.filter(s => getTool(s.restToolId) && !restFits(s)).length;
  for (const s of all) {
    // Restmaterial (restToolFor in cam.ts): kleineres Werkzeug für Taschen und Innenkonturen
    const restMode = s.millingMode || "outside", restT = getTool(s.restToolId), ownT = toolForShape(s);
    const rest = (restMode === "pocket" || restMode === "inside") && restT && ownT && restT.id !== ownT.id && restT.diameter < ownT.diameter ? restT : null;
    if (rest && !tools.includes(rest)) tools.push(rest);
    const mode = s.millingMode || "outside";
    if (!["outside", "inside", "on-line", "pocket", "drill", "face", "chamfer", "thread", "cbore", "vcarve", "vplug"].includes(mode)) return { no: `mode ${mode}` };
    // Tasche: nur Kreis und geschlossener Linienzug – bei anderen Formen fräst cam.ts auf der Linie (Rust auch)
    if (s.type !== "polyline" && s.type !== "circle" && s.type !== "line" && s.type !== "arc") return { no: `shape ${s.type}` };
    if (s.type === "polyline" && !(Array.isArray(s.points) && s.points.length >= 1)) return { no: "polyline without points" };
    // Startpunkt/Richtung von Hand (cutSetting.ts) wirkt nur bei diesen Arten; Kreis, Bogen und Linie fährt cam.ts dann
    // als Linienzug (cutReady) – die Punkte dafür kommen von hier (shapeToPaths), die Form selbst bleibt für die Reihenfolge
    const cutSet = hasCutSetting(s) && ["on-line", "outside", "inside", "chamfer"].includes(mode);
    let cutPoints: unknown = null;
    if (cutSet && s.type !== "polyline") {
      const copy = cloneShape(s);
      convertToPolyline(copy);
      cutPoints = { pts: copy.points.map((p: any) => [p.x, p.y]), closed: !!copy.closed };
    }
    // Zwiebelhaut (onionSkin.ts): nur der Schnitt, der sie bekommt. Zweiseitig kennt die echte Materialdicke (stockUnder)
    const skin = skinRole(s) === "skin" ? skinSettings(s) : null;
    const under = skin ? extra.stockUnder?.get(String(s.id)) : undefined;
    // Trochoidal (trochoid.ts): die Nut neben der Kontur in kleinen Kreisen freiräumen
    const tro = troFits(s) ? troSettings(s) : null;
    // Flöte (fluting.ts): offene Linie auf der Linie, die Tiefe folgt einer Kurve
    const flute = fluteFits(s) ? fluteSettings(s) : null;
    const sided = mode === "outside" || mode === "inside";
    const closedShape = s.type === "circle" || (s.type === "polyline" && s.closed);
    const lead = sided && closedShape ? leadOptions(s) : null;
    const allow = Number(s.finishAllow);
    const tool = toolForShape(s);
    if (tool && !tools.includes(tool)) tools.push(tool);
    const box = s.type === "arc" ? shapeBounds(s) : null;
    // Planfräsen: Fläche der Form in mm (wie millFace in cam.ts: Rahmen um alle Punkte der Bahn)
    let face: number[] | null = null;
    if (mode === "face") {
      const fp = shapeToPaths(s).flatMap(q => q.pts).map(q => ({ x: q.x / 2, y: q.y / 2 }));
      if (fp.length) {
        const xs = fp.map(q => q.x), ys = fp.map(q => q.y), x0 = Math.min(...xs), y0 = Math.min(...ys);
        face = [x0, y0, Math.max(...xs) - x0, Math.max(...ys) - y0];
      }
    }
    // Fase an einem Bogen: die Bahn als Punkte in mm (shapeToPaths – wie millChamfer in cam.ts)
    const paths = (mode === "chamfer" || flute) && s.type === "arc"
      ? shapeToPaths(s).map(q => ({ pts: q.pts.map(v => [v.x / 2, v.y / 2]), closed: !!q.closed })) : null;
    // Gewinde: Länge wie millThread in cam.ts (ohne Tiefe an der Form 0 – nicht die Tiefe aus dem Eingabefeld)
    if (mode === "thread" && typeof s.millingDepth === "number" && !Number.isFinite(s.millingDepth)) return { no: "thread without a length" };
    const thread = mode === "thread" ? {
      len: Math.abs(typeof s.millingDepth === "number" ? s.millingDepth : 0),
      d: Number(s.threadD) || 0, pitch: Number(s.threadPitch) || 0, left: !!s.threadLeft,
      passes: Number(s.threadPasses) || 1, spring: !!s.threadSpring
    } : null;
    // sofort in Rust (cutdata.rs als WebAssembly), sonst im Fenster
    const cut = s.cutData ? nowOr("cut_data_check", { job: { op: "resolve", raw: s.cutData, tool, st: toolSettings } }, () => resolveCut(s.cutData, tool, toolSettings),
      x => x === null || (typeof x === "object" && Object.values(x).every(v => typeof v !== "number" || Number.isFinite(v)))) : resolveCut(s.cutData, tool, toolSettings);
    // Material-Profil, das für ein anderes Werkzeug angewendet wurde: cam.ts nimmt die Werkzeug-Werte und sagt es
    const cutOff = !cut && !s.opOf ? cleanCutData(s.cutData)?.label ?? null : null;
    // Gewinde in ein Loch, das nur als Kontur „Innen“ gefräst wird: Werkzeug jener Kontur (Hinweis gcw.threadCore)
    const firstTool = mode === "thread" && s.opOf?.millingMode === "inside" ? toolForShape(s.opOf) : null;
    // Stege: Kreis nur außen/innen; Linienzug nur geschlossen außen/innen (sonst fragt cam.ts gar nicht danach)
    const tab = sided && closedShape ? tabSettings(s) : null;
    out.push({
      type: s.type, x: s.x, y: s.y, w: s.w, h: s.h,
      points: s.type === "polyline" ? s.points.map((p: any) => [p.x, p.y]) : [],
      closed: s.type === "polyline" ? !!s.closed : s.type === "circle",
      mode,
      depth: typeof s.millingDepth === "number" && Number.isFinite(s.millingDepth) ? s.millingDepth : fallbackDepth,
      millDir: s.millDir === "climb" || s.millDir === "conventional" ? s.millDir : "",
      cut: cut && { feedrate: cut.feedrate, rpm: cut.rpm, stepZ: cut.stepZ, plungeFeed: cut.plungeFeed, label: ascii(String(cut.label)) },
      tab: tab && {
        len: tab.len, h: tab.h, manual: s.tabMode === "manual",
        n: Math.round(Number(s.tabN) || 0),
        pts: s.tabMode === "manual" ? (s.tabPts || []).map((f: unknown) => Number(f)) : []
      },
      parentChainId: s.parentChainId ? String(s.parentChainId) : null,
      tool: tool ? tools.indexOf(tool) : null,
      lead, face, paths, thread,
      // Kopie für eine weitere Bearbeitung: Nummer des Originals in dieser Liste
      cutDir: cutSet ? cutDirOf(s) ?? "" : "", cutStart: cutSet ? cutStartOf(s) : null, cutPoints,
      skin, flute, tro,
      // zweiseitig: Material unter der Oberseite an dieser Stelle (null = die Frästiefe ist die Unterseite)
      stockUnder: typeof under === "number" && Number.isFinite(under) ? under : null,
      cutOff: cutOff === null ? null : String(cutOff),
      cutWarn: !hasCutSetting(s) ? "" : !cutSet ? "ignored" : overridesMillDir(s) ? "millDir" : "",
      skinIgnored: skinRole(s) === "ignored",
      threadFirst: firstTool ? [cutDiameter(firstTool), firstTool.diameter] : null,
      restTool: rest ? tools.indexOf(rest) : null,
      vStart: mode === "vplug" ? Math.max(0, s.vStart ?? 0) : 0,
      base: s.opOf ? all.indexOf(s.opOf) : null,
      // Stufenbohrung: Ø der Senkung und Ø des Lochs darunter (0 = kein Kreis)
      cbore: s.cbore ? [Number(s.cboreD), s.opOf?.type === "circle" ? 2 * Math.abs(s.opOf.w) / 2 : 0] : null,
      // Zweiseitig: Loch für einen Passstift heißt im G-Code auch so
      pinMark: s.pin ? `(--- ${ascii(tMm("two.gc.pin", { n: s.pin }))} ---)` : null,
      chamferW: Number(s.chamferW) || 0, chamferSide: Number(s.chamferSide) || 0,
      id: String(s.id ?? ""), noIsland: !!s.noIsland,
      islandFor: Array.isArray(s.islandFor) ? s.islandFor.map((v: unknown) => String(v)) : null,
      finishAllow: (mode === "pocket" || (sided && closedShape)) && Number.isFinite(allow) && allow > 0 ? Math.min(allow, 5) : 0,
      ...(s.type === "arc" ? { midX: s.midX, midY: s.midY, bounds: box && [box.minX, box.minY, box.maxX, box.maxY] } : {})
    });
  }
  // An-/Wegfahren: die Bahnen aller Formen in mm – daran muss die Anfahrbahn vorbeikommen (leadFree in cam.ts)
  const leadOthers: unknown[] = [];
  if (out.some((o: any) => o.lead || o.tro)) {
    shapes.forEach(s => {
      const owner = all.indexOf(s);
      try { for (const p of shapeToPaths(s)) leadOthers.push({ pts: p.pts.map(q => [q.x / 2, q.y / 2]), closed: p.closed, owner }); } catch { /* ohne Bahn */ }
    });
  }
  const lib = getTools();
  // ohne Werkzeug in der Bibliothek ("Standard", 12000 U/min): Wählrad-Stufe und Werkzeugwechsel-Zeile wie toolStart in cam.ts
  const noDial = postCtx.foreign ? null : routerDial(12000);
  const job: MillJob = {
    version: MILL_JOB_VERSION,
    images,
    // Datei für eine Steuerung mit Werkzeugtabelle: jedes Werkzeug mit Nummer, auch das erste (gc.toolLoad)
    toolTable: postCtx.toolTable,
    noTool: {
      change: toolChangeGcode(0, ""), dial: noDial ? ascii(tMm("gc.dial", { pos: noDial.pos, rpm: noDial.rpm })) : null,
      dialOut: noDial?.out || null, dialRpm: noDial ? noDial.rpm : 0
    },
    tools: tools.map(tool => {
      const dial = postCtx.foreign ? null : routerDial(tool.rpm);
      return {
        name: ascii(tool.name), rawName: String(tool.name), dialOut: dial?.out || null, dialRpm: dial ? dial.rpm : 0,
        spot: tool.type === "spotdrill", typeText: NO_CONTOUR.includes(tool.type) ? t("tl.type." + tool.type) : null,
        threadSingle: !!tool.threadSingle, fluteLen: Number(tool.fluteLen) || 0,
        diameter: cutDiameter(tool), rawDiameter: tool.diameter, libIndex: lib.indexOf(tool),
        stepZ: tool.stepZ, feedrate: tool.feedrate, rpm: tool.rpm,
        plungeFeed: tool.plungeFeed ?? DEFAULT_PLUNGE,
        // tan(Eintauchwinkel) wie in cam.ts gerechnet – Rust nimmt genau diese Zahl (sein Tangens kann in der letzten Stelle abweichen)
        rampTan: ((ra: number) => ra > 0 ? Math.tan((Math.min(45, ra) * Math.PI) / 180) : 0)(CONE_TYPES.includes(tool.type) ? 0 : tool.rampAngle ?? 0),
        dial: dial ? ascii(tMm("gc.dial", { pos: dial.pos, rpm: dial.rpm })) : null,
        // Anfang der Werkzeugwechsel-Zeile ("M0 " oder "M6 T3 "), der Hinweis dahinter entsteht in Rust
        change: toolChangeGcode(toolNumber(tool), ""),
        reamer: tool.type === "reamer",
        // Werkzeuge, mit denen cam.ts nicht trochoidal fräst
        noTro: CONE_TYPES.includes(tool.type) || tool.type === "reamer" || tool.type === "threadmill" || tool.type === "taper",
        // Fase: Kegel-Werkzeug (Winkel an der Spitze, Ø der Spitze); tan(halber Winkel) wie in cam.ts gerechnet
        cone: CONE_TYPES.includes(tool.type), angle: Number(tool.angle) || 0, tipDia: tool.tipDia || 0,
        chamferTan: Math.tan((tool.angle / 2) * Math.PI / 180) || 0,
        // Gewindefräser: Steigung des Werkzeugs (0 = Einzahn, schneidet jede Steigung); null = kein Gewindefräser
        threadPitch: tool.type === "threadmill" ? (tool.threadSingle ? 0 : tool.pitch || 1) : null
      };
    }),
    spindle: spindleCode("M3"),
    texts: Object.fromEntries([...TEXTS.map(k => [k, ascii(tMm(k))]), ...TEXTS_UI.map(k => [k, ascii(t(k))])]),
    shapes: out,
    pocketStrategy,
    // Vorschub in Kurven anpassen (feedAdapt.ts): kleinster Vorschub in %, null = aus
    feedAdapt: feedAdapt.on ? feedAdapt.minPct : null,
    // Werkzeug während langer Jobs nachmessen (driftPoints.ts): Abstand in Minuten und die Zeile für einen Mess-Punkt
    drift: probeSettings.drOn === 1 && !postCtx.foreign ? { everyMin: probeSettings.drMin, marker: `M0 (${ascii(tMm("gc.remeasure"))})`, noSpot: probeSettings.tcMode !== 1 && !probeSettings.tcPos } : null,
    helixTan: Math.tan((3 * Math.PI) / 180),
    leadOthers,
    // Hinweise: Texte in der Sprache der Oberfläche (Rust erkennt daran „schon gemeldet“, eingesetzt wird hier mit t())
    warnTexts: Object.fromEntries(WARN_KEYS.map(k => [k, t(k)])),
    restIgnored
  };
  jobTools.set(job, tools);
  // nur Zahlen, die JSON unverändert überträgt
  let ok = true;
  JSON.stringify(job, (_k, v) => { if (typeof v === "number" && !Number.isFinite(v)) ok = false; return v; });
  return ok ? job : { no: "a value is not a number" };
}
