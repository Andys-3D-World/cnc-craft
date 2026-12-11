/**
 * FRÄS-AUFTRAG FÜR RUST (src-tauri/src/millgcode.rs) – der Fräs-G-Code entsteht nur dort
 *
 * Den Auftrag selbst baut Rust (src-tauri/src/milljob.rs, als WebAssembly): weitere Bearbeitungen, Werkzeuge je Form,
 * eigene Schnittwerte, Stege, An-/Wegfahren, Zwiebelhaut, Trochoidal, Flöte, Gewinde, Planfräsen, Fase, Startpunkt
 * und Richtung von Hand. Hier wird nur gesammelt, was das Fenster weiß: Formen, Werkzeug-Bibliothek, Einstellungen,
 * Texte der Sprache. Was Rust nicht kann, gibt keinen Auftrag, sondern den Grund – und cam.ts zeigt statt G-Code eine
 * Meldung (refusalText in gcodeRust.ts).
 */
import { activeTool, getTools, toolSettings, type MillingTool } from "./toolLibrary";
import en from "./i18n/lang/en.json";
import { spindleCode } from "./spindleDir";
import { ascii, t, tMm } from "./i18n/i18n";
import { feedAdapt } from "./feedAdapt";
import { probeSettings } from "./probe";
import { postCtx } from "./post/postContext";
import { toolChangeGcode } from "./toolChange";
import { rustNow } from "./wasm/rustNow";

const TEXTS = ["gc.unitMm", "gc.absolute", "gc.safeZ", "gc.tool", "gc.spindleOn", "gc.spinUp", "gc.feed", "gc.shape", "gc.tab", "gc.ramp",
  "gc.cutData", "gc.circleTooSmall", "gc.toolTooBig", "gc.spindleOff", "gc.park", "gc.end", "gc.toolList", "gc.toolListItem", "gc.toolChange", "gc.helix", "gc.finish", "gc.face", "gc.drill", "gc.peck", "gc.chamfer", "gc.thread", "gc.vcarve", "gc.vplug", "gc.skin", "gc.skinCutAll", "gc.skinCut", "gc.flute", "gc.trochoid", "gc.rest", "gc.restNone", "gc.toolLoad", "gc.start"];
/** diese Texte nimmt cam.ts in der Sprache der Oberfläche (t), nicht in der des G-Codes */
const TEXTS_UI = ["gc.threadIn", "gc.threadOut", "gc.threadLeft", "gc.threadRight"];

export type MillJob = Record<string, unknown>;

/** Schlüssel aller Hinweise, die cam.ts beim Fräsen melden kann (Rust bekommt die Texte dazu in der Sprache der Oberfläche) */
const WARN_KEYS = Object.keys(en).filter(k => k.startsWith("gcw.") || k.startsWith("cut.") || k === "img.onlyLaser");
/** Werkzeugarten, die nicht für Konturen mit Fräser-Versatz und Taschen taugen (ihr Name steht im Hinweis gcw.toolType) */
const NO_CONTOUR = ["vbit", "drill", "spotdrill", "reamer", "countersink", "threadmill", "taper"];
/** Werkzeuge eines Auftrags in der Reihenfolge von job.tools – Rust nennt Werkzeuge nur mit ihrer Nummer darin */
export const jobTools = new WeakMap<object, MillingTool[]>();

/**
 * Was cam.ts außer den Formen noch weiß, wenn es den Fräs-G-Code erzeugt:
 *   images      so viele Bilder lagen neben den Formen (cam.ts lässt sie weg und sagt es: img.onlyLaser)
 *   stockUnder  zweiseitig fräsen: Material unter der Oberseite an der Stelle einer Form mit Zwiebelhaut, je Form-Kennung
 */
export interface MillExtra { images?: number; stockUnder?: Map<string, number> | null }

/** Zahlen, die JSON nicht kennt (NaN, Unendlich), als { $nf } – Rust lehnt den Auftrag dann ab wie früher das Fenster */
export const nonFinite = (_k: string, v: unknown) => typeof v === "number" && !Number.isFinite(v) ? { $nf: String(v) } : v;

/** Der Auftrag für diese Formen – oder { no: Grund }, wenn Rust das nicht kann */
export function millJob(shapes: any[], fallbackDepth: number, pocketStrategy: string, extra: MillExtra = {}): MillJob | { no: string } {
  // Drehachse, Sperrzonen, Bogen-Glättung und der Kopf für zweiseitiges Fräsen laufen in cam.ts erst NACH dem G-Code
  const lib = getTools();
  const at = activeTool ? lib.indexOf(activeTool) : -1;
  const list: MillingTool[] = activeTool && at < 0 ? [...lib, activeTool] : lib;
  const r = rustNow<{ job: MillJob; toolIdx: number[] } | { no: string }>("mill_job", {
    shapes, fallbackDepth, pocketStrategy, images: extra.images ?? 0,
    stockUnder: extra.stockUnder ? Object.fromEntries(extra.stockUnder) : null,
    lib: list, libLen: lib.length, active: activeTool ? (at < 0 ? lib.length : at) : null,
    toolSettings, foreign: postCtx.foreign, toolTable: postCtx.toolTable,
    // Anfang der Werkzeugwechsel-Zeile je Werkzeug-Nummer ("M0 " oder "M6 T3 "), der Hinweis dahinter entsteht in Rust
    changes: [toolChangeGcode(0, ""), ...lib.map((_, i) => toolChangeGcode(i + 1, ""))],
    typeNames: Object.fromEntries(NO_CONTOUR.map(k => [k, t("tl.type." + k)])),
    spindle: spindleCode("M3"),
    texts: Object.fromEntries([...TEXTS.map(k => [k, ascii(tMm(k))]), ...TEXTS_UI.map(k => [k, ascii(t(k))])]),
    // Hinweise: Texte in der Sprache der Oberfläche (Rust erkennt daran „schon gemeldet“, eingesetzt wird hier mit t())
    warnTexts: Object.fromEntries(WARN_KEYS.map(k => [k, t(k)])),
    feedAdapt: { on: feedAdapt.on, minPct: feedAdapt.minPct },
    probe: { drOn: probeSettings.drOn, drMin: probeSettings.drMin, tcMode: probeSettings.tcMode, tcPos: !!probeSettings.tcPos },
    dialText: tMm("gc.dial"), pinText: tMm("two.gc.pin"), remeasure: tMm("gc.remeasure")
  }, nonFinite);
  if (!r) throw new Error("mill job: no answer from Rust (WebAssembly)");
  if ("no" in r) return r;
  jobTools.set(r.job, r.toolIdx.map(i => list[i]));
  return r.job;
}
